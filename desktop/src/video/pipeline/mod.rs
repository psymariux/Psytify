//! The video player: video only (the audio stays the core's, which the video follows), reduced to the
//! pixels of the box and to 30 frames per second, in BGRA in the place of the last frame (`slot`).
//!
//! Two backends behind the same `Pipeline` contract (`open`, `fit_to`, `measure`, `shared`, `discard`,
//! `Controls`): GStreamer on Linux (`gst`) and Media Foundation on Windows (`mf`), which ships with the
//! system, so the Windows exe needs no extra runtime. Opening and closing block and run on a thread of
//! their own; pause, seek and position are fast and the UI asks for them. Errors may contain the signed
//! address: they are never kept, they become only "did not open" or "stopped".

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use tokio::sync::Notify;

use super::size::Size;
use super::slot::{Frame, FrameSlot};

#[cfg(target_os = "linux")]
mod gst;
#[cfg(target_os = "linux")]
pub use gst::Pipeline;

#[cfg(windows)]
mod mf;
#[cfg(windows)]
pub use mf::Pipeline;

// The pure decisions of the Media Foundation reader (clock, pacing, visible area): compiled on Linux
// too, for the tests.
#[cfg(any(windows, test))]
mod reader;

/// Frames per second at most: a 60 fps video is halved (60 costs twice as much, `05-video-spike.md`
/// §4.1).
pub const MAX_FPS: u32 = 30;

/// With this environment variable, at the close of each pipeline one line on stderr: frames copied
/// and shown, timings, duration (for the measures in `docs/PERFORMANCE.md`). Never the address.
const STATS_VAR: &str = "PSYTIFY_VIDEO_STATS";

/// What the decoding threads and the UI say to each other: the frame's place, the wake-up and two signals.
#[derive(Debug, Default)]
pub struct Shared {
    pub slot: FrameSlot,
    /// A wake-up for the UI: a new frame in the empty place, an error or the end. It holds at most
    /// one permit (`Notify`): the wake-ups do not pile up.
    pub wake: Notify,
    failed: AtomicBool,
    ended: AtomicBool,
    frames: AtomicU64,
    shown: AtomicU64,
}

impl Shared {
    /// The stream stopped (network or decoder error).
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    /// The video reached the end.
    pub fn ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    /// The UI took a frame from the place (for the `PSYTIFY_VIDEO_STATS` line).
    pub fn mark_shown(&self) {
        self.shown.fetch_add(1, Ordering::Relaxed);
    }

    fn fail(&self) {
        self.failed.store(true, Ordering::Release);
        self.wake.notify_one();
    }

    fn set_ended(&self, ended: bool) {
        self.ended.store(ended, Ordering::Release);
        if ended {
            self.wake.notify_one();
        }
    }

    /// The `PSYTIFY_VIDEO_STATS` line, if asked for.
    fn report(&self, opened_at: Instant, native: Size, target: Size) {
        if std::env::var_os(STATS_VAR).is_none() {
            return;
        }
        let secs = opened_at.elapsed().as_secs_f64();
        let copied = self.frames.load(Ordering::Relaxed);
        let shown = self.shown.load(Ordering::Relaxed);
        eprintln!(
            "video: {copied} fotogrammi copiati, {shown} mostrati in {secs:.1} s ({:.1}/s), {}x{} -> {}x{}",
            shown as f64 / secs.max(0.001),
            native.width,
            native.height,
            target.width,
            target.height,
        );
    }
}

/// Puts decoded pictures into the place, reusing the buffer of the frame the UI did not take.
struct Copier {
    shared: Arc<Shared>,
    spare: Mutex<Option<Vec<u8>>>,
}

impl Copier {
    fn new(shared: Arc<Shared>) -> Self {
        Self { shared, spare: Mutex::new(None) }
    }

    /// `fill` writes the `width` x `height` BGRA pixels into the (cleared) buffer; a picture it cannot
    /// read (`false`) is skipped, it does not stop the video.
    fn deliver(&self, width: u32, height: u32, fill: impl FnOnce(&mut Vec<u8>) -> bool) {
        let mut bgra = self.spare.lock().unwrap_or_else(PoisonError::into_inner).take().unwrap_or_default();
        bgra.clear();
        bgra.reserve(Frame::len_of(width, height));
        if !fill(&mut bgra) || bgra.len() != Frame::len_of(width, height) {
            *self.spare.lock().unwrap_or_else(PoisonError::into_inner) = Some(bgra);
            return;
        }
        let put = self.shared.slot.put(Frame { width, height, bgra });
        self.shared.frames.fetch_add(1, Ordering::Relaxed);
        if let Some(spare) = put.spare {
            *self.spare.lock().unwrap_or_else(PoisonError::into_inner) = Some(spare);
        }
        if put.wake {
            self.shared.wake.notify_one();
        }
    }
}

