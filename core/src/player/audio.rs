//! Wrapper for rodio: one audio output open for the whole life of the app and a `Player` per track.
//!
//! The position a track reports is the one being heard, not the one being read: the samples the mixer hands
//! the sound card are heard only after the card's buffer and the sound server's (with Bluetooth headphones on
//! PipeWire about 270 ms, plus half the 46 ms buffer). Without this the synced lyrics and the progress line ran ahead of the voice.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::ChannelCount;
use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::{self, FromSample, SizedSample};
use rodio::mixer::Mixer;
#[cfg(any(test, feature = "test-support"))]
use rodio::mixer::MixerSource;
use rodio::source::SeekError;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, SampleRate, Source};
use uuid::Uuid;

use super::decoder::SymphoniaSource;
use super::eq::{BANDS, EqControl, Equalized, Settings};
use super::fade::{FadeControl, Faded};
use super::resample::Resampled;
use super::solco::{self, Carved};
use super::stream::StreamBuffer;
use crate::error::AppError;

/// Format of a detached output: stereo at 44.1 kHz, like a common sound card.
#[cfg(any(test, feature = "test-support"))]
const DETACHED_CHANNELS: ChannelCount = match ChannelCount::new(2) {
    Some(channels) => channels,
    None => ChannelCount::MIN,
};
#[cfg(any(test, feature = "test-support"))]
const DETACHED_RATE: SampleRate = match SampleRate::new(44_100) {
    Some(rate) => rate,
    None => SampleRate::MIN,
};

/// The output to keep alive: if it is destroyed the audio stops.
enum Device {
    /// Our own stream on the default card: it measures how late the samples are heard.
    Timed { _stream: cpal::Stream },
    /// rodio's, tried on every card when ours does not open; its delay is not known.
    Rodio { _sink: MixerDeviceSink },
}

/// A delay larger than this is not believed: a card that reports one is treated as reporting none.
const MAX_DELAY: Duration = Duration::from_secs(2);

/// How long after being read the samples are heard, shared with the sound card's callback.
#[derive(Default)]
struct Delay(AtomicU64);

impl Delay {
    fn get(&self) -> Duration {
        Duration::from_micros(self.0.load(Ordering::Relaxed))
    }

    fn set(&self, delay: Duration) {
        let delay = if delay > MAX_DELAY { Duration::ZERO } else { delay };
        self.0.store(u64::try_from(delay.as_micros()).unwrap_or(0), Ordering::Relaxed);
    }
}

/// The delay of one callback that fills `frames` frames at `rate`: the samples of its first frame are heard
/// `ahead` after the callback; the position stops at the end of the buffer until the next callback, so on
/// average it is ahead of the ear by `ahead` plus half the buffer.
fn heard_delay(ahead: Duration, frames: usize, rate: u32) -> Duration {
    let half = Duration::from_secs_f64(frames as f64 / f64::from(rate.max(1)) / 2.0);
    ahead + half
}

/// The point heard when `read` has been read and the samples are heard `delay` later.
fn heard(read: Duration, delay: Duration) -> Duration {
    read.saturating_sub(delay)
}

pub struct AudioOutput {
    // `None` for a detached output (`detached`), with no sound card.
    _device: Option<Device>,
    /// How late what is read is heard: zero until the card says, and for rodio's output and detached ones.
    delay: Arc<Delay>,
    /// The mixer each track goes into: the sound card's, or that of a detached output.
    mixer: Mixer,
    /// The mixer's rate: each track is converted to it before rodio, whose converter is linear.
    rate: SampleRate,
    sink: Option<Arc<Player>>,
    /// Dedicated DJ voice player mixed alongside `sink`.
    voice_sink: Option<Arc<Player>>,
    /// Set while the voice has samples to play; [`AudioOutput::is_voice_playing`] reads it.
    voice_active: Arc<AtomicBool>,
    voice_gen: Arc<AtomicU64>,
    /// Last user music volume (0..=1), stored as `f32::to_bits`.
    user_volume_bits: AtomicU32,
    /// Pause, resume and stop of the track playing, with a short fade, and its position.
    fade: Option<Arc<FadeControl>>,
    /// Seek in progress, off the interface's thread: `Player::try_seek` waits for the audio thread to run it,
    /// and in a FLAC still arriving that means waiting for the network.
    seeking: Arc<Seeking>,
    /// Equalizer shared with every track: the changes apply even while it plays.
    eq: Arc<EqControl>,
}

