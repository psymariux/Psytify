//! Offline audio harness (development only, never shipped): runs a file through the player's real
//! chain (Symphonia decoder, equalizer, volume, rodio mixer and its rate conversion) into a WAV
//! instead of a sound card, so the output can be compared with ffmpeg's decode.
//!
//! ```text
//! cargo run -p psytify-core --features test-support --example audio_harness -- \
//!     render IN.flac OUT.wav [--rate 48000] [--channels 2] [--eq NAME|Automatico] [--volume 1.0] [--pause-at SECS] [--stop-at SECS]
//! cargo run -p psytify-core --features test-support --example audio_harness -- probe
//! ```
//!
//! `probe` prints the format the default output device would open at, without opening it.

use std::io::Write;
use std::time::Instant;

use psytify_core::player::AudioOutput;
use psytify_core::player::eq::{PRESETS, Settings};
use psytify_core::player::stream::StreamBuffer;
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{ChannelCount, SampleRate};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("render") => render(&args[1..]),
        Some("probe") => probe(),
        Some("stream") => stream_lock(),
        _ => Err("usage: render IN OUT [--rate N] [--channels N] [--eq NAME] [--volume V] | probe".into()),
    };
    if let Err(err) = result {
        eprintln!("{err}");
        std::process::exit(1);
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn render(args: &[String]) -> Result<(), String> {
    let [input, output, ..] = args else { return Err("render needs IN and OUT".into()) };
    let rate: u32 = flag(args, "--rate").unwrap_or("48000").parse().map_err(|_| "bad --rate")?;
    let channels: u16 = flag(args, "--channels").unwrap_or("2").parse().map_err(|_| "bad --channels")?;
    let volume: f32 = flag(args, "--volume").unwrap_or("1.0").parse().map_err(|_| "bad --volume")?;
    let pause_at: Option<f64> =
        flag(args, "--pause-at").map(str::parse).transpose().map_err(|_| "bad --pause-at")?;
    let bytes = std::fs::read(input).map_err(|e| format!("{input}: {e}"))?;

    let rate = SampleRate::new(rate).ok_or("rate 0")?;
    let channels = ChannelCount::new(channels).ok_or("channels 0")?;
    let (mut out, mut mixer) = AudioOutput::detached_at(channels, rate);
    // «Automatico» measures the track as it plays and prints the curve it chose.
    let automatic = flag(args, "--eq") == Some("Automatico");
    if automatic {
        out.set_equalizer(Settings { enabled: true, auto_eq: true, gains: [0.0; 10] });
    } else if let Some(name) = flag(args, "--eq") {
        let (_, gains) = PRESETS.iter().find(|(n, _)| *n == name).ok_or("unknown preset")?;
        out.set_equalizer(Settings { enabled: true, auto_eq: false, gains: *gains });
    }
    // `--chunked N`: the file arrives in blocks of N bytes from another thread, as from the network.
    let chunk: Option<usize> =
        flag(args, "--chunked").map(str::parse).transpose().map_err(|_| "bad --chunked")?;
    let buffer = match chunk {
        Some(size) => {
            let buffer = StreamBuffer::new();
            buffer.set_total(bytes.len(), true);
            buffer.write_at(0, &bytes[..size.min(bytes.len())]);
            let writer = buffer.clone();
            std::thread::spawn(move || {
                for at in (size..bytes.len()).step_by(size.max(1)) {
                    std::thread::sleep(std::time::Duration::from_micros(200));
                    writer.write_at(at, &bytes[at..(at + size).min(bytes.len())]);
                }
            });
            buffer
        }
        None => StreamBuffer::from_bytes(bytes),
    };
    out.play_track(uuid::Uuid::new_v4(), &buffer, volume, false, None).map_err(|e| format!("play: {e:?}"))?;

    let per_frame = usize::from(channels.get());
    let mut samples = Vec::new();
    let started = Instant::now();
    let stop_at: Option<f64> =
        flag(args, "--stop-at").map(str::parse).transpose().map_err(|_| "bad --stop-at")?;
    let stop_sample = stop_at.map(|s| (s * f64::from(rate.get())) as usize * per_frame);
    let pause_sample = pause_at.map(|s| (s * f64::from(rate.get())) as usize * per_frame);
    // The mixer never ends: stop once the track is over and a short tail has been read.
    loop {
        let block: Vec<f32> = mixer.by_ref().take(4096 * per_frame).collect();
        samples.extend_from_slice(&block);
        if stop_sample.is_some_and(|at| samples.len() >= at) {
            out.stop();
            samples.extend(mixer.by_ref().take(4096 * per_frame));
            break;
        }
        if pause_sample.is_some_and(|at| samples.len() >= at) {
            out.pause();
            samples.extend(mixer.by_ref().take(4096 * per_frame));
            break;
        }
        if out.finished() {
            samples.extend(mixer.by_ref().take(4096 * per_frame));
            break;
        }
    }
    let spent = started.elapsed();
    if automatic {
        match out.take_measured_auto_eq() {
            Some((_, gains)) => println!("Automatico: {gains:?}"),
            None => println!("Automatico: no curve (too little audio)"),
        }
    }
    let peak = samples.iter().fold(0.0f32, |p, s| p.max(s.abs()));
    let over = samples.iter().filter(|s| s.abs() > 1.0).count();
    let seconds = samples.len() as f64 / per_frame as f64 / f64::from(rate.get());
    println!(
        "rendered {seconds:.2}s at {} Hz x{} in {:.1} ms ({:.2}% of real time); peak {peak:.4} ({:+.2} dBFS), {over} samples over 1.0",
        rate.get(),
        channels.get(),
        spent.as_secs_f64() * 1000.0,
        spent.as_secs_f64() / seconds * 100.0,
        20.0 * f64::from(peak).log10(),
    );
    write_wav(output, &samples, channels.get(), rate.get()).map_err(|e| format!("{output}: {e}"))
}

/// A 32-bit float WAV.
fn write_wav(path: &str, samples: &[f32], channels: u16, rate: u32) -> std::io::Result<()> {
    let data_len = u32::try_from(samples.len() * 4).unwrap_or(u32::MAX);
    let mut w = std::io::BufWriter::new(std::fs::File::create(path)?);
    w.write_all(b"RIFF")?;
    w.write_all(&(36 + data_len).to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&3u16.to_le_bytes())?;
    w.write_all(&channels.to_le_bytes())?;
    w.write_all(&rate.to_le_bytes())?;
    w.write_all(&(rate * u32::from(channels) * 4).to_le_bytes())?;
    w.write_all(&(channels * 4).to_le_bytes())?;
    w.write_all(&32u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data_len.to_le_bytes())?;
    for s in samples {
        w.write_all(&s.to_le_bytes())?;
    }
    w.flush()
}

fn probe() -> Result<(), String> {
    let host = rodio::cpal::default_host();
    println!("host: {:?}", host.id());
    let device = host.default_output_device().ok_or("no output device")?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    println!(
        "default output config: {} Hz, {} ch, {:?}, buffer {:?}",
        config.sample_rate(),
        config.channels(),
        config.sample_format(),
        config.buffer_size()
    );
    if let Ok(configs) = device.supported_output_configs() {
        for c in configs {
            println!(
                "  supported: {}-{} Hz, {} ch, {:?}",
                c.min_sample_rate(),
                c.max_sample_rate(),
                c.channels(),
                c.sample_format()
            );
        }
    }
    Ok(())
}

/// How long the download's writes hold the buffer's lock, which the decoder (on the audio thread)
/// also takes: a 40 MB track written in 16 KB blocks, as reqwest hands them over.
fn stream_lock() -> Result<(), String> {
    const CHUNK: usize = 16 * 1024;
    const TOTAL: usize = 40 * 1024 * 1024;
    let buffer = StreamBuffer::new();
    buffer.set_total(TOTAL, true);
    let block = vec![7u8; CHUNK];
    let mut worst = std::time::Duration::ZERO;
    let mut slow = 0;
    let mut sum = std::time::Duration::ZERO;
    for at in (0..TOTAL).step_by(CHUNK) {
        let start = Instant::now();
        buffer.write_at(at, &block);
        let spent = start.elapsed();
        sum += spent;
        worst = worst.max(spent);
        if spent.as_micros() > 1000 {
            slow += 1;
        }
    }
    println!(
        "{} writes of {CHUNK} B: worst {:.2} ms, mean {:.1} us, {slow} over 1 ms",
        TOTAL / CHUNK,
        worst.as_secs_f64() * 1000.0,
        sum.as_secs_f64() * 1e6 / (TOTAL / CHUNK) as f64
    );
    Ok(())
}
