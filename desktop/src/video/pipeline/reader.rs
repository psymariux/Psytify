//! The pure decisions of the Media Foundation reader (`mf`), kept apart so they are tested on every OS:
//! the video's own clock, when to show, hold or drop a decoded picture, and which part of the decoded
//! buffer is the picture.
//!
//! GStreamer runs its pipeline on a clock and drops nothing but what `videorate` caps; the source
//! reader just hands out decoded samples, so the pacing is ours: a sample waits for its time on this
//! clock, a late one is dropped, and the drift check of the plan compares this clock with the audio's.
#![cfg_attr(not(windows), allow(dead_code))]

use std::time::{Duration, Instant};

use super::super::size::Size;
use super::MAX_FPS;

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
}
