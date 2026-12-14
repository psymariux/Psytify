//! The video's Media Foundation player (Windows): part of the system, so the exe needs no extra runtime.
//!
//! One thread per player (`video-reader`) owns every COM object: it opens an `IMFSourceReader` on the
//! address, video stream only, with the source reader's video processor
//! (`MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING`) decoding in software and converting to RGB32
//! (BGRA in memory) at the size of the box. It paces the samples on its own clock (`reader`): a picture
//! waits for its time, a late one is dropped without being copied, at most 30 a second, and while paused
//! the thread sleeps on a condition variable until a command arrives. The UI talks to it only through
//! `Link` (pause, seek, size, stop); seek is `SetCurrentPosition`. Software decoding is enough at 720p
//! and keeps the dedicated card asleep on a hybrid laptop (as the NVIDIA decoders at rank zero do on
//! Linux).

#![allow(unsafe_code)]

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use psytify_core::player::Clock;
use psytify_core::video::Measure;
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer2, IMFMediaBuffer, IMFMediaType, IMFSample, IMFSourceReader, MF_MT_DEFAULT_STRIDE,
    MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_PIXEL_ASPECT_RATIO,
    MF_MT_SUBTYPE, MF_PD_DURATION, MF_SOURCE_READER_ALL_STREAMS,
    MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
    MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_SOURCE_READER_MEDIASOURCE,
    MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR,
    MF_VERSION, MF2DBuffer_LockFlags_Read, MFCreateAttributes, MFCreateMediaType,
    MFCreateSourceReaderFromURL, MFMediaType_Video, MFSTARTUP_FULL, MFStartup, MFVideoArea,
    MFVideoFormat_RGB32,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0, PropVariantClear,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Variant::{VT_I8, VT_UI8};
use windows::core::{GUID, HSTRING, Interface};

use super::super::plan::Controls;
use super::super::size::{self, Size};
use super::reader::{self, Area, Moment, STARVING, Step, VideoClock};
use super::{Copier, Shared, copy_rows};

/// How long it waits for the address to open (remote clips are fully buffered to a local temp `.mp4` first,
/// so this bounds the whole download; the reader thread runs on its own, never on the UI thread).
const OPEN_TIMEOUT: Duration = Duration::from_secs(45);
const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// Logs a Media Foundation HRESULT failure without ever printing a signed URL or token.
fn warn_mf(step: &str, err: &windows::core::Error) {
    eprintln!("psytify: video mf: {step} failed (HRESULT 0x{:08x})", err.code().0 as u32);
}

/// What the UI asks of the reader thread.
struct Control {
    clock: VideoClock,
    seek: Option<Duration>,
    target: Size,
    stop: bool,
    /// Grows with every command: a waiting reader wakes when it changes.
    version: u64,
}

struct Link {
    control: Mutex<Control>,
    signal: Condvar,
    /// Lock-free cancellation flag checked every ~64 KB during temp clip download.
    stop_flag: AtomicBool,
}

impl Link {
    fn lock(&self) -> MutexGuard<'_, Control> {
        self.control.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn command(&self, change: impl FnOnce(&mut Control)) {
        let mut control = self.lock();
        change(&mut control);
        control.version = control.version.wrapping_add(1);
        drop(control);
        self.signal.notify_all();
    }

    fn stop(&self) {
        self.stop_flag.store(true, Ordering::Release);
        self.command(|control| control.stop = true);
    }

    /// Sleeps until a command newer than `version`, or `timeout`.
    fn wait(&self, version: u64, timeout: Option<Duration>) {
        let control = self.lock();
        let unchanged = |control: &mut Control| control.version == version;
        match timeout {
            Some(timeout) => drop(self.signal.wait_timeout_while(control, timeout, unchanged)),
            None => drop(self.signal.wait_while(control, unchanged)),
        }
    }
}

/// What the reader thread knows once the address has opened.
struct Opened {
    native: Size,
    target: Size,
    duration: Duration,
}

