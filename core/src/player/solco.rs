//! *Il solco* (the groove): the shape of a song, carved from its own audio while it arrives (D-055).
//!
//! A song is [`BINS`] equal stretches of time, each with the strength of its sound before equaliser and volume.
//! Two hands carve it. A thread decodes the bytes already downloaded through a reader that only waits, so it asks
//! the server for nothing and never moves the download; and the playing decoder ([`Carved`]) writes what it plays,
//! so the line is carved under the playhead also after a far seek. A whole groove is kept on disk and drawn in the
//! lists. Nothing is carved until a frontend that draws it calls [`open`].

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use rodio::source::SeekError;
use rodio::{ChannelCount, SampleRate, Source};
use uuid::Uuid;

use super::decoder::SymphoniaSource;
use super::stream::StreamBuffer;

/// The stretches of a song.
pub const BINS: usize = 480;
/// How long a groove takes to settle on its own loudest once it is whole.
pub const SETTLE: Duration = Duration::from_millis(400);
/// The strength drawn full while the loudest of the song is not known: what is drawn does not move.
const ASSUMED_LOUDEST: f32 = 0.35;
/// The least height of a carved stretch.
const LEAST: f32 = 0.1;
/// Grooves kept on disk.
const KEPT: usize = 2048;
/// Tracks waiting to be carved, at most: each holds its file open.
const WAITING: usize = 64;
const MAGIC: &[u8; 8] = b"SOLCO001";
const RECORD: usize = 16 + 8 + BINS;
/// Frames between two rests of the carving thread, and the rest: it stays far below the player.
const STINT: usize = 48_000;
const REST: Duration = Duration::from_millis(3);

/// The groove of one file of a song.
pub struct Solco {
    /// The length of the file: another file of the same song (FLAC, YouTube) is carved again.
    length: u64,
    /// The strength of each stretch, NaN until it is carved.
    bins: Vec<AtomicU32>,
    /// The loudest and when it was known; `None` for a groove read from disk, already settled.
    whole: OnceLock<(f32, Option<Instant>)>,
    /// Nobody is carving it any more.
    over: AtomicBool,
}

impl Solco {
    fn new(length: u64) -> Self {
        Self {
            length,
            bins: (0..BINS).map(|_| AtomicU32::new(f32::NAN.to_bits())).collect(),
            whole: OnceLock::new(),
            over: AtomicBool::new(false),
        }
    }

    /// A groove whose shape is known.
    fn known(length: u64, shape: impl Iterator<Item = f32>) -> Self {
        let groove = Self::new(length);
        for (bin, value) in groove.bins.iter().zip(shape) {
            bin.store(value.to_bits(), Ordering::Relaxed);
        }
        let _ = groove.whole.set((1.0, None));
        groove.over.store(true, Ordering::Relaxed);
        groove
    }

    /// A groove made of `shape` (0 to 1 a stretch), for galleries and tests.
    pub fn sample(shape: impl Fn(f32) -> f32) -> Arc<Self> {
        Arc::new(Self::known(0, (0..BINS).map(|ix| shape(ix as f32 / BINS as f32))))
    }

    /// Every stretch is carved.
    pub fn is_whole(&self) -> bool {
        self.whole.get().is_some()
    }

    /// The line is still changing: it is being carved, or it is settling on its loudest.
    pub fn is_moving(&self) -> bool {
        match self.whole.get() {
            Some((_, since)) => since.is_some_and(|since| since.elapsed() < SETTLE),
            None => !self.over.load(Ordering::Relaxed),
        }
    }

    fn at(&self, ix: usize) -> Option<f32> {
        let value = f32::from_bits(self.bins[ix].load(Ordering::Relaxed));
        (!value.is_nan()).then_some(value)
    }