impl AudioOutput {
    pub fn open() -> Result<Self, AppError> {
        if let Some(output) = Self::open_timed() {
            return Ok(output);
        }
        let device = DeviceSinkBuilder::open_default_sink().map_err(|_| AppError::AudioDevice)?;
        let mixer = device.mixer().clone();
        let rate = device.config().sample_rate();
        Ok(Self::with_mixer(Some(Device::Rodio { _sink: device }), mixer, rate))
    }

    /// The default card with our own stream, set up as rodio sets up its own (the card's format, a buffer of
    /// about 50 ms) but reading in each callback how late its samples will be heard.
    fn open_timed() -> Option<Self> {
        let card = cpal::default_host().default_output_device()?;
        let supported = card.default_output_config().ok()?;
        let channels = rodio::ChannelCount::new(supported.channels())?;
        let rate = SampleRate::new(supported.sample_rate())?;
        let mut config = supported.config();
        config.buffer_size = cpal::BufferSize::Fixed(nearest_power_of_two(rate.get() / 20));
        let (mixer, source) = rodio::mixer::mixer(channels, rate);
        let delay = Arc::new(Delay::default());
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => timed_stream::<f32>(&card, config, source, &delay),
            cpal::SampleFormat::I16 => timed_stream::<i16>(&card, config, source, &delay),
            cpal::SampleFormat::I32 => timed_stream::<i32>(&card, config, source, &delay),
            cpal::SampleFormat::U16 => timed_stream::<u16>(&card, config, source, &delay),
            cpal::SampleFormat::F64 => timed_stream::<f64>(&card, config, source, &delay),
            _ => None,
        }?;
        stream.play().ok()?;
        let mut output = Self::with_mixer(Some(Device::Timed { _stream: stream }), mixer, rate);
        output.delay = delay;
        Some(output)
    }

    /// An output without a sound card, for the tests: the samples do not go to a device but come out of the
    /// [`MixerSource`] returned, to whoever reads them. Reading them advances the position and, once
    /// the whole track is read, [`Self::finished`] becomes true.
    #[cfg(any(test, feature = "test-support"))]
    pub fn detached() -> (Self, MixerSource) {
        Self::detached_at(DETACHED_CHANNELS, DETACHED_RATE)
    }

    /// A detached output in the format of a given sound card (the offline audio harness renders at 48 kHz).
    #[cfg(any(test, feature = "test-support"))]
    pub fn detached_at(channels: ChannelCount, rate: SampleRate) -> (Self, MixerSource) {
        let (mixer, source) = rodio::mixer::mixer(channels, rate);
        (Self::with_mixer(None, mixer, rate), source)
    }

    fn with_mixer(device: Option<Device>, mixer: Mixer, rate: SampleRate) -> Self {
        Self {
            _device: device,
            delay: Arc::default(),
            mixer,
            rate,
            sink: None,
            voice_sink: None,
            voice_active: Arc::new(AtomicBool::new(false)),
            voice_gen: Arc::new(AtomicU64::new(0)),
            user_volume_bits: AtomicU32::new(1.0f32.to_bits()),
            fade: None,
            seeking: Arc::default(),
            eq: EqControl::new(Settings::default()),
        }
    }

    pub fn set_equalizer(&self, settings: Settings) {
        self.eq.set(settings);
    }

    pub fn set_auto_eq_curve(&self, track_id: Uuid, gains: [f32; BANDS]) {
        self.eq.set_auto_curve(track_id, gains);
    }

    pub fn take_measured_auto_eq(&self) -> Option<(Uuid, [f32; BANDS])> {
        self.eq.take_measured_auto_eq()
    }

    /// Starts a track as it arrives, stopping the previous one. The decoder reads from the buffer and
    /// waits for the bytes not yet downloaded.
    pub fn play(&mut self, stream: &StreamBuffer, volume: f32) -> Result<(), AppError> {
        self.start(stream, volume, FadeControl::default(), None, None)
    }

    /// Opens a track like [`Self::play`] but holds it at 0:00 in silence: the source starts at zero gain, so
    /// not one sample is heard or read until [`Self::resume`]. It is how the DJ keeps the song out from under
    /// its voice.
    pub fn play_held(&mut self, stream: &StreamBuffer, volume: f32) -> Result<(), AppError> {
        self.start(stream, volume, FadeControl::held(), None, None)
    }

    /// Starts `track_id` with Automatic EQ track awareness (applying `cached_auto_eq` immediately if present,
    /// or tapping the first ~5 s of decoded PCM inside the existing pipeline if `auto_eq` is active).
    pub fn play_track(
        &mut self,
        track_id: Uuid,
        stream: &StreamBuffer,
        volume: f32,
        hold: bool,
        cached_auto_eq: Option<[f32; BANDS]>,
    ) -> Result<(), AppError> {
        let control = if hold { FadeControl::held() } else { FadeControl::default() };
        self.start(stream, volume, control, Some(track_id), cached_auto_eq)
    }

    fn start(
        &mut self,
        stream: &StreamBuffer,
        volume: f32,
        control: FadeControl,
        track_id: Option<Uuid>,
        cached_auto_eq: Option<[f32; BANDS]>,
    ) -> Result<(), AppError> {
        self.stop();
        self.user_volume_bits.store(volume.to_bits(), Ordering::Relaxed);
        let sink = Player::connect_new(&self.mixer);
        sink.set_volume(amplitude(volume));
        let eq = Arc::clone(&self.eq);
        if let Some(id) = track_id {
            eq.start_track(id, cached_auto_eq);
        }
        let source = SymphoniaSource::open(Box::new(stream.reader())).map_err(|_| AppError::AudioDecode)?;
        let fade = Arc::new(control);
        let source = Carved::new(source, track_id.and_then(|id| solco::play(id, stream)));
        let equalized = Equalized::with_track(source, eq, track_id, cached_auto_eq.is_some());
        sink.append(Faded::new(Resampled::new(equalized, self.rate), Arc::clone(&fade)));
        self.sink = Some(Arc::new(sink));
        self.fade = Some(fade);
        Ok(())
    }

    /// The press sound («Stile 1», the one of PsyStream), on its own `Player`: it never touches the music.
    pub fn play_click(&mut self) {
        const CLICK: &[u8] = include_bytes!("../../assets/click.wav");
        // Decorative: a sound that does not decode is silence, never an error on screen.
        let Ok(source) = SymphoniaSource::open(Box::new(std::io::Cursor::new(CLICK))) else { return };
        let click = Player::connect_new(&self.mixer);
        click.set_volume(0.5);
        click.append(Resampled::new(source, self.rate));
        click.detach();
    }

    /// Plays DJ voice audio (`MP3`/encoded bytes) on a dedicated `Player` mixed into `AudioOutput.mixer`.
    /// The DJ holds the music (see [`Self::play_held`]) while the voice speaks, so nothing plays under it.
    pub fn play_voice(&mut self, bytes: Vec<u8>) -> Result<(), AppError> {
        self.stop_voice();
        let source = SymphoniaSource::open(Box::new(std::io::Cursor::new(bytes)))
            .map_err(|_| AppError::AudioDecode)?;
        let generation = self.voice_gen.fetch_add(1, Ordering::AcqRel) + 1;
        self.voice_active.store(true, Ordering::Release);
        let voice = Player::connect_new(&self.mixer);
        let user_vol = f32::from_bits(self.user_volume_bits.load(Ordering::Relaxed));
        voice.set_volume(amplitude(user_vol));
        let guarded = VoiceGuard {
            inner: Resampled::new(source, self.rate),
            generation,
            active: Arc::clone(&self.voice_active),
            current_gen: Arc::clone(&self.voice_gen),
        };
        voice.append(guarded);
        self.voice_sink = Some(Arc::new(voice));
        Ok(())
    }

    /// Stops any active DJ voice playback.
    pub fn stop_voice(&mut self) {
        self.voice_gen.fetch_add(1, Ordering::AcqRel);
        self.voice_active.store(false, Ordering::Release);
        if let Some(sink) = self.voice_sink.take() {
            match Arc::try_unwrap(sink) {
                Ok(player) => player.detach(),
                Err(sink) => sink.stop(),
            }
        }
    }

    /// Returns `true` while the DJ voice `Player` still has samples to output.
    pub fn is_voice_playing(&self) -> bool {
        self.voice_active.load(Ordering::Acquire)
            && self.voice_sink.as_deref().is_some_and(|player| !player.empty())
    }

    pub fn pause(&self) {
        if let Some(fade) = &self.fade {
            fade.pause();
        }
    }

    pub fn resume(&self) {
        if let Some(fade) = &self.fade {
            fade.resume();
        }
    }

    /// The track fades out and leaves the mixer by itself, also while the next one starts.
    pub fn stop(&mut self) {
        if let Some(fade) = self.fade.take() {
            fade.stop();
        }
        if let Some(sink) = self.sink.take() {
            // A seek still running holds the player: then it stops at once.
            match Arc::try_unwrap(sink) {
                Ok(player) => player.detach(),
                Err(sink) => sink.stop(),
            }
        }
        // A seek still in progress concerns the stopped track: the position goes back to the new one's.
        self.seeking.reset();
    }

    /// Position of the track as it is heard; during a seek, the requested point.
    pub fn position(&self) -> Duration {
        if let Some(target) = self.seeking.target() {
            return target;
        }
        let read = self.fade.as_deref().map_or(Duration::ZERO, FadeControl::position);
        heard(read, self.delay.get())
    }

    /// Starts the seek and returns at once. A failure is read afterwards with [`Self::take_seek_failure`].
    pub fn seek(&self, to: Duration) {
        let Some(sink) = &self.sink else { return };
        let sink = Arc::clone(sink);
        let seeking = Arc::clone(&self.seeking);
        let generation = seeking.start(to);
        std::thread::spawn(move || {
            let ok = sink.try_seek(to).is_ok();
            seeking.finish(generation, ok);
        });
    }

    /// `true` only once after a failed seek.
    pub fn take_seek_failure(&self) -> bool {
        self.seeking.failed.swap(false, Ordering::AcqRel)
    }

    pub fn set_volume(&self, volume: f32) {
        self.user_volume_bits.store(volume.to_bits(), Ordering::Relaxed);
        let amp = amplitude(volume);
        if let Some(sink) = &self.sink {
            sink.set_volume(amp);
        }
        if let Some(voice) = &self.voice_sink {
            voice.set_volume(amp);
        }
    }

    /// The loaded track has ended.
    pub fn finished(&self) -> bool {
        self.sink.as_deref().is_some_and(Player::empty)
    }
}