/// An open player.
pub struct Pipeline {
    link: Arc<Link>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    /// The video's size and the one asked of the video processor.
    native: Size,
    target: Size,
    duration: Duration,
    paused: bool,
    opened_at: Instant,
}

impl std::fmt::Debug for Pipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The (signed) address is never printed: the reader thread alone has it.
        f.debug_struct("Pipeline")
            .field("native", &self.native)
            .field("target", &self.target)
            .field("paused", &self.paused)
            .finish_non_exhaustive()
    }
}

impl Pipeline {
    /// Opens `url` already at the audio's position (`clock`), at the size that `surface` asks for.
    /// Blocking: it must be called from a thread of its own. Every error is only "did not open".
    pub fn open(url: &str, clock: Clock, surface: Option<Size>, shared: Arc<Shared>) -> Result<Self, ()> {
        let link = Arc::new(Link {
            control: Mutex::new(Control {
                clock: VideoClock::new(Duration::ZERO, true, Instant::now()),
                seek: None,
                target: Size::new(0, 0),
                stop: false,
                version: 0,
            }),
            signal: Condvar::new(),
            stop_flag: AtomicBool::new(false),
        });
        let (ready, opened) = mpsc::sync_channel(1);
        let (url, for_thread, frames) = (url.to_owned(), Arc::clone(&link), Arc::clone(&shared));
        let thread = std::thread::Builder::new()
            .name("video-reader".into())
            .spawn(move || run(url, clock, surface, &for_thread, frames, &ready))
            .map_err(|_| ())?;
        match opened.recv_timeout(OPEN_TIMEOUT) {
            Ok(Ok(opened)) => Ok(Self {
                link,
                shared,
                thread: Some(thread),
                native: opened.native,
                target: opened.target,
                duration: opened.duration,
                paused: !clock.playing,
                opened_at: Instant::now(),
            }),
            Ok(Err(())) => {
                let _ = thread.join();
                Err(())
            }
            Err(_) => {
                // Still on the network: abort download / reading; the thread cleans up its temp file.
                link.stop();
                Err(())
            }
        }
    }

    /// Asks for the size for a box of `surface` physical pixels, if it changes enough
    /// (`size::worth_switching`): the reader switches the processor's output between two samples.
    pub fn fit_to(&mut self, surface: Size) {
        let Some(wanted) = size::fit(self.native, surface) else { return };
        if !size::worth_switching(self.target, wanted) {
            return;
        }
        self.target = wanted;
        self.link.command(|control| control.target = wanted);
    }

    /// Where the video is: its clock.
    pub fn position(&self) -> Duration {
        self.link.lock().clock.position(Instant::now())
    }

    /// What the player measures of itself, for the core's alignment rules.
    pub fn measure(&self) -> Measure {
        Measure {
            position: self.position(),
            duration: self.duration,
            paused: self.paused,
            ended: self.shared.ended(),
        }
    }

    /// The signals shared with the reader thread.
    pub fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    /// Closes the player on a thread of its own: a read can be waiting for the network. Without a
    /// thread (resources exhausted) the closing happens here.
    pub fn discard(self) {
        let _ = std::thread::Builder::new().name("video-close".into()).spawn(move || drop(self));
    }
}

impl Controls for Pipeline {
    fn set_paused(&mut self, paused: bool) {
        self.link.command(|control| control.clock.set_paused(paused, Instant::now()));
        self.paused = paused;
    }

    fn seek(&mut self, position: Duration) {
        self.link.command(|control| {
            control.clock.seek(position, Instant::now());
            control.seek = Some(position);
        });
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.link.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.shared.report(self.opened_at, self.native, self.target);
    }
}

/// COM on this thread, multithreaded, undone when dropped (after every COM object of the thread).
struct Com;

impl Com {
    fn init() -> Option<Self> {
        // SAFETY: called once on a thread this module owns; balanced by `Drop`.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok().then_some(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: pairs the successful `CoInitializeEx` of `init` on the same thread.
        unsafe { CoUninitialize() }
    }
}

