//! Automatic update installation and application relaunch for desktop platforms (Windows and Linux).
//!
//! - **Windows**: launches the downloaded Inno Setup installer silently (`/VERYSILENT /SUPPRESSMSGBOXES
//!   /NORESTART /CLOSEAPPLICATIONS`), then the caller exits cleanly so Setup can replace the files; its
//!   `[Run]` entry (not `skipifsilent`) launches the updated `psytify.exe`.
//! - **Linux**: extracts the downloaded `.tar.gz` archive into a temporary `staging-<pid>` folder,
//!   verifies that the parent directory of the running executable is writable, atomically replaces the
//!   binary via `<current_exe>.new` + `rename`, updates auxiliary files when `.installed-by-psytify-install.sh`
//!   is present, spawns the updated binary detached, and tells the caller to exit cleanly.

use std::path::Path;

/// Outcome of an automatic update installation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    /// Installer launched or binary replaced and relaunched; the current process should exit cleanly.
    Restarting,
}

/// Why automatic update installation could not complete.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstallError {
    #[error(
        "La cartella di installazione ({0}) è in sola lettura. Aggiorna tramite il gestore pacchetti o installa manualmente."
    )]
    ReadOnlyLocation(String),
    #[error("{0}")]
    Failed(String),
}

/// Whether this platform supports automatic in-app installation and relaunch.
pub const fn auto_install_supported() -> bool {
    cfg!(any(windows, target_os = "linux"))
}

/// Silent Inno Setup arguments used on Windows: Setup closes the running app and updates it; the script's
/// `[Run]` entry relaunches it.
pub fn inno_silent_args() -> [&'static str; 4] {
    ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]
}

/// Installs the downloaded `package` and launches the updated application.
pub fn install_and_relaunch(package: &Path) -> Result<InstallOutcome, InstallError> {
    #[cfg(windows)]
    {
        install_windows(package)
    }
    #[cfg(target_os = "linux")]
    {
        install_linux(package)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = package;
        Err(InstallError::Failed("Aggiornamento automatico non supportato su questa piattaforma.".to_owned()))
    }
}

#[cfg(windows)]
fn install_windows(package: &Path) -> Result<InstallOutcome, InstallError> {
    if !package.is_file() {
        return Err(InstallError::Failed(format!("Pacchetto non trovato: {}", package.display())));
    }
    std::process::Command::new(package).args(inno_silent_args()).spawn().map_err(|err| {
        InstallError::Failed(format!("Impossibile avviare il programma di installazione: {err}"))
    })?;
    Ok(InstallOutcome::Restarting)
}

#[cfg(target_os = "linux")]
fn install_linux(package: &Path) -> Result<InstallOutcome, InstallError> {
    let current_exe = std::env::current_exe().and_then(std::fs::canonicalize).map_err(|err| {
        InstallError::Failed(format!("Impossibile individuare l'eseguibile corrente: {err}"))
    })?;
    stage_and_replace_linux(package, &current_exe)?;
    spawn_detached_linux(&current_exe)?;
    Ok(InstallOutcome::Restarting)
}

#[cfg(target_os = "linux")]
struct StagingGuard(std::path::PathBuf);

