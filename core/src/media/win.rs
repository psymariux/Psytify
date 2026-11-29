//! Windows system media controls: a `MediaPlayer` with its command manager off gives a
//! `SystemMediaTransportControls` without the app's window. A thread starts WinRT, builds it, listens to
//! the buttons and then just waits to be told to stop: no timer, the system calls the handlers. What the
//! system shows is written from the caller's thread (the objects are agile).
#![allow(unsafe_code)]

use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use futures_util::Stream;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::Playback::MediaPlayer;
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
    SystemMediaTransportControls, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::HSTRING;

use super::{Event, NowPlaying, button_event};

struct Inner {
    player: MediaPlayer,
    controls: SystemMediaTransportControls,
    pressed: i64,
    seeked: i64,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let _ = self.controls.RemoveButtonPressed(self.pressed);
        let _ = self.controls.RemovePlaybackPositionChangeRequested(self.seeked);
        let _ = self.player.Close();
    }
}

/// The link with the system; cloned to travel in messages.
#[derive(Clone)]
pub struct Handle(Arc<Inner>);

impl std::fmt::Debug for Handle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Handle(windows)")
    }
}

/// 100 ns ticks, as `TimeSpan` wants.
fn span(time: Duration) -> TimeSpan {
    TimeSpan { Duration: i64::try_from(time.as_nanos() / 100).unwrap_or(i64::MAX) }
}

impl Handle {
    /// Shows the track (`None`: nothing is playing). The system does not need the volume.
    pub fn show(&self, now: Option<&NowPlaying<'_>>) {
        let _ = self.try_show(now);
    }

    pub fn set_volume(&self, _volume: f32) {}

    fn try_show(&self, now: Option<&NowPlaying<'_>>) -> windows::core::Result<()> {
        let controls = &self.0.controls;
        let updater = controls.DisplayUpdater()?;
        let Some(now) = now else {
            controls.SetPlaybackStatus(MediaPlaybackStatus::Stopped)?;
            updater.ClearAll()?;
            return updater.Update();
        };
        updater.SetType(MediaPlaybackType::Music)?;
        let music = updater.MusicProperties()?;
        music.SetTitle(&HSTRING::from(now.title))?;
        music.SetArtist(&HSTRING::from(now.artist))?;
        music.SetAlbumTitle(&HSTRING::from(now.album.unwrap_or_default()))?;
        // The cover by address; a bad one just leaves the system without a thumbnail.
        let thumbnail = now
            .cover_url
            .filter(|url| url.starts_with("http"))
            .and_then(|url| Uri::CreateUri(&HSTRING::from(url)).ok())
            .and_then(|uri| RandomAccessStreamReference::CreateFromUri(&uri).ok());
        updater.SetThumbnail(thumbnail.as_ref())?;
        updater.Update()?;
        controls.SetPlaybackStatus(if now.playing {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        })?;
        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        timeline.SetStartTime(span(Duration::ZERO))?;
        timeline.SetMinSeekTime(span(Duration::ZERO))?;
        timeline.SetEndTime(span(now.duration))?;
        timeline.SetMaxSeekTime(span(now.duration))?;
        timeline.SetPosition(span(now.position.min(now.duration)))?;
        controls.UpdateTimelineProperties(&timeline)
    }
}

/// Builds the player and its controls on this (WinRT-initialised) thread.
fn build(output: UnboundedSender<Event>) -> windows::core::Result<Handle> {
    let player = MediaPlayer::new()?;
    // Without this the player would answer the buttons itself.
    player.CommandManager()?.SetIsEnabled(false)?;
    let controls = player.SystemMediaTransportControls()?;
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(true)?;
    controls.SetIsPreviousEnabled(true)?;
    let buttons = output.clone();
    let pressed = controls.ButtonPressed(&TypedEventHandler::<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_, args| {
        if let Some(args) = args.as_ref()
            && let Some(event) = button_event(args.Button()?.0)
        {
            let _ = buttons.send(event);
        }
        Ok(())
    }))?;
    let seeked = controls.PlaybackPositionChangeRequested(&TypedEventHandler::<
        SystemMediaTransportControls,
        PlaybackPositionChangeRequestedEventArgs,
    >::new(move |_, args| {
        if let Some(args) = args.as_ref() {
            let ticks = u64::try_from(args.RequestedPlaybackPosition()?.Duration).unwrap_or(0);
            let _ = output.send(Event::SetPosition(Duration::from_nanos(ticks.saturating_mul(100))));
        }
        Ok(())
    }))?;
    Ok(Handle(Arc::new(Inner { player, controls, pressed, seeked })))
}

fn run(output: UnboundedSender<Event>, ready: Sender<Option<Handle>>, stop: mpsc::Receiver<()>) {
    // SAFETY: first WinRT call of this thread; it lives until the stop message.
    let started = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
    let handle = if started { build(output).ok() } else { None };
    let built = handle.is_some();
    let _ = ready.send(handle.clone());
    drop(handle);
    if built {
        // Blocks without waking: the handlers run on the system's threads.
        let _ = stop.recv();
    }
}

/// Stops the thread when the stream is dropped.
struct Guard {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The system's commands; the first event is `Ready`. Without the controls the stream ends at once.
pub fn events() -> impl Stream<Item = Event> + Send + 'static {
    super::channel(32, |output| async move {
        let (commands, mut called) = unbounded_channel();
        let (ready, started) = mpsc::channel();
        let (stop, stopped) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("psytify-smtc".into())
            .spawn(move || run(commands, ready, stopped))
            .ok();
        let handle = tokio::task::spawn_blocking(move || started.recv().ok().flatten()).await.ok().flatten();
        let _guard = Guard { stop: Some(stop), thread };
        let Some(handle) = handle else { return };
        if output.send(Event::Ready(handle)).await.is_err() {
            return;
        }
        while let Some(event) = called.recv().await {
            if output.send(event).await.is_err() {
                return;
            }
        }
    })
}