/// Media Foundation, once per process (never shut down: the process exit releases it).
fn started() -> bool {
    static STARTED: OnceLock<bool> = OnceLock::new();
    // SAFETY: a plain call with the SDK's version; it is reference-counted by the system.
    *STARTED.get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }.is_ok())
}

/// Where the pictures are in the processor's output buffers.
#[derive(Clone, Copy, Debug)]
struct Picture {
    frame: Size,
    area: Area,
    /// The default stride of the type, for buffers without 2D locking.
    stride: isize,
}

/// What a read gave.
enum Read {
    Picture(IMFSample, Duration),
    Nothing,
    End,
    Failed,
}

/// The source reader and the geometry of its output, on the reader thread only.
/// Field order matters: `reader` drops BEFORE `_temp`, closing Media Foundation's file handle
/// before `TempFile::drop` deletes the temporary `.mp4` on Windows.
struct Reader {
    reader: IMFSourceReader,
    native: Size,
    target: Size,
    resized: bool,
    picture: Picture,
    _temp: Option<reader::TempFile>,
}

impl Reader {
    fn open(url: &str, surface: Option<Size>, link: &Link) -> Result<(Self, Opened), ()> {
        if !started() {
            return Err(());
        }
        reader::sweep_stale_clips_once();
        let temp = if reader::is_remote_url(url) {
            let (temp, file) = reader::TempFile::create().map_err(|err| {
                eprintln!("psytify: video mf: temp file create failed: {}", err.kind());
            })?;
            if let Err(err) =
                psytify_core::api::download_video_to_file(url, file, &link.stop_flag, OPEN_TIMEOUT)
            {
                eprintln!("psytify: video mf: clip download failed: {err}");
                return Err(());
            }
            Some(temp)
        } else {
            None
        };
        let source = match &temp {
            Some(file) => HSTRING::from(file.path().as_os_str()),
            None => HSTRING::from(url),
        };
        // SAFETY: Media Foundation calls with valid arguments on a COM-initialised thread; every
        // object is released by its `Drop` on this same thread.
        unsafe {
            let reader = create_source_reader(&source)?;
            reader
                .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
                .map_err(|e| warn_mf("SetStreamSelection(all off)", &e))?;
            reader
                .SetStreamSelection(VIDEO, true)
                .map_err(|e| warn_mf("SetStreamSelection(video on)", &e))?;
            let native_type =
                reader.GetNativeMediaType(VIDEO, 0).map_err(|e| warn_mf("GetNativeMediaType", &e))?;
            let frame = reader::unpack(
                native_type.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| warn_mf("GetUINT64(frame size)", &e))?,
            );
            let area = reader::visible(frame, aperture(&native_type), frame);
            let native = Size::new(area.width, area.height);
            if native.width == 0 || native.height == 0 {
                return Err(());
            }
            let target = surface.and_then(|surface| size::fit(native, surface)).unwrap_or(native);
            let (picture, resized) = set_output(&reader, native, target)?;
            let duration = duration(&reader);
            Ok((
                Self { reader, native, target, resized, picture, _temp: temp },
                Opened { native, target, duration },
            ))
        }
    }

    /// A new output size; if the processor refuses it, the previous one stays.
    fn resize(&mut self, target: Size) {
        if let Ok((picture, resized)) = set_output(&self.reader, self.native, target) {
            self.picture = picture;
            self.resized = resized;
        }
        self.target = target;
    }

    fn seek(&self, at: Duration) -> Result<(), ()> {
        let position = PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_I8,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 { hVal: reader::to_hns(at) },
                }),
            },
        };
        // SAFETY: a VT_I8 variant owns nothing; GUID_NULL means 100-nanosecond units.
        unsafe { self.reader.SetCurrentPosition(&GUID::zeroed(), &position) }
            .map_err(|e| warn_mf("SetCurrentPosition", &e))
    }

    /// The next sample, blocking (network, decoding).
    fn read(&mut self) -> Read {
        let (mut flags, mut time, mut sample) = (0u32, 0i64, None);
        // SAFETY: synchronous read into locals that outlive the call.
        let read = unsafe {
            self.reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut time), Some(&mut sample))
        };
        let flags = flags as i32;
        if let Err(err) = read {
            warn_mf("ReadSample", &err);
            return Read::Failed;
        }
        if flags & MF_SOURCE_READERF_ERROR.0 != 0 {
            return Read::Failed;
        }
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 != 0 {
            let expected = if self.resized { self.target } else { self.native };
            match current_picture(&self.reader, expected) {
                Ok(picture) => self.picture = picture,
                Err(()) => return Read::Failed,
            }
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 != 0 {
            return Read::End;
        }
        match sample {
            Some(sample) => Read::Picture(sample, reader::from_hns(time)),
            None => Read::Nothing,
        }
    }

    fn deliver(&self, sample: &IMFSample, copier: &Copier) {
        let picture = self.picture;
        // SAFETY: a sample of one buffer (the processor's) comes back as that same buffer, no copy.
        let Ok(buffer) = (unsafe { sample.ConvertToContiguousBuffer() }) else { return };
        copier.deliver(picture.area.width, picture.area.height, |out| copy_picture(&buffer, picture, out));
    }
}