/// Clears `active` when the voice source finishes or is dropped, provided `generation` is still current.
struct VoiceGuard<S> {
    inner: S,
    generation: u64,
    active: Arc<AtomicBool>,
    current_gen: Arc<AtomicU64>,
}

impl<S> VoiceGuard<S> {
    fn clear_if_current(&self) {
        if self.current_gen.load(Ordering::Acquire) == self.generation {
            self.active.store(false, Ordering::Release);
        }
    }
}

impl<S> Drop for VoiceGuard<S> {
    fn drop(&mut self) {
        self.clear_if_current();
    }
}

impl<S: Iterator<Item = f32>> Iterator for VoiceGuard<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sample = self.inner.next();
        if sample.is_none() {
            self.clear_if_current();
        }
        sample
    }
}

impl<S: Source<Item = f32>> Source for VoiceGuard<S> {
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
        self.inner.try_seek(pos)
    }
}

/// State of the most recent seek: the previous ones, still in progress, no longer change it.
#[derive(Default)]
struct Seeking {
    generation: AtomicU64,
    target: Mutex<Option<(u64, Duration)>>,
    failed: AtomicBool,
}

impl Seeking {
    fn start(&self, to: Duration) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        if let Ok(mut target) = self.target.lock() {
            *target = Some((generation, to));
        }
        generation
    }

    fn finish(&self, generation: u64, ok: bool) {
        let Ok(mut target) = self.target.lock() else { return };
        if target.is_some_and(|(current, _)| current == generation) {
            *target = None;
            if !ok {
                self.failed.store(true, Ordering::Release);
            }
        }
    }

    fn reset(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut target) = self.target.lock() {
            *target = None;
        }
        self.failed.store(false, Ordering::Release);
    }

    fn target(&self) -> Option<Duration> {
        self.target.lock().ok().and_then(|target| target.map(|(_, at)| at))
    }
}

