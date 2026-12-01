//! Covers kept on disk between launches: the bytes the backend sent (already at the asked side, a few KB
//! each), one file per address and side. The second launch draws the covers without the network. Bounded:
//! past [`MAX_BYTES`] the least recently used files go until [`KEEP_BYTES`] remain. The file name is a
//! hash of the address: no address ends up in a path.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

/// Bytes on disk at most, and what remains after a clean-up.
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
const KEEP_BYTES: u64 = MAX_BYTES / 4 * 3;
/// A clean-up every this many writes (and at the first one).
const PRUNE_EVERY: u32 = 64;
/// Larger files are not kept (the backend sends at most 5 MiB; a cover at 512 px is about 30 KB).
const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;

/// The covers' folder.
#[derive(Debug)]
pub struct DiskCovers {
    dir: PathBuf,
    writes: AtomicU32,
}

impl DiskCovers {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir, writes: AtomicU32::new(0) }
    }

    fn path(&self, url: &str, side: u32) -> PathBuf {
        let digest = Sha256::digest(format!("{side}\n{url}").as_bytes());
        let name: String = digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
        self.dir.join(format!("{name}.img"))
    }

    /// The bytes kept for `url` at `side`, if there are any; reading marks them as just used.
    pub async fn get(&self, url: &str, side: u32) -> Option<Vec<u8>> {
        let path = self.path(url, side);
        tokio::task::spawn_blocking(move || {
            let bytes = std::fs::read(&path).ok()?;
            if let Ok(file) = std::fs::File::options().write(true).open(&path) {
                let _ = file.set_modified(SystemTime::now());
            }
            Some(bytes)
        })
        .await
        .ok()
        .flatten()
    }

    /// Keeps the bytes of `url` at `side`. A failure is only a cover fetched again next time.
    pub async fn put(&self, url: &str, side: u32, bytes: &[u8]) {
        if bytes.is_empty() || bytes.len() > MAX_FILE_BYTES {
            return;
        }
        let (dir, path, bytes) = (self.dir.clone(), self.path(url, side), bytes.to_vec());
        let prune = self.writes.fetch_add(1, Ordering::Relaxed).is_multiple_of(PRUNE_EVERY);
        let _ = tokio::task::spawn_blocking(move || {
            if write(&dir, &path, &bytes).is_err() {
                return;
            }
            if prune {
                self::prune(&dir, MAX_BYTES, KEEP_BYTES);
            }
        })
        .await;
    }

    /// Forgets a kept file that did not decode.
    pub async fn forget(&self, url: &str, side: u32) {
        let path = self.path(url, side);
        let _ = tokio::task::spawn_blocking(move || std::fs::remove_file(path)).await;
    }
}

/// Writes next to the file and renames it: a reader never sees half an image.
fn write(dir: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let partial = path.with_extension("part");
    std::fs::write(&partial, bytes)?;
    std::fs::rename(&partial, path)
}

/// Past `max` bytes, removes the least recently used files until `keep` remain.
fn prune(dir: &Path, max: u64, keep: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            meta.is_file()
                .then(|| (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len(), entry.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, len, _)| len).sum();
    if total <= max {
        return;
    }
    files.sort_by_key(|(used, _, _)| *used);
    for (_, len, path) in files {
        if total <= keep {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("psytify-covers-test-{}", uuid::Uuid::new_v4()))
    }

    #[tokio::test]
    async fn a_kept_cover_comes_back_per_address_and_side() {
        let dir = temp();
        let disk = DiskCovers::new(dir.clone());
        assert_eq!(disk.get("https://a/1.jpg", 256).await, None);
        disk.put("https://a/1.jpg", 256, b"jpeg").await;
        assert_eq!(disk.get("https://a/1.jpg", 256).await.as_deref(), Some(&b"jpeg"[..]));
        assert_eq!(disk.get("https://a/1.jpg", 512).await, None, "another side is another file");
        disk.forget("https://a/1.jpg", 256).await;
        assert_eq!(disk.get("https://a/1.jpg", 256).await, None);
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|name| !name.contains("https")), "no address in a file name");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn past_the_ceiling_the_least_recently_used_go_first() {
        let dir = temp();
        std::fs::create_dir_all(&dir).unwrap();
        let now = SystemTime::now();
        for (n, age) in [(0u64, 30u64), (1, 20), (2, 10)] {
            let path = dir.join(format!("{n}.img"));
            std::fs::write(&path, vec![0u8; 100]).unwrap();
            let file = std::fs::File::options().write(true).open(&path).unwrap();
            file.set_modified(now - Duration::from_secs(age)).unwrap();
        }
        prune(&dir, 250, 200);
        assert!(!dir.join("0.img").exists(), "the oldest goes");
        assert!(dir.join("1.img").exists() && dir.join("2.img").exists());
        prune(&dir, 250, 100);
        assert!(dir.join("1.img").exists(), "under the ceiling nothing goes");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