/// Opens `IMFSourceReader` with advanced video processing first, falling back to standard video
/// processing if the driver or format rejects the advanced processor.
unsafe fn create_source_reader(source: &HSTRING) -> Result<IMFSourceReader, ()> {
    if let Ok(reader) =
        unsafe { create_reader_with(source, &MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING) }
    {
        return Ok(reader);
    }
    unsafe { create_reader_with(source, &MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING) }
}

unsafe fn create_reader_with(source: &HSTRING, attr: &GUID) -> Result<IMFSourceReader, ()> {
    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, 1) }.map_err(|e| warn_mf("MFCreateAttributes", &e))?;
    let attributes = attributes.ok_or(())?;
    unsafe { attributes.SetUINT32(attr, 1) }.map_err(|e| warn_mf("SetUINT32(video processing)", &e))?;
    unsafe { MFCreateSourceReaderFromURL(source, &attributes) }
        .map_err(|e| warn_mf("MFCreateSourceReaderFromURL", &e))
}

/// Asks the processor for RGB32 at `target`, square pixels, falling back to native-resolution RGB32
/// if `SetCurrentMediaType` refuses the resized type. Returns `(picture, resized)`.
fn set_output(reader: &IMFSourceReader, native: Size, target: Size) -> Result<(Picture, bool), ()> {
    // SAFETY: Media Foundation calls with valid arguments on the reader thread.
    let resized = unsafe {
        let output = MFCreateMediaType().map_err(|e| warn_mf("MFCreateMediaType", &e))?;
        output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| warn_mf("SetGUID(major)", &e))?;
        output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).map_err(|e| warn_mf("SetGUID(RGB32)", &e))?;
        output
            .SetUINT64(&MF_MT_FRAME_SIZE, reader::pack(target))
            .map_err(|e| warn_mf("SetUINT64(frame size)", &e))?;
        output
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, reader::pack(Size::new(1, 1)))
            .map_err(|e| warn_mf("SetUINT64(PAR)", &e))?;
        match reader.SetCurrentMediaType(VIDEO, None, &output) {
            Ok(()) => true,
            Err(err) => {
                warn_mf("SetCurrentMediaType(RGB32 resized)", &err);
                let fallback = MFCreateMediaType().map_err(|e| warn_mf("MFCreateMediaType(fallback)", &e))?;
                fallback
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .map_err(|e| warn_mf("SetGUID(fallback major)", &e))?;
                fallback
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                    .map_err(|e| warn_mf("SetGUID(fallback RGB32)", &e))?;
                reader
                    .SetCurrentMediaType(VIDEO, None, &fallback)
                    .map_err(|e| warn_mf("SetCurrentMediaType(RGB32 native)", &e))?;
                false
            }
        }
    };
    let expected = if resized { target } else { native };
    Ok((current_picture(reader, expected)?, resized))
}

