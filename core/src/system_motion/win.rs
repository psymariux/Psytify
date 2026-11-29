//! Windows source of the reduced motion: one thread with a hidden window, no timer. See the module docs
//! of `system_motion`. This file and `media/win.rs` are the only ones of the core that allow `unsafe`.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use futures_util::Stream;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    GetSystemPowerStatus, RegisterPowerSettingNotification, SYSTEM_POWER_STATUS,
    UnregisterPowerSettingNotification,
};
use windows::Win32::System::SystemServices::GUID_POWER_SAVING_STATUS;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetMessageW, MSG, PBT_POWERSETTINGCHANGE, PostMessageW, PostQuitMessage, RegisterClassW,
    SPI_GETCLIENTAREAANIMATION, SPI_SETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_DESTROY,
    WM_POWERBROADCAST, WM_SETTINGCHANGE, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use super::{SystemMotion, from_windows};

thread_local! {
    /// Where the window procedure of this thread sends a new reading.
    static SINK: RefCell<Option<UnboundedSender<SystemMotion>>> = const { RefCell::new(None) };
}

/// Client-area animations: `Some(true)` when they are on.
fn animations() -> Option<bool> {
    let mut on: i32 = 1;
    // SAFETY: `on` outlives the call and is the 4 bytes (a BOOL) the action writes.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .ok()
    .map(|()| on != 0)
}

/// Battery saver: `SystemStatusFlag` is 1 when it is on.
fn battery_saver() -> Option<bool> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: `status` is a valid out structure for the call.
    unsafe { GetSystemPowerStatus(&mut status) }.ok().map(|()| status.SystemStatusFlag == 1)
}

fn read() -> SystemMotion {
    from_windows(animations(), battery_saver())
}

fn notify() {
    SINK.with(|sink| {
        if let Some(sink) = sink.borrow().as_ref() {
            let _ = sink.send(read());
        }
    });
}

unsafe extern "system" fn proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_SETTINGCHANGE if wparam.0 == SPI_SETCLIENTAREAANIMATION.0 as usize => notify(),
        WM_POWERBROADCAST if wparam.0 == PBT_POWERSETTINGCHANGE as usize => notify(),
        WM_CLOSE => {
            // SAFETY: closing the window this procedure belongs to, on its own thread.
            let _ = unsafe { DestroyWindow(hwnd) };
            return LRESULT(0);
        }
        WM_DESTROY => {
            // SAFETY: ends the loop of the thread that owns the window.
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: the default handling of a message this window received.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// Creates the hidden window and runs its message loop until it is closed. `ready` gets the window
/// (as an integer, so it can cross threads) or `None` if it could not be made.
fn run(output: UnboundedSender<SystemMotion>, ready: Sender<Option<isize>>) {
    // SAFETY: plain Win32 calls on this thread; the window and the notification handle are released
    // before the thread ends.
    unsafe {
        let class = w!("PsytifyMotionWatcher");
        let instance = GetModuleHandleW(PCWSTR::null()).ok();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance.map(Into::into).unwrap_or_default(),
            lpszClassName: class,
            ..Default::default()
        };
        // 0 also when the class is already registered (a second core in the process): not an error.
        RegisterClassW(&wc);
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!(""),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            instance.map(Into::into),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(_) => {
                let _ = ready.send(None);
                return;
            }
        };
        let power = RegisterPowerSettingNotification(
            HANDLE(hwnd.0),
            &GUID_POWER_SAVING_STATUS,
            DEVICE_NOTIFY_WINDOW_HANDLE,
        )
        .ok();
        SINK.with(|sink| *sink.borrow_mut() = Some(output));
        notify();
        let _ = ready.send(Some(hwnd.0 as isize));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        if let Some(power) = power {
            let _ = UnregisterPowerSettingNotification(power);
        }
        SINK.with(|sink| *sink.borrow_mut() = None);
    }
}

/// Closes the window and joins the thread when the stream is dropped.
struct Watcher {
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: posting to a window of ours; if it is already gone the call just fails.
        let _ = unsafe { PostMessageW(Some(HWND(self.hwnd as *mut c_void)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The first reading and then one at each real change. Without a window the stream ends at once.
pub fn events() -> impl Stream<Item = SystemMotion> + Send + 'static {
    crate::media::channel(4, |output| async move {
        let (readings, mut received) = unbounded_channel();
        let (ready, started) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("psytify-motion".into())
            .spawn(move || run(readings, ready))
            .ok();
        // The reply is quick (a window and two reads); the wait is not on a timer.
        let hwnd = tokio::task::spawn_blocking(move || started.recv().ok().flatten()).await.ok().flatten();
        let (Some(hwnd), Some(thread)) = (hwnd, thread) else { return };
        let _watcher = Watcher { hwnd, thread: Some(thread) };
        let mut sent = None;
        while let Some(now) = received.recv().await {
            if sent != Some(now) {
                sent = Some(now);
                if output.send(now).await.is_err() {
                    return;
                }
            }
        }
    })
}