/// A stream on `card` that plays the mixer's samples and records, at each callback, how late they are heard.
fn timed_stream<T>(
    card: &cpal::Device,
    config: cpal::StreamConfig,
    mut samples: rodio::mixer::MixerSource,
    delay: &Arc<Delay>,
) -> Option<cpal::Stream>
where
    T: SizedSample + FromSample<rodio::Sample>,
{
    let channels = usize::from(config.channels.max(1));
    let rate = config.sample_rate;
    let delay = Arc::clone(delay);
    let mut meter = super::level::Meter::new(channels, rate);
    card.build_output_stream::<T, _, _>(
        config,
        move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
            let stamp = info.timestamp();
            delay.set(heard_delay(
                stamp.playback.duration_since(stamp.callback),
                data.len() / channels,
                rate,
            ));
            for out in data.iter_mut() {
                let sample = samples.next().unwrap_or(0.0);
                meter.feed(sample);
                *out = T::from_sample(sample);
            }
            meter.publish();
        },
        |_| {},
        None,
    )
    .ok()
}

/// The power of two nearest to `n`, as rodio picks its buffer.
fn nearest_power_of_two(n: u32) -> u32 {
    if n <= 1 {
        return 1;
    }
    let next = n.next_power_of_two();
    let prev = next >> 1;
    if n - prev <= next - n { prev } else { next }
}