fn current_picture(reader: &IMFSourceReader, target: Size) -> Result<Picture, ()> {
    // SAFETY: Media Foundation calls with valid arguments on the reader thread.
    unsafe {
        let current = reader.GetCurrentMediaType(VIDEO).map_err(|e| warn_mf("GetCurrentMediaType", &e))?;
        let frame = reader::unpack(
            current.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| warn_mf("GetUINT64(current size)", &e))?,
        );
        let area = reader::visible(frame, aperture(&current), target);
        let tight = isize::try_from(frame.width).map_err(|_| ())?.saturating_mul(4);
        // The attribute is a UINT32 holding a signed stride.
        let stride = current.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(tight, |stride| stride as i32 as isize);
        if area.width == 0 || area.height == 0 {
            return Err(());
        }
        Ok(Picture { frame, area, stride })
    }
}

/// The type's minimum display aperture: the picture inside a padded decoded buffer.
fn aperture(media: &IMFMediaType) -> Option<Area> {
    let mut area = MFVideoArea::default();
    // SAFETY: `MFVideoArea` is plain `repr(C)` data; the blob is written only if its size matches.
    let bytes = unsafe {
        std::slice::from_raw_parts_mut((&raw mut area).cast::<u8>(), std::mem::size_of::<MFVideoArea>())
    };
    // SAFETY: a read of an attribute into a buffer of the right size.
    unsafe { media.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None) }.ok()?;
    Some(Area {
        x: u32::try_from(area.OffsetX.value).ok()?,
        y: u32::try_from(area.OffsetY.value).ok()?,
        width: u32::try_from(area.Area.cx).ok()?,
        height: u32::try_from(area.Area.cy).ok()?,
    })
}

/// The media source's duration, or zero if it does not say.
fn duration(reader: &IMFSourceReader) -> Duration {
    // SAFETY: the variant is read by its tag and cleared after.
    unsafe {
        let Ok(mut value) =
            reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
        else {
            return Duration::ZERO;
        };
        let inner = &value.Anonymous.Anonymous;
        let hns = if inner.vt == VT_UI8 { inner.Anonymous.uhVal } else { 0 };
        let _ = PropVariantClear(&mut value);
        reader::from_hns(i64::try_from(hns).unwrap_or(i64::MAX))
    }
}

/// Copies the visible area of `buffer` top to bottom into `out`; RGB32's fourth byte is padding, so it
/// is made opaque for GPUI's atlas.
fn copy_picture(buffer: &IMFMediaBuffer, picture: Picture, out: &mut Vec<u8>) -> bool {
    let (row, rows) = (picture.area.width as usize * 4, picture.area.height as usize);
    let copied = if let Ok(planar) = buffer.cast::<IMF2DBuffer2>() {
        let (mut scan0, mut pitch, mut start, mut length) =
            (std::ptr::null_mut(), 0i32, std::ptr::null_mut(), 0u32);
        // SAFETY: a read lock; the pointers are valid until `Unlock2D` below.
        if unsafe {
            planar.Lock2DSize(MF2DBuffer_LockFlags_Read, &mut scan0, &mut pitch, &mut start, &mut length)
        }
        .is_err()
        {
            return false;
        }
        let copied = !start.is_null()
            && (scan0 as usize).checked_sub(start as usize).is_some_and(|scan0| {
                // SAFETY: `start..start + length` is the locked buffer, as Media Foundation reports it.
                let bytes = unsafe { std::slice::from_raw_parts(start.cast_const(), length as usize) };
                let stride = pitch as isize;
                reader::first_row(scan0, stride, picture.area)
                    .is_some_and(|first| copy_rows(bytes, first, stride, row, rows, out))
            });
        // SAFETY: pairs the successful lock above.
        let _ = unsafe { planar.Unlock2D() };
        copied
    } else {
        let (mut data, mut length) = (std::ptr::null_mut(), 0u32);
        // SAFETY: a lock; the pointer is valid until `Unlock` below.
        if unsafe { buffer.Lock(&mut data, None, Some(&mut length)) }.is_err() {
            return false;
        }
        let copied = !data.is_null() && {
            // SAFETY: `data..data + length` is the buffer's valid content.
            let bytes = unsafe { std::slice::from_raw_parts(data.cast_const(), length as usize) };
            let scan0 = reader::contiguous_scan0(picture.stride, picture.frame.height);
            reader::first_row(scan0, picture.stride, picture.area)
                .is_some_and(|first| copy_rows(bytes, first, picture.stride, row, rows, out))
        };
        // SAFETY: pairs the successful lock above.
        let _ = unsafe { buffer.Unlock() };
        copied
    };
    if copied {
        for pixel in out.as_chunks_mut::<4>().0 {
            pixel[3] = 0xFF;
        }
    }
    copied
}

