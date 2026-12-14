//! The pure decisions of the Media Foundation reader (`mf`), kept apart so they are tested on every OS:
//! the video's own clock, when to show, hold or drop a decoded picture, and which part of the decoded
//! buffer is the picture.
//!
//! GStreamer runs its pipeline on a clock and drops nothing but what `videorate` caps; the source
//! reader just hands out decoded samples, so the pacing is ours: a sample waits for its time on this
//! clock, a late one is dropped, and the drift check of the plan compares this clock with the audio's.
#![cfg_attr(not(windows), allow(dead_code))]

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

use super::super::size::Size;
use super::MAX_FPS;

/// Maximum age of stale `clip-*.mp4` files before they are swept once per process.
pub const STALE_CLIP_AGE: Duration = Duration::from_secs(3600);
const TEMP_DIR_NAME: &str = "psytify-video";

/// Whether `url` is a remote HTTP(S) address that must be buffered to a local temp `.mp4`
/// before Media Foundation opens it (`file://` and local paths open directly).
pub fn is_remote_url(url: &str) -> bool {
    url.get(..7).is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://"))
        || url.get(..8).is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
}

/// Directory holding temporary remote video clips for Media Foundation.
pub fn video_temp_dir() -> PathBuf {
    std::env::temp_dir().join(TEMP_DIR_NAME)
}

/// RAII guard for a unique temporary `.mp4` clip; deletes the file when dropped.
pub struct TempFile {
    path: PathBuf,
}

impl TempFile {
    /// Creates a unique `clip-<pid>-<seq>.mp4` in `video_temp_dir()`.
    pub fn create() -> io::Result<(Self, File)> {
        Self::create_in(&video_temp_dir())
    }