    /// The heights (0 to 1) of `bars` bars over the song; `None` where nothing is carved yet. With `still` the
    /// line jumps to its final heights instead of settling on them.
    pub fn heights(&self, bars: usize, still: bool) -> Vec<Option<f32>> {
        let loudest = match self.whole.get() {
            None => ASSUMED_LOUDEST,
            Some((loudest, None)) => *loudest,
            Some((loudest, _)) if still => *loudest,
            Some((loudest, Some(since))) => {
                let t = (since.elapsed().as_secs_f32() / SETTLE.as_secs_f32()).min(1.0);
                let eased = 1.0 - (1.0 - t).powi(3);
                ASSUMED_LOUDEST + (loudest - ASSUMED_LOUDEST) * eased
            }
        };
        (0..bars)
            .map(|bar| {
                let from = (bar * BINS / bars).min(BINS - 1);
                let to = ((bar + 1) * BINS / bars).clamp(from + 1, BINS);
                let (sum, count) = (from..to)
                    .filter_map(|ix| self.at(ix))
                    .fold((0.0, 0), |(sum, count), value| (sum + value, count + 1));
                (count > 0).then(|| (sum / count as f32 / loudest).powf(1.5).clamp(LEAST, 1.0))
            })
            .collect()
    }

    /// The background's value: it always has the whole stretch.
    fn carve(&self, ix: usize, strength: f32) {
        if let Some(bin) = self.bins.get(ix) {
            bin.store(strength.to_bits(), Ordering::Relaxed);
        }
    }

    /// The playhead's value: only where the background has not been.
    fn carve_heard(&self, ix: usize, strength: f32) {
        if self.bins.get(ix).is_some_and(|bin| f32::from_bits(bin.load(Ordering::Relaxed)).is_nan()) {
            self.carve(ix, strength);
        }
    }

    /// The song ended: what the container promised and did not have is silence, and the loudest is known.
    fn close(&self) {
        let mut values: Vec<f32> = (0..BINS).map(|ix| self.at(ix).unwrap_or(0.0)).collect();
        for (ix, value) in values.iter().enumerate() {
            self.carve(ix, *value);
        }
        values.sort_by(f32::total_cmp);
        let loudest = values[BINS * 98 / 100].max(1e-3);
        let _ = self.whole.set((loudest, Some(Instant::now())));
    }

    fn write(&self, track: Uuid, out: &mut Vec<u8>) {
        let loudest = self.whole.get().map_or(1.0, |(loudest, _)| *loudest);
        out.extend_from_slice(track.as_bytes());
        out.extend_from_slice(&self.length.to_le_bytes());
        out.extend(
            (0..BINS).map(|ix| ((self.at(ix).unwrap_or(0.0) / loudest).min(1.0) * 255.0).round() as u8),
        );
    }
}

/// The grooves of the app.
#[derive(Default)]
struct Shelf {
    file: Option<PathBuf>,
    /// The whole ones, and their tracks from the least to the most recent.
    kept: HashMap<Uuid, Arc<Solco>>,
    order: VecDeque<Uuid>,
    /// The track playing, and what tells its carving thread to stop waiting for bytes.
    playing: Option<(Uuid, Arc<Solco>, Arc<AtomicBool>)>,
    /// The tracks to carve before they play, and the last one asked for.
    ahead: VecDeque<(Uuid, StreamBuffer)>,
    ahead_last: Option<Uuid>,
    ahead_busy: bool,
}