/// The reader thread: opens, says so, then plays until `stop`. Every COM object lives and dies here.
fn run(
    url: String,
    clock: Clock,
    surface: Option<Size>,
    link: &Link,
    shared: Arc<Shared>,
    ready: &SyncSender<Result<Opened, ()>>,
) {
    let Some(_com) = Com::init() else {
        let _ = ready.send(Err(()));
        return;
    };
    let opened = Reader::open(&url, surface, link);
    drop(url);
    let Ok((mut reader, opened)) = opened else {
        let _ = ready.send(Err(()));
        return;
    };
    // Already at the audio's position, measured now that the address has opened.
    let now = Instant::now();
    let start = clock.at(now);
    // A failed seek leaves the video at the start: the first drift check tries again.
    let _ = reader.seek(start);
    {
        let mut control = link.lock();
        control.clock = VideoClock::new(start, !clock.playing, now);
        control.target = opened.target;
    }
    // Nobody waits any more (it took too long): close.
    if ready.send(Ok(opened)).is_err() {
        return;
    }
    play(&mut reader, link, &Copier::new(shared));
}

/// Reads, paces and copies the samples until `stop` or a stream error.
fn play(reader: &mut Reader, link: &Link, copier: &Copier) {
    let mut held: Option<(IMFSample, Duration)> = None;
    let mut last_shown: Option<Duration> = None;
    let mut shown_at = Instant::now();
    let mut preroll = true;
    let mut ended = false;
    loop {
        let (seek, target) = {
            let mut control = link.lock();
            if control.stop {
                return;
            }
            (control.seek.take(), control.target)
        };
        if let Some(at) = seek {
            // A failed seek leaves the video where it is: the next drift check tries again.
            let _ = reader.seek(at);
            held = None;
            last_shown = None;
            preroll = true;
            if ended {
                ended = false;
                copier.shared.set_ended(false);
            }
        }
        if target != reader.target {
            // A sample decoded at the old size does not match the new geometry.
            held = None;
            reader.resize(target);
        }
        if held.is_none() && !ended {
            match reader.read() {
                Read::Picture(sample, pts) => held = Some((sample, pts)),
                Read::Nothing => {}
                Read::End => {
                    ended = true;
                    copier.shared.set_ended(true);
                }
                Read::Failed => {
                    copier.shared.fail();
                    return;
                }
            }
        }
        let (clock, version) = {
            let control = link.lock();
            if control.stop || control.seek.is_some() {
                continue;
            }
            (control.clock, control.version)
        };
        let now = Instant::now();
        let step = match &held {
            Some((_, pts)) => reader::pace(
                *pts,
                Moment {
                    clock: clock.position(now),
                    paused: clock.paused(),
                    last_shown,
                    preroll,
                    starving: !clock.paused() && now.saturating_duration_since(shown_at) >= STARVING,
                },
            ),
            // At the end, it sleeps until a seek or the close.
            None if ended => Step::Wait(None),
            None => continue,
        };
        match step {
            Step::Show => {
                if let Some((sample, pts)) = held.take() {
                    reader.deliver(&sample, copier);
                    last_shown = Some(pts);
                    shown_at = now;
                    preroll = false;
                }
            }
            Step::Drop => held = None,
            Step::Wait(timeout) => link.wait(version, timeout),
        }
    }
}