/// Appends to `out` `rows` rows of `row` bytes, top to bottom: the first starts at byte `first` of
/// `bytes`, each next one `stride` bytes further (negative for a picture stored bottom-up). `false`,
/// with nothing appended, if a row falls outside `bytes` or the rows overlap.
fn copy_rows(bytes: &[u8], first: usize, stride: isize, row: usize, rows: usize, out: &mut Vec<u8>) -> bool {
    if row == 0 || rows == 0 {
        return false;
    }
    if rows > 1 && stride.unsigned_abs() < row {
        return false;
    }
    let start = |index: usize| -> Option<usize> {
        let offset = stride.checked_mul(isize::try_from(index).ok()?)?;
        first.checked_add_signed(offset)
    };
    let fits =
        |index: usize| start(index).and_then(|at| at.checked_add(row)).is_some_and(|end| end <= bytes.len());
    // The rows lie on a line: if the first and the last fit, all of them do.
    if !fits(0) || !fits(rows - 1) {
        return false;
    }
    if stride == row as isize {
        out.extend_from_slice(&bytes[first..first + row * rows]);
        return true;
    }
    for index in 0..rows {
        let Some(at) = start(index) else { return false };
        out.extend_from_slice(&bytes[at..at + row]);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3 x 2 picture with 4-byte pixels numbered row by row, rows padded to `stride` bytes.
    fn picture(stride: usize, rows: usize) -> Vec<u8> {
        let mut bytes = vec![0xEE; stride * rows];
        for r in 0..rows {
            for b in 0..12 {
                bytes[r * stride + b] = (r * 12 + b) as u8;
            }
        }
        bytes
    }

    #[test]
    fn contiguous_and_padded_rows_copy_to_tight_rows() {
        let tight: Vec<u8> = (0..24).collect();
        let mut out = Vec::new();
        assert!(copy_rows(&picture(12, 2), 0, 12, 12, 2, &mut out));
        assert_eq!(out, tight);
        out.clear();
        // Rows aligned to 16 bytes: the padding never reaches the frame.
        assert!(copy_rows(&picture(16, 2), 0, 16, 12, 2, &mut out));
        assert_eq!(out, tight);
    }

    #[test]
    fn a_bottom_up_picture_is_read_from_its_last_row_upwards() {
        // Stored bottom-up: memory row 1 is the top of the picture.
        let bytes = picture(16, 2);
        let mut out = Vec::new();
        assert!(copy_rows(&bytes, 16, -16, 12, 2, &mut out));
        assert_eq!(&out[..12], &bytes[16..28]);
        assert_eq!(&out[12..], &bytes[..12]);
    }

    #[test]
    fn rows_outside_the_buffer_or_overlapping_are_refused_untouched() {
        let bytes = picture(16, 2);
        let mut out = Vec::new();
        assert!(!copy_rows(&bytes, 0, 16, 12, 3, &mut out), "one row too many");
        assert!(!copy_rows(&bytes, 0, -16, 12, 2, &mut out), "bottom-up from the first row");
        assert!(!copy_rows(&bytes, 0, 8, 12, 2, &mut out), "rows overlap");
        assert!(!copy_rows(&bytes, 0, 16, 0, 2, &mut out));
        assert!(out.is_empty());
    }

    #[test]
    fn a_frame_of_the_wrong_length_is_skipped_and_its_buffer_kept() {
        let copier = Copier::new(Arc::new(Shared::default()));
        copier.deliver(2, 1, |out| {
            out.extend_from_slice(&[1; 4]);
            true
        });
        assert!(!copier.shared.slot.is_full(), "half a frame never reaches the UI");
        copier.deliver(2, 1, |out| {
            out.extend_from_slice(&[1; 8]);
            true
        });
        assert_eq!(copier.shared.slot.take().map(|frame| frame.bgra), Some(vec![1; 8]));
    }
}