impl Shelf {
    fn keep(&mut self, track: Uuid, groove: Arc<Solco>) {
        self.order.retain(|id| *id != track);
        self.order.push_back(track);
        self.kept.insert(track, groove);
        while self.order.len() > KEPT {
            if let Some(oldest) = self.order.pop_front() {
                self.kept.remove(&oldest);
            }
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(MAGIC.len() + self.order.len() * RECORD);
        out.extend_from_slice(MAGIC);
        for track in &self.order {
            if let Some(groove) = self.kept.get(track) {
                groove.write(*track, &mut out);
            }
        }
        out
    }
}

/// Reads the grooves of a file; a file cut short gives the ones before the cut.
fn parse(bytes: &[u8]) -> Vec<(Uuid, Arc<Solco>)> {
    let Some(records) = bytes.strip_prefix(MAGIC) else { return Vec::new() };
    records
        .as_chunks::<RECORD>()
        .0
        .iter()
        .filter_map(|record| {
            let track = Uuid::from_slice(&record[..16]).ok()?;
            let length = u64::from_le_bytes(record[16..24].try_into().ok()?);
            let shape = record[24..].iter().map(|value| f32::from(*value) / 255.0);
            Some((track, Arc::new(Solco::known(length, shape))))
        })
        .collect()
}

static SHELF: OnceLock<Mutex<Shelf>> = OnceLock::new();

/// `None` until [`open`]: nothing is carved.
fn shelf() -> Option<MutexGuard<'static, Shelf>> {
    SHELF.get().map(|shelf| shelf.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Starts carving, with the grooves kept in `file`; `None` keeps them for this run only.
pub fn open(file: Option<PathBuf>) {
    let mut fresh = false;
    SHELF.get_or_init(|| {
        fresh = true;
        Mutex::new(Shelf { file: file.clone(), ..Shelf::default() })
    });
    let Some(path) = file.filter(|_| fresh) else { return };
    spawn("solco-read", move || {
        let Ok(bytes) = std::fs::read(&path) else { return };
        let read = parse(&bytes);
        let Some(mut shelf) = shelf() else { return };
        for (track, groove) in read {
            if !shelf.kept.contains_key(&track) {
                shelf.keep(track, groove);
            }
        }
    });
}

/// The groove of a track: the one being carved if it is playing, else the one kept from an earlier listen.
pub fn of(track: Uuid) -> Option<Arc<Solco>> {
    let shelf = shelf()?;
    match &shelf.playing {
        Some((playing, groove, _)) if *playing == track => Some(Arc::clone(groove)),
        _ => shelf.kept.get(&track).cloned(),
    }
}

/// Puts a groove on the shelf as if the track had been heard, for galleries and fixtures.
pub fn put(track: Uuid, groove: Arc<Solco>) {
    if let Some(mut shelf) = shelf() {
        shelf.keep(track, groove);
    }
}

fn length_of(stream: &StreamBuffer) -> u64 {
    stream.total().map_or(0, |total| total as u64)
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) -> bool {
    std::thread::Builder::new().name(name.into()).spawn(run).is_ok()
}

/// `track` starts to play from `stream`: its groove, to carve also while it plays, or `None` if it is known.
pub(super) fn play(track: Uuid, stream: &StreamBuffer) -> Option<Arc<Solco>> {
    let mut shelf = shelf()?;
    let length = length_of(stream);
    let known = shelf.kept.get(&track).filter(|groove| groove.length == length).cloned();
    let groove = known.clone().unwrap_or_else(|| Arc::new(Solco::new(length)));
    let stop = Arc::new(AtomicBool::new(false));
    if let Some((_, _, before)) = shelf.playing.replace((track, Arc::clone(&groove), Arc::clone(&stop))) {
        before.store(true, Ordering::Relaxed);
    }
    if known.is_some() {
        return None;
    }
    drop(shelf);
    let (carved, bytes) = (Arc::clone(&groove), stream.clone());
    if !spawn("solco", move || run(track, &carved, &bytes, stop)) {
        groove.over.store(true, Ordering::Relaxed);
    }
    Some(groove)
}

/// Carves a track that will play soon, or a file just saved, when the ones before it are done.
pub(crate) fn ahead(track: Uuid, stream: &StreamBuffer) {
    let Some(mut shelf) = shelf() else { return };
    let length = length_of(stream);
    if shelf.ahead.len() >= WAITING
        || shelf.ahead_last == Some(track)
        || shelf.kept.get(&track).is_some_and(|groove| groove.length == length)
    {
        return;
    }
    shelf.ahead_last = Some(track);
    shelf.ahead.push_back((track, stream.clone()));
    if !shelf.ahead_busy {
        shelf.ahead_busy = spawn("solco-ahead", carve_ahead);
    }
}

fn carve_ahead() {
    loop {
        let next = shelf().and_then(|mut shelf| {
            let next = shelf.ahead.pop_front();
            shelf.ahead_busy = next.is_some();
            next
        });
        let Some((track, stream)) = next else { return };
        run(track, &Arc::new(Solco::new(length_of(&stream))), &stream, Arc::default());
    }
}

/// Carves `groove` from the start of `stream` to its end and keeps it if it is whole.
fn run(track: Uuid, groove: &Arc<Solco>, stream: &StreamBuffer, stop: Arc<AtomicBool>) {
    if carve(groove, stream, stop) {
        keep(track, groove);
    }
    groove.over.store(true, Ordering::Relaxed);
}

/// `false` when the bytes ended before the song.
fn carve(groove: &Solco, stream: &StreamBuffer, stop: Arc<AtomicBool>) -> bool {
    let Ok(mut source) = SymphoniaSource::open(Box::new(stream.passive_reader(stop))) else { return false };
    let channels = usize::from(source.channels().get());
    let promised = source.frames().filter(|frames| *frames > 0);
    let mut bin = Bin::default();
    // Without a length in the container the stretches are only known at the end: short ones are kept until then.
    let mut loose: Vec<f32> = Vec::new();
    let mut at = 0;
    let mut frames = 0u64;
    while let Some(sum) = (0..channels).try_fold(0.0f32, |sum, _| source.next().map(|sample| sum + sample)) {
        let ix = match promised {
            Some(promised) => usize::try_from(frames * BINS as u64 / promised).unwrap_or(BINS).min(BINS - 1),
            None => usize::try_from(frames / 4096).unwrap_or(usize::MAX),
        };
        if ix != at {
            match promised {
                Some(_) => groove.carve(at, bin.take()),
                None => loose.push(bin.take()),
            }
            at = ix;
        }
        bin.feed(sum / channels as f32);
        frames += 1;
        if frames.is_multiple_of(STINT as u64) {
            std::thread::sleep(REST);
        }
    }
    match promised {
        Some(_) => groove.carve(at, bin.take()),
        None => loose.push(bin.take()),
    }
    // The decoder ends in the same way at the end of the song and when the bytes stop coming.
    if frames == 0
        || !(stream.is_complete() || promised.is_some_and(|promised| frames * 100 >= promised * 97))
    {
        return false;
    }
    if promised.is_none() {
        for ix in 0..BINS {
            groove.carve(ix, loose[ix * loose.len() / BINS]);
        }
    }
    groove.close();
    true
}

fn keep(track: Uuid, groove: &Arc<Solco>) {
    /// One writer at a time.
    static WRITING: Mutex<()> = Mutex::new(());
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let Some((file, bytes)) = shelf().map(|mut shelf| {
        shelf.keep(track, Arc::clone(groove));
        (shelf.file.clone(), shelf.bytes())
    }) else {
        return;
    };
    if let Some(file) = file {
        // A groove that cannot be saved is carved again at the next listen.
        let _ = save(&file, &bytes);
    }
}

fn save(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let fresh = file.with_extension("new");
    std::fs::write(&fresh, bytes)?;
    std::fs::rename(fresh, file)
}

/// The strength of a stretch while its frames go by.
#[derive(Default)]
struct Bin {
    sum: f32,
    frames: u32,
}

impl Bin {
    #[inline]
    fn feed(&mut self, mono: f32) {
        self.sum += mono * mono;
        self.frames += 1;
    }

    fn take(&mut self) -> f32 {
        let strength = if self.frames == 0 { 0.0 } else { (self.sum / self.frames as f32).sqrt() };
        *self = Self::default();
        strength
    }
}

/// The playing decoder, carving what it plays.
pub(super) struct Carved {
    inner: SymphoniaSource,
    groove: Option<Arc<Solco>>,
    channels: usize,
    promised: u64,
    frame: u64,
    sum: f32,
    filled: usize,
    at: usize,
    bin: Bin,
}

impl Carved {
    pub(super) fn new(inner: SymphoniaSource, groove: Option<Arc<Solco>>) -> Self {
        let promised = inner.frames().unwrap_or(0);
        Self {
            groove: groove.filter(|_| promised > 0),
            channels: usize::from(inner.channels().get()),
            inner,
            promised,
            frame: 0,
            sum: 0.0,
            filled: 0,
            at: 0,
            bin: Bin::default(),
        }
    }

    fn stretch(&self) -> usize {
        usize::try_from(self.frame * BINS as u64 / self.promised).unwrap_or(BINS).min(BINS - 1)
    }

    #[inline]
    fn hear(&mut self, sample: f32) {
        self.sum += sample;
        self.filled += 1;
        if self.filled < self.channels {
            return;
        }
        self.bin.feed(self.sum / self.channels as f32);
        (self.sum, self.filled) = (0.0, 0);
        self.frame += 1;
        let ix = self.stretch();
        if ix != self.at {
            let strength = self.bin.take();
            if let Some(groove) = &self.groove {
                groove.carve_heard(self.at, strength);
                if groove.is_whole() {
                    self.groove = None;
                }
            }
            self.at = ix;
        }
    }
}

impl Iterator for Carved {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<f32> {
        let sample = self.inner.next()?;
        if self.groove.is_some() {
            self.hear(sample);
        }
        Some(sample)
    }
}

impl Source for Carved {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.inner.try_seek(pos)?;
        if self.groove.is_some() {
            self.frame = (pos.as_secs_f64() * f64::from(self.sample_rate().get())) as u64;
            self.at = self.stretch();
            self.bin = Bin::default();
            (self.sum, self.filled) = (0.0, 0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 16-bit mono WAV at 8 kHz: a quiet half, then a loud one.
    fn quiet_then_loud(seconds: usize) -> Vec<u8> {
        let frames = seconds * 8_000;
        let data = u32::try_from(frames * 2).unwrap();
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        for value in [1u16, 1] {
            wav.extend_from_slice(&value.to_le_bytes());
        }
        wav.extend_from_slice(&8_000u32.to_le_bytes());
        wav.extend_from_slice(&16_000u32.to_le_bytes());
        for value in [2u16, 16] {
            wav.extend_from_slice(&value.to_le_bytes());
        }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data.to_le_bytes());
        for frame in 0..frames {
            let gain = if frame < frames / 2 { 0.05 } else { 0.5 };
            let sample = (frame as f32 * 0.3).sin() * gain * f32::from(i16::MAX);
            wav.extend_from_slice(&(sample as i16).to_le_bytes());
        }
        wav
    }

    fn carved(stream: &StreamBuffer) -> (Solco, bool) {
        let groove = Solco::new(length_of(stream));
        let whole = carve(&groove, stream, Arc::default());
        (groove, whole)
    }

    #[test]
    fn a_quiet_half_is_low_and_a_loud_one_is_high() {
        let (groove, whole) = carved(&StreamBuffer::from_bytes(quiet_then_loud(12)));
        assert!(whole && groove.is_whole());
        let heights: Vec<f32> = groove.heights(100, true).into_iter().flatten().collect();
        assert_eq!(heights.len(), 100);
        assert!(heights[..48].iter().all(|height| *height < 0.15), "{heights:?}");
        assert!(heights[52..].iter().all(|height| *height > 0.9), "{heights:?}");
    }

    #[test]
    fn what_is_drawn_while_carving_does_not_move() {
        let groove = Solco::new(0);
        groove.carve(0, 0.05);
        let before = groove.heights(BINS, false)[0];
        groove.carve(1, 0.9);
        assert_eq!(groove.heights(BINS, false)[0], before);
        assert_eq!(groove.heights(BINS, false)[1], Some(1.0));
        assert_eq!(groove.heights(BINS, false)[2], None, "not carved yet");
    }

    #[test]
    fn the_playhead_does_not_replace_what_the_thread_carved() {
        let groove = Solco::new(0);
        groove.carve(3, 0.2);
        groove.carve_heard(3, 0.9);
        groove.carve_heard(4, 0.3);
        assert_eq!((groove.at(3), groove.at(4)), (Some(0.2), Some(0.3)));
        groove.carve(4, 0.1);
        assert_eq!(groove.at(4), Some(0.1), "the whole stretch replaces a part of it");
    }

    #[test]
    fn a_far_seek_carves_under_the_playhead() {
        let source =
            SymphoniaSource::open(Box::new(std::io::Cursor::new(quiet_then_loud(12)))).expect("a valid file");
        let groove = Arc::new(Solco::new(0));
        let mut playing = Carved::new(source, Some(Arc::clone(&groove)));
        playing.try_seek(Duration::from_secs(9)).expect("the file seeks");
        assert_eq!(playing.by_ref().take(8_000).count(), 8_000);
        assert!(groove.at(BINS / 4).is_none(), "the skipped part is still a line");
        let under = groove.at(BINS * 38 / 48).expect("carved while playing");
        assert!((0.3..0.4).contains(&under), "{under}");
    }

    #[test]
    fn a_download_that_stops_is_not_a_whole_groove() {
        let bytes = quiet_then_loud(12);
        let stream = StreamBuffer::new();
        stream.set_total(bytes.len(), true);
        stream.write_at(0, &bytes[..bytes.len() / 3]);
        stream.cancel();
        let (groove, whole) = carved(&stream);
        assert!(!whole && !groove.is_whole());
        assert!(groove.at(10).is_some() && groove.at(BINS - 1).is_none());
    }

    #[test]
    fn carving_asks_the_download_for_nothing() {
        let bytes = quiet_then_loud(12);
        let stream = StreamBuffer::new();
        stream.set_total(bytes.len(), true);
        stream.hold_at(4_096);
        stream.write_at(0, &bytes[..8_192]);
        let stop = Arc::new(AtomicBool::new(false));
        let (groove, thread_stream, thread_stop) =
            (Arc::new(Solco::new(0)), stream.clone(), Arc::clone(&stop));
        let thread_groove = Arc::clone(&groove);
        let thread = std::thread::spawn(move || carve(&thread_groove, &thread_stream, thread_stop));
        while groove.at(5).is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis(50));
        assert!(stream.is_held(), "a head kept warm stays a head");
        assert_eq!(stream.write_at(8_192, &bytes[8_192..8_200]), super::super::stream::Next::Continue(8_200));
        stop.store(true, Ordering::Relaxed);
        assert!(!thread.join().unwrap(), "another track plays: the thread stops waiting");
    }

    #[test]
    fn grooves_survive_the_disk_and_the_oldest_go_first() {
        let mut shelf = Shelf::default();
        for n in 0..KEPT + 3 {
            let groove = Solco::known(n as u64, (0..BINS).map(|ix| ix as f32 / BINS as f32));
            shelf.keep(Uuid::from_u128(n as u128), Arc::new(groove));
        }
        let mut bytes = shelf.bytes();
        let read = parse(&bytes);
        assert_eq!(read.len(), KEPT);
        assert_eq!((read[0].0, read[0].1.length), (Uuid::from_u128(3), 3));
        let half = read[0].1.at(BINS / 2).unwrap();
        assert!((half - 0.5).abs() < 0.01, "{half}");
        bytes.truncate(bytes.len() - 7);
        assert_eq!(parse(&bytes).len(), KEPT - 1, "a file cut short keeps the others");
        assert!(parse(b"something else").is_empty());
    }
}