/// The slider goes from 0 to 1; the ear perceives the volume roughly quadratically.
fn amplitude(volume: f32) -> f32 {
    let v = volume.clamp(0.0, 1.0);
    v * v
}

#[cfg(test)]
mod tests {
    use rodio::Source;

    use super::*;

    /// Four seconds of mono FLAC at 22,050 Hz.
    const TONE_FLAC: &[u8] = include_bytes!("../../tests/fixtures/tone-4s.flac");

    /// Reads from the detached mixer the samples of `duration`, as the sound card would.
    fn pull(source: &mut MixerSource, duration: Duration) {
        let per_second = f64::from(source.sample_rate().get()) * f64::from(source.channels().get());
        let samples = (duration.as_secs_f64() * per_second) as usize;
        source.by_ref().take(samples).for_each(drop);
    }

    /// Like [`pull`], but keeps the samples.
    fn take(source: &mut MixerSource, duration: Duration) -> Vec<f32> {
        let per_second = f64::from(source.sample_rate().get()) * f64::from(source.channels().get());
        source.by_ref().take((duration.as_secs_f64() * per_second) as usize).collect()
    }

    fn near(actual: Duration, expected: Duration) -> bool {
        actual.abs_diff(expected) <= Duration::from_millis(50)
    }

    /// One second of a 15 kHz sine at 0.5, stereo 16-bit WAV at 44.1 kHz.
    fn high_tone_wav() -> Vec<u8> {
        let frames: u32 = 44_100;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + frames * 4).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        for field in
            [16u32.to_le_bytes(), [1, 0, 2, 0], 44_100u32.to_le_bytes(), (44_100u32 * 4).to_le_bytes()]
        {
            bytes.extend_from_slice(&field);
        }
        bytes.extend_from_slice(&[4, 0, 16, 0]);
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(frames * 4).to_le_bytes());
        for n in 0..frames {
            let value = (2.0 * std::f64::consts::PI * 15_000.0 * f64::from(n) / 44_100.0).sin() * 0.5;
            let sample = ((value * 32_767.0).round() as i16).to_le_bytes();
            bytes.extend_from_slice(&sample);
            bytes.extend_from_slice(&sample);
        }
        bytes
    }

    #[test]
    fn a_track_at_another_rate_reaches_the_card_without_images() {
        // 44.1 kHz on a 48 kHz card, the usual case: rodio's linear converter left the image of a
        // 15 kHz tone at 18.9 kHz only 12 dB down and lost 3 dB of the tone.
        let rate = SampleRate::new(48_000).unwrap();
        let (mut output, mut mixer) = AudioOutput::detached_at(DETACHED_CHANNELS, rate);
        output.play(&StreamBuffer::from_bytes(high_tone_wav()), 1.0).unwrap();
        let left: Vec<f32> = mixer.by_ref().take(2 * 48_000).step_by(2).collect();
        let middle = &left[4_800..43_200];
        let tone = crate::player::resample::level_db(middle, 48_000, 15_000.0);
        let image = crate::player::resample::level_db(middle, 48_000, 18_900.0);
        // A 0.5 sine (-6.02 dBFS) less the 1.5 dB of headroom of every track.
        assert!((tone + 7.52).abs() < 0.2, "15 kHz at {tone:.2} dBFS");
        assert!(image - tone < -80.0, "image at {:.1} dBc", image - tone);
    }

    #[test]
    fn a_detached_output_moves_only_while_its_samples_are_read() {
        let (mut output, mut mixer) = AudioOutput::detached();
        output.play(&StreamBuffer::from_bytes(TONE_FLAC.to_vec()), 1.0).unwrap();
        assert_eq!(output.position(), Duration::ZERO, "nessuno ha ancora letto un campione");

        pull(&mut mixer, Duration::from_secs(1));
        let heard = output.position();
        assert!(near(heard, Duration::from_secs(1)), "{heard:?}");
        assert!(!output.finished());

        output.pause();
        pull(&mut mixer, Duration::from_secs(1));
        assert!(near(output.position(), heard), "in pausa la posizione resta ferma");

        output.resume();
        pull(&mut mixer, Duration::from_secs(1));
        assert!(near(output.position(), heard + Duration::from_secs(1)));
    }

    #[test]
    fn a_detached_output_finishes_once_the_whole_track_is_read() {
        let (mut output, mut mixer) = AudioOutput::detached();
        output.play(&StreamBuffer::from_bytes(TONE_FLAC.to_vec()), 1.0).unwrap();
        pull(&mut mixer, Duration::from_millis(3_500));
        assert!(!output.finished());
        pull(&mut mixer, Duration::from_secs(1));
        assert!(output.finished(), "letti tutti i campioni, il brano è finito");
    }

    #[test]
    fn the_position_is_the_one_heard_not_the_one_read() {
        let (mut output, mut mixer) = AudioOutput::detached();
        output.play(&StreamBuffer::from_bytes(TONE_FLAC.to_vec()), 1.0).unwrap();
        // The card hears what it is handed 270 ms later, as Bluetooth headphones through PipeWire do.
        output.delay.set(Duration::from_millis(270));
        pull(&mut mixer, Duration::from_millis(200));
        assert_eq!(output.position(), Duration::ZERO, "nothing read has been heard yet");
        pull(&mut mixer, Duration::from_millis(1_070));
        assert!(near(output.position(), Duration::from_secs(1)), "{:?}", output.position());
    }

    #[test]
    fn the_delay_counts_half_the_buffer_and_ignores_absurd_values() {
        // Measured on PipeWire with AirPods: the first frame heard 271 ms after the callback, 2048 frames at 44.1 kHz.
        let delay = heard_delay(Duration::from_millis(271), 2_048, 44_100);
        assert!(delay.abs_diff(Duration::from_micros(294_220)) < Duration::from_micros(50), "{delay:?}");
        let shared = Delay::default();
        shared.set(Duration::from_secs(30));
        assert_eq!(shared.get(), Duration::ZERO);
        assert_eq!(heard(Duration::from_millis(100), Duration::from_millis(300)), Duration::ZERO);
    }

    #[test]
    fn the_buffer_is_the_one_rodio_would_pick() {
        assert_eq!(nearest_power_of_two(44_100 / 20), 2_048);
        assert_eq!(nearest_power_of_two(48_000 / 20), 2_048);
        assert_eq!(nearest_power_of_two(96_000 / 20), 4_096);
        assert_eq!(nearest_power_of_two(1), 1);
    }

    #[test]
    fn stopping_a_detached_output_resets_the_position() {
        let (mut output, mut mixer) = AudioOutput::detached();
        output.play(&StreamBuffer::from_bytes(TONE_FLAC.to_vec()), 1.0).unwrap();
        pull(&mut mixer, Duration::from_secs(1));
        output.stop();
        assert_eq!(output.position(), Duration::ZERO);
        assert!(!output.finished(), "senza brano non c'è niente di finito");
    }

    #[test]
    fn a_held_track_is_silent_and_still_until_released() {
        let (mut output, mut mixer) = AudioOutput::detached();
        output.play_held(&StreamBuffer::from_bytes(TONE_FLAC.to_vec()), 1.0).unwrap();
        let held = take(&mut mixer, Duration::from_millis(500));
        assert!(held.iter().all(|s| *s == 0.0), "not one sample of the track is heard while held");
        assert_eq!(output.position(), Duration::ZERO, "held at 0:00");
        assert!(!output.finished());

        output.resume();
        let after = take(&mut mixer, Duration::from_millis(500));
        assert!(after.iter().any(|s| s.abs() > 0.1), "the track is heard once released");
        assert!(near(output.position(), Duration::from_millis(500)), "{:?}", output.position());
    }

    #[test]
    fn the_voice_plays_alone_while_the_track_is_held_and_reports_when_it_ends() {
        let (mut output, mut mixer) = AudioOutput::detached();
        output.play_held(&StreamBuffer::from_bytes(TONE_FLAC.to_vec()), 1.0).unwrap();
        assert!(!output.is_voice_playing());

        output.play_voice(high_tone_wav()).unwrap();
        assert!(output.is_voice_playing());
        let during = take(&mut mixer, Duration::from_millis(500));
        assert!(during.iter().any(|s| s.abs() > 0.1), "the voice is heard");
        assert!(output.is_voice_playing());
        assert_eq!(output.position(), Duration::ZERO, "the music under it did not move");

        pull(&mut mixer, Duration::from_millis(1_100));
        assert!(!output.is_voice_playing());
        assert_eq!(output.position(), Duration::ZERO);
    }

    #[test]
    fn stopping_the_voice_early_ends_it() {
        let (mut output, mut mixer) = AudioOutput::detached();
        output.play_voice(high_tone_wav()).unwrap();
        pull(&mut mixer, Duration::from_millis(250));
        assert!(output.is_voice_playing());
        output.stop_voice();
        assert!(!output.is_voice_playing());
    }
}