    /// Creates a unique `clip-<pid>-<seq>.mp4` inside `dir`.
    pub fn create_in(dir: &Path) -> io::Result<(Self, File)> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(dir)?;
        let pid = std::process::id();
        for _ in 0..16 {
            let seq = SEQ.fetch_add(1, Ordering::Relaxed);
            let path = dir.join(format!("clip-{pid}-{seq}.mp4"));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok((Self { path }, file)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(io::Error::new(io::ErrorKind::AlreadyExists, "no unique video temp path"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Removes `clip-*.mp4` files older than `STALE_CLIP_AGE` once per process.
pub fn sweep_stale_clips_once() {
    static SWEPT: Once = Once::new();
    SWEPT.call_once(|| sweep_stale_clips_in(&video_temp_dir(), STALE_CLIP_AGE, SystemTime::now()));
}

/// Removes `clip-*.mp4` files in `dir` whose modification time is older than `max_age` at `now`.
pub fn sweep_stale_clips_in(dir: &Path, max_age: Duration, now: SystemTime) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !(name.starts_with("clip-") && name.ends_with(".mp4")) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let Ok(modified) = meta.modified() else { continue };
        if now.duration_since(modified).is_ok_and(|age| age > max_age) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The video's position: `at` at the instant `anchor`, running from there unless paused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VideoClock {
    anchor: Instant,
    at: Duration,
    paused: bool,
}

impl VideoClock {
    pub fn new(at: Duration, paused: bool, now: Instant) -> Self {
        Self { anchor: now, at, paused }
    }

    pub fn position(&self, now: Instant) -> Duration {
        if self.paused { self.at } else { self.at + now.saturating_duration_since(self.anchor) }
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Pauses or resumes where it is.
    pub fn set_paused(&mut self, paused: bool, now: Instant) {
        *self = Self::new(self.position(now), paused, now);
    }

    /// Jumps to `at`, keeping the pause.
    pub fn seek(&mut self, at: Duration, now: Instant) {
        *self = Self::new(at, self.paused, now);
    }
}

/// Two shown pictures are at least this far apart in the video: the 30 fps cap, with room for the
/// rounding of 29.97 fps timestamps.
pub const MIN_GAP: Duration = Duration::from_micros(1_000_000 / MAX_FPS as u64 - 2_000);
/// A picture later than this behind the clock is dropped (after a seek the reader starts from the key
/// frame before the target: those pictures go by without being copied).
pub const LATE: Duration = Duration::from_millis(100);
/// No picture shown for this long while playing: the decoder cannot keep up, so late pictures are shown
/// anyway rather than none.
pub const STARVING: Duration = Duration::from_millis(500);

/// What to do with a decoded picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Show,
    Drop,
    /// Hold it: its time comes after this long on the clock, or never while paused (`None`), until a
    /// command wakes the reader.
    Wait(Option<Duration>),
}

/// What is known when a picture with timestamp `pts` is ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// The clock's position now.
    pub clock: Duration,
    pub paused: bool,
    /// The timestamp of the last picture shown since the last seek.
    pub last_shown: Option<Duration>,
    /// Nothing shown since the last seek or the open: the first picture at or after the target shows
    /// even while paused (GStreamer's preroll).
    pub preroll: bool,
    /// No picture shown for `STARVING`.
    pub starving: bool,
}

/// Show, hold or drop the picture `pts`.
pub fn pace(pts: Duration, moment: Moment) -> Step {
    if let Some(last) = moment.last_shown
        && pts >= last
        && pts - last < MIN_GAP
    {
        return Step::Drop;
    }
    let late = moment.clock.saturating_sub(pts);
    // Starving only once something has shown since the seek: the pictures before a seek's target never show.
    if late > LATE && !(moment.starving && moment.last_shown.is_some()) {
        return Step::Drop;
    }
    if moment.preroll || pts <= moment.clock {
        return Step::Show;
    }
    if moment.paused { Step::Wait(None) } else { Step::Wait(Some(pts - moment.clock)) }
}

/// A rectangle of a decoded buffer, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The picture inside a decoded buffer of `frame` pixels: the aperture Media Foundation declares, if it
/// lies inside the buffer, otherwise the top-left `wanted` pixels clipped to the buffer (H.264 decodes
/// in 16-pixel blocks: a 360p buffer can be 368 rows high, the last 8 are padding).
pub fn visible(frame: Size, aperture: Option<Area>, wanted: Size) -> Area {
    let inside = |area: &Area| {
        area.width > 0
            && area.height > 0
            && area.x.checked_add(area.width).is_some_and(|right| right <= frame.width)
            && area.y.checked_add(area.height).is_some_and(|bottom| bottom <= frame.height)
    };
    aperture.filter(inside).unwrap_or(Area {
        x: 0,
        y: 0,
        width: frame.width.min(wanted.width),
        height: frame.height.min(wanted.height),
    })
}

/// Where the area's first row starts in a locked buffer whose top row starts at `scan0` and whose rows
/// are `stride` bytes apart (negative when stored bottom-up), with 4-byte pixels.
pub fn first_row(scan0: usize, stride: isize, area: Area) -> Option<usize> {
    let down = stride.checked_mul(isize::try_from(area.y).ok()?)?;
    let across = usize::try_from(area.x).ok()?.checked_mul(4)?;
    scan0.checked_add_signed(down)?.checked_add(across)
}

/// The start of the top row and the stride of a contiguous buffer of `height` rows whose default stride
/// is `stride` (Media Foundation's `MF_MT_DEFAULT_STRIDE`: negative for bottom-up RGB).
pub fn contiguous_scan0(stride: isize, height: u32) -> usize {
    if stride < 0 { stride.unsigned_abs() * (height as usize).saturating_sub(1) } else { 0 }
}

/// Media Foundation's 100-nanosecond units.
pub fn from_hns(hns: i64) -> Duration {
    Duration::from_nanos(u64::try_from(hns).unwrap_or(0).saturating_mul(100))
}

pub fn to_hns(at: Duration) -> i64 {
    i64::try_from(at.as_nanos() / 100).unwrap_or(i64::MAX)
}

/// A size packed in a `UINT64` attribute (width in the high half), as `MF_MT_FRAME_SIZE` holds it.
pub fn unpack(packed: u64) -> Size {
    Size::new((packed >> 32) as u32, packed as u32)
}

pub fn pack(size: Size) -> u64 {
    (u64::from(size.width) << 32) | u64::from(size.height)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn playing(clock: u64) -> Moment {
        Moment { clock: MS(clock), paused: false, last_shown: None, preroll: false, starving: false }
    }

    #[test]
    fn the_clock_runs_pauses_and_seeks() {
        let t0 = Instant::now();
        let mut clock = VideoClock::new(MS(1000), false, t0);
        assert_eq!(clock.position(t0 + MS(250)), MS(1250));
        clock.set_paused(true, t0 + MS(500));
        assert_eq!(clock.position(t0 + MS(5000)), MS(1500), "paused, it stays");
        clock.seek(MS(200), t0 + MS(6000));
        assert!(clock.paused());
        assert_eq!(clock.position(t0 + MS(7000)), MS(200));
        clock.set_paused(false, t0 + MS(7000));
        assert_eq!(clock.position(t0 + MS(7100)), MS(300));
    }

    #[test]
    fn a_picture_waits_for_its_time_and_a_late_one_is_dropped() {
        assert_eq!(pace(MS(1040), playing(1000)), Step::Wait(Some(MS(40))));
        assert_eq!(pace(MS(1000), playing(1000)), Step::Show);
        assert_eq!(pace(MS(950), playing(1000)), Step::Show, "a little late still shows");
        assert_eq!(pace(MS(850), playing(1000)), Step::Drop);
        // Paused, a picture ahead waits for a command, never on a timer.
        assert_eq!(pace(MS(1040), Moment { paused: true, ..playing(1000) }), Step::Wait(None));
    }

    #[test]
    fn sixty_frames_a_second_become_thirty() {
        let mut moment = playing(0);
        let mut shown = 0;
        for frame in 0..60u64 {
            let pts = Duration::from_micros(frame * 16_667);
            moment.clock = pts;
            if pace(pts, moment) == Step::Show {
                moment.last_shown = Some(pts);
                shown += 1;
            }
        }
        assert_eq!(shown, 30);
        // 29.97 fps keeps every picture.
        let mut moment = playing(0);
        let kept = (0..30u64)
            .filter(|frame| {
                let pts = Duration::from_micros(frame * 33_367);
                moment.clock = pts;
                let show = pace(pts, moment) == Step::Show;
                if show {
                    moment.last_shown = Some(pts);
                }
                show
            })
            .count();
        assert_eq!(kept, 30);
    }

    #[test]
    fn after_a_seek_the_first_picture_shows_even_paused_and_older_ones_never() {
        let seek = Moment { paused: true, preroll: true, ..playing(5000) };
        // From the key frame before the target: dropped, even if the decoder is slow.
        assert_eq!(pace(MS(3000), Moment { starving: true, ..seek }), Step::Drop);
        // The first one at the target shows while paused; the next ones wait for the resume.
        assert_eq!(pace(MS(5010), seek), Step::Show);
        let after = Moment { preroll: false, last_shown: Some(MS(5010)), ..seek };
        assert_eq!(pace(MS(5050), after), Step::Wait(None));
    }

    #[test]
    fn a_starving_decoder_shows_late_pictures_rather_than_none() {
        let slow = Moment { last_shown: Some(MS(800)), starving: true, ..playing(1500) };
        assert_eq!(pace(MS(900), slow), Step::Show);
        assert_eq!(pace(MS(900), Moment { starving: false, ..slow }), Step::Drop);
    }

    #[test]
    fn the_padding_rows_of_a_decoded_buffer_are_cropped() {
        let full = Area { x: 0, y: 0, width: 640, height: 360 };
        // No aperture: the wanted size, clipped to the buffer.
        assert_eq!(visible(Size::new(640, 368), None, Size::new(640, 360)), full);
        assert_eq!(
            visible(Size::new(288, 162), None, Size::new(640, 360)),
            Area { width: 288, height: 162, ..full }
        );
        // A declared aperture wins; one outside the buffer is ignored.
        let aperture = Area { x: 0, y: 4, width: 640, height: 360 };
        assert_eq!(visible(Size::new(640, 368), Some(aperture), Size::new(640, 368)), aperture);
        let outside = Area { y: 16, ..aperture };
        assert_eq!(visible(Size::new(640, 368), Some(outside), Size::new(640, 360)), full);
        assert_eq!(
            visible(Size::new(640, 368), Some(Area { width: 0, ..aperture }), Size::new(640, 360)),
            full
        );
    }

    #[test]
    fn the_first_visible_row_follows_the_stride_sign() {
        let area = Area { x: 2, y: 3, width: 4, height: 4 };
        // Top-down: three rows down, two pixels across.
        assert_eq!(first_row(0, 64, area), Some(3 * 64 + 8));
        // Bottom-up: the top row is the last in memory, the next rows go back.
        let scan0 = contiguous_scan0(-64, 10);
        assert_eq!(scan0, 9 * 64);
        assert_eq!(first_row(scan0, -64, area), Some(6 * 64 + 8));
        assert_eq!(first_row(0, -64, area), None, "before the buffer");
        assert_eq!(contiguous_scan0(64, 10), 0);
    }

    #[test]
    fn media_foundation_units_and_packed_sizes() {
        assert_eq!(from_hns(10_000_000), Duration::from_secs(1));
        assert_eq!(from_hns(-5), Duration::ZERO);
        assert_eq!(to_hns(MS(1500)), 15_000_000);
        assert_eq!(pack(Size::new(1280, 720)), (1280 << 32) | 720);
        assert_eq!(unpack(pack(Size::new(640, 368))), Size::new(640, 368));
    }

    #[test]
    fn url_classification_distinguishes_remote_http_from_local_and_file() {
        assert!(is_remote_url("https://music.psytify.dev/v1/media?t=secret"));
        assert!(is_remote_url("http://127.0.0.1:8080/v1/media?t=1"));
        assert!(is_remote_url("HTTPS://example.com/clip"));
        assert!(!is_remote_url("file:///C:/Users/test/clip.mp4"));
        assert!(!is_remote_url("file:///tmp/clip.mp4"));
        assert!(!is_remote_url(r"C:\Users\test\clip.mp4"));
        assert!(!is_remote_url("/tmp/clip.mp4"));
        assert!(!is_remote_url(""));
    }

    #[test]
    fn temp_file_has_clip_mp4_name_and_removes_itself_on_drop() {
        let dir = std::env::temp_dir().join(format!("psytify-reader-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (first, _) = TempFile::create_in(&dir).unwrap();
        let (second, _) = TempFile::create_in(&dir).unwrap();
        let p1 = first.path().to_path_buf();
        let p2 = second.path().to_path_buf();
        assert_ne!(p1, p2);
        let name1 = p1.file_name().unwrap().to_str().unwrap();
        assert!(name1.starts_with("clip-") && name1.ends_with(".mp4"), "{name1}");
        assert!(p1.exists() && p2.exists());
        drop(first);
        assert!(!p1.exists());
        assert!(p2.exists());
        drop(second);
        assert!(!p2.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_clip_sweep_removes_only_old_clip_mp4_files() {
        let dir = std::env::temp_dir().join(format!("psytify-sweep-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let old_clip = dir.join("clip-99-0.mp4");
        let fresh_clip = dir.join("clip-99-1.mp4");
        let unrelated = dir.join("other-99-0.mp4");
        fs::write(&old_clip, b"old").unwrap();
        fs::write(&fresh_clip, b"fresh").unwrap();
        fs::write(&unrelated, b"keep").unwrap();

        let now = SystemTime::now();
        let two_hours_ago = now - Duration::from_secs(7200);
        let ten_mins_ago = now - Duration::from_secs(600);
        fs::File::options().write(true).open(&old_clip).unwrap().set_modified(two_hours_ago).unwrap();
        fs::File::options().write(true).open(&fresh_clip).unwrap().set_modified(ten_mins_ago).unwrap();
        fs::File::options().write(true).open(&unrelated).unwrap().set_modified(two_hours_ago).unwrap();

        sweep_stale_clips_in(&dir, STALE_CLIP_AGE, now);
        assert!(!old_clip.exists(), "stale clip-*.mp4 must be swept");
        assert!(fresh_clip.exists(), "recent clip-*.mp4 must be kept");
        assert!(unrelated.exists(), "unrelated files must be untouched");
        let _ = fs::remove_dir_all(&dir);
    }
}