#[cfg(target_os = "linux")]
impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(target_os = "linux")]
fn stage_and_replace_linux(package: &Path, target_exe: &Path) -> Result<(), InstallError> {
    use std::os::unix::fs::PermissionsExt;

    if !package.is_file() {
        return Err(InstallError::Failed(format!(
            "Archivio di aggiornamento non trovato: {}",
            package.display()
        )));
    }
    let parent = target_exe
        .parent()
        .ok_or_else(|| InstallError::Failed("Percorso eseguibile non valido.".to_owned()))?;
    ensure_dir_writable(parent)?;

    let updates_dir = package.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(parent);
    let staging = updates_dir.join(format!("staging-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|err| InstallError::Failed(format!("Impossibile creare la cartella temporanea: {err}")))?;
    let _guard = StagingGuard(staging.clone());

    let output = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(package)
        .arg("-C")
        .arg(&staging)
        .output()
        .map_err(|err| InstallError::Failed(format!("Impossibile eseguire tar: {err}")))?;
    if !output.status.success() {
        return Err(InstallError::Failed("Estrazione dell'archivio non riuscita.".to_owned()));
    }

    let extracted_root = find_extracted_root(&staging).ok_or_else(|| {
        InstallError::Failed("Archivio di aggiornamento non valido (eseguibile mancante).".to_owned())
    })?;
    let extracted_bin = extracted_root.join("psytify");

    let mut new_path_os = target_exe.as_os_str().to_os_string();
    new_path_os.push(".new");
    let new_path = std::path::PathBuf::from(new_path_os);

    if let Err(err) = std::fs::copy(&extracted_bin, &new_path) {
        let _ = std::fs::remove_file(&new_path);
        return Err(classify_write_error(parent, err));
    }
    if let Err(err) = std::fs::set_permissions(&new_path, std::fs::Permissions::from_mode(0o755)) {
        let _ = std::fs::remove_file(&new_path);
        return Err(classify_write_error(parent, err));
    }
    if let Err(err) = std::fs::rename(&new_path, target_exe) {
        let _ = std::fs::remove_file(&new_path);
        return Err(classify_write_error(parent, err));
    }

    // The binary is already the new one: a failure on the licences, the version file or the icons must not
    // turn a finished update into an error, so these are best effort.
    if parent.join(".installed-by-psytify-install.sh").exists() {
        let _ = sync_install_extras(&extracted_root, parent);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn ensure_dir_writable(dir: &Path) -> Result<(), InstallError> {
    let probe = dir.join(format!(".psytify-write-check-{}", std::process::id()));
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(err) => Err(classify_write_error(dir, err)),
    }
}

#[cfg(target_os = "linux")]
fn classify_write_error(dir: &Path, err: std::io::Error) -> InstallError {
    if matches!(err.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) {
        InstallError::ReadOnlyLocation(dir.display().to_string())
    } else {
        InstallError::Failed(format!("Impossibile aggiornare {}: {err}", dir.display()))
    }
}

#[cfg(target_os = "linux")]
fn find_extracted_root(staging: &Path) -> Option<std::path::PathBuf> {
    if staging.join("psytify").is_file() {
        return Some(staging.to_path_buf());
    }
    let entries = std::fs::read_dir(staging).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && path.join("psytify").is_file() {
            return Some(path);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn sync_install_extras(src_root: &Path, dst_root: &Path) -> Result<(), InstallError> {
    for file_name in ["VERSION", "LICENSE", "THIRD_PARTY_NOTICES.md"] {
        let src = src_root.join(file_name);
        if src.is_file() {
            let dst = dst_root.join(file_name);
            let tmp = dst_root.join(format!(".{file_name}.new-{}", std::process::id()));
            std::fs::copy(&src, &tmp).and_then(|_| std::fs::rename(&tmp, &dst)).map_err(|err| {
                let _ = std::fs::remove_file(&tmp);
                InstallError::Failed(format!("Impossibile aggiornare {file_name}: {err}"))
            })?;
        }
    }
    let src_icons = src_root.join("icons");
    if src_icons.is_dir() {
        copy_dir_recursive(&src_icons, &dst_root.join("icons"))
            .map_err(|err| InstallError::Failed(format!("Impossibile aggiornare le icone: {err}")))?;
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir_recursive(&path, &target)?;
        } else if path.is_file() {
            let tmp =
                dst.join(format!(".{}.new-{}", entry.file_name().to_string_lossy(), std::process::id()));
            std::fs::copy(&path, &tmp)?;
            std::fs::rename(&tmp, &target)?;
        }
    }
    Ok(())
}

/// Starts the updated binary once this process is gone: a small detached shell waits (at most 20 s) for
/// our pid to disappear, so the new instance does not read the config and the index before the old one has
/// written them at shutdown.
#[cfg(target_os = "linux")]
fn spawn_detached_linux(exe: &Path) -> Result<(), InstallError> {
    use std::os::unix::process::CommandExt;

    const WAIT_THEN_EXEC: &str = r#"i=0; while kill -0 "$1" 2>/dev/null && [ "$i" -lt 100 ]; do i=$((i+1)); sleep 0.2; done; exec "$2""#;
    std::process::Command::new("sh")
        .arg("-c")
        .arg(WAIT_THEN_EXEC)
        .arg("psytify-relaunch")
        .arg(std::process::id().to_string())
        .arg(exe)
        .env_remove("PSYTIFY_ENV_READY")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|err| InstallError::Failed(format!("Impossibile riavviare Psytify: {err}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_inno_silent_args_are_silent_and_close_the_app() {
        let args = inno_silent_args();
        assert_eq!(args, ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_staging_replaces_binary_and_install_sh_extras_atomically() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!("psytify-update-test-{}", uuid::Uuid::new_v4()));
        let install_dir = base.join("install");
        let updates_dir = base.join("updates");
        let archive_stage = base.join("pkg/psytify-v2-linux-x86_64");
        assert!(std::fs::create_dir_all(&install_dir).is_ok());
        assert!(std::fs::create_dir_all(&updates_dir).is_ok());
        assert!(std::fs::create_dir_all(archive_stage.join("icons/hicolor/256x256/apps")).is_ok());

        let target_exe = install_dir.join("psytify");
        assert!(std::fs::write(&target_exe, b"old-binary").is_ok());
        assert!(std::fs::write(install_dir.join(".installed-by-psytify-install.sh"), b"marker\n").is_ok());
        assert!(std::fs::write(install_dir.join("VERSION"), b"v1\n").is_ok());

        assert!(std::fs::write(archive_stage.join("psytify"), b"new-binary-payload").is_ok());
        assert!(std::fs::write(archive_stage.join("VERSION"), b"v2\n").is_ok());
        assert!(std::fs::write(archive_stage.join("LICENSE"), b"AGPL-3.0\n").is_ok());
        assert!(std::fs::write(archive_stage.join("THIRD_PARTY_NOTICES.md"), b"notices\n").is_ok());
        assert!(
            std::fs::write(archive_stage.join("icons/hicolor/256x256/apps/psytify.png"), b"png-data").is_ok()
        );

        let tar_path = updates_dir.join("psytify-v2-linux-x86_64.tar.gz");
        let status = std::process::Command::new("tar")
            .arg("-C")
            .arg(base.join("pkg"))
            .arg("-czf")
            .arg(&tar_path)
            .arg("psytify-v2-linux-x86_64")
            .status();
        assert!(status.is_ok_and(|s| s.success()));

        let res = stage_and_replace_linux(&tar_path, &target_exe);
        assert_eq!(res, Ok(()));
        assert_eq!(std::fs::read(&target_exe).ok(), Some(b"new-binary-payload".to_vec()));
        let mode = std::fs::metadata(&target_exe).map(|m| m.permissions().mode() & 0o777);
        assert_eq!(mode.ok(), Some(0o755));
        assert_eq!(std::fs::read_to_string(install_dir.join("VERSION")).ok(), Some("v2\n".to_owned()));
        assert_eq!(std::fs::read_to_string(install_dir.join("LICENSE")).ok(), Some("AGPL-3.0\n".to_owned()));
        assert_eq!(
            std::fs::read_to_string(install_dir.join("THIRD_PARTY_NOTICES.md")).ok(),
            Some("notices\n".to_owned())
        );
        assert_eq!(
            std::fs::read(install_dir.join("icons/hicolor/256x256/apps/psytify.png")).ok(),
            Some(b"png-data".to_vec())
        );
        assert!(!updates_dir.join(format!("staging-{}", std::process::id())).exists());
        assert!(!install_dir.join("psytify.new").exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_staging_reports_read_only_location_when_unwritable() {
        use std::os::unix::fs::PermissionsExt;

        let base = std::env::temp_dir().join(format!("psytify-ro-test-{}", uuid::Uuid::new_v4()));
        let ro_dir = base.join("ro");
        let updates_dir = base.join("updates");
        assert!(std::fs::create_dir_all(&ro_dir).is_ok());
        assert!(std::fs::create_dir_all(&updates_dir).is_ok());
        let target_exe = ro_dir.join("psytify");
        assert!(std::fs::write(&target_exe, b"old").is_ok());
        let tar_path = updates_dir.join("pkg.tar.gz");
        assert!(std::fs::write(&tar_path, b"dummy").is_ok());

        // Skip only if running as root where mode 0o555 is still writable.
        assert!(std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o555)).is_ok());
        let probe = ro_dir.join(".probe-root");
        let is_writable_anyway =
            std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).is_ok();
        let _ = std::fs::remove_file(&probe);
        if !is_writable_anyway {
            let err = stage_and_replace_linux(&tar_path, &target_exe);
            assert!(matches!(err, Err(InstallError::ReadOnlyLocation(_))), "got {err:?}");
        }
        let _ = std::fs::set_permissions(&ro_dir, std::fs::Permissions::from_mode(0o755));
        let _ = std::fs::remove_dir_all(&base);
    }
}
