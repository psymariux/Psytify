//! The tray on Windows: `Shell_NotifyIconW` with a hidden top-level window on its own thread (top-level, not
//! message-only, so it receives the `TaskbarCreated` broadcast and puts the icon back when Explorer restarts).
//! The thread sleeps in `GetMessageW`; left click toggles the window, right click opens `TrackPopupMenu`.
// Win32 calls are `unsafe`: allowed only in this module (the crate denies `unsafe_code`).
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::mpsc::UnboundedSender;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIcon, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, HICON, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SM_CXSMICON, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONUP, WM_NULL,
    WM_RBUTTONUP, WNDCLASSW,
};
use windows::core::{PCWSTR, w};

use super::{Menu, TrayEvent};

/// The icon's callback message.
const WM_TRAY: u32 = WM_APP + 1;
/// The menu changed: refresh the tooltip.
const WM_REFRESH: u32 = WM_APP + 2;
const ICON_ID: u32 = 1;

const ID_PLAY: usize = 1;
const ID_NEXT: usize = 2;
const ID_PREVIOUS: usize = 3;
const ID_WINDOW: usize = 4;
const ID_QUIT: usize = 5;

struct Shared {
    menu: Mutex<Menu>,
    events: UnboundedSender<TrayEvent>,
    /// The hidden window, 0 until created (an `HWND` is not `Send`).
    hwnd: AtomicIsize,
}

impl Shared {
    fn menu(&self) -> MutexGuard<'_, Menu> {
        self.menu.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn send(&self, event: TrayEvent) {
        let _ = self.events.send(event);
    }
}

/// What the window procedure needs, on the tray thread only.
struct Local {
    shared: Arc<Shared>,
    icon: HICON,
    taskbar_created: u32,
}

thread_local! {
    static LOCAL: RefCell<Option<Local>> = const { RefCell::new(None) };
}

pub struct Backend {
    shared: Arc<Shared>,
}

impl Backend {
    pub fn start(menu: Menu, events: UnboundedSender<TrayEvent>) -> Option<Self> {
        let shared = Arc::new(Shared { menu: Mutex::new(menu), events, hwnd: AtomicIsize::new(0) });
        let thread_shared = Arc::clone(&shared);
        std::thread::Builder::new().name("psytify-tray".to_owned()).spawn(move || run(thread_shared)).ok()?;
        Some(Self { shared })
    }

    pub fn set(&self, menu: Menu) {
        *self.shared.menu() = menu;
        if let Some(hwnd) = hwnd_of(&self.shared) {
            // SAFETY: posting to a window of this process; a destroyed one only makes the call fail.
            let _ = unsafe { PostMessageW(Some(hwnd), WM_REFRESH, WPARAM(0), LPARAM(0)) };
        }
    }

    pub fn shutdown(&self) {
        if let Some(hwnd) = hwnd_of(&self.shared) {
            // The icon goes now, from this thread (allowed): the process may end before the tray thread runs.
            let data = icon_data(hwnd);
            // SAFETY: `data` is a valid, initialised NOTIFYICONDATAW.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn hwnd_of(shared: &Shared) -> Option<HWND> {
    let raw = shared.hwnd.load(Ordering::Acquire);
    (raw != 0).then_some(HWND(raw as *mut c_void))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        ..NOTIFYICONDATAW::default()
    }
}

fn with_tip(mut data: NOTIFYICONDATAW, tip: &str) -> NOTIFYICONDATAW {
    let max = data.szTip.len() - 1;
    for (slot, unit) in data.szTip.iter_mut().zip(tip.encode_utf16().take(max)) {
        *slot = unit;
    }
    data.uFlags |= NIF_TIP;
    data
}

/// Puts the icon in the notification area; `false` if there is no taskbar (yet).
fn add_icon(hwnd: HWND, local: &Local) -> bool {
    let mut data = icon_data(hwnd);
    data.uFlags = NIF_MESSAGE | NIF_ICON;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = local.icon;
    let data = with_tip(data, &local.shared.menu().tooltip());
    // SAFETY: `data` is a valid, initialised NOTIFYICONDATAW.
    unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool()
}

/// The app icon at the small-icon size of the system (whole-pixel steps of the 16 px face, centred).
fn make_icon(instance: HINSTANCE) -> Option<HICON> {
    // SAFETY: plain query.
    let side = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 256) as u32;
    let pixels = super::icon(side)?;
    let bgra: Vec<u8> =
        pixels.rgba.as_chunks::<4>().0.iter().flat_map(|&[r, g, b, a]| [b, g, r, a]).collect();
    // The 1-bit AND mask, rows padded to 16 bits; all zero: the alpha channel decides.
    let row = side.div_ceil(16) as usize * 2;
    let mask = vec![0u8; row * side as usize];
    // SAFETY: both buffers are sized for `side` x `side` (32 bpp colour, 1 bpp mask) and outlive the call.
    unsafe { CreateIcon(Some(instance), side as i32, side as i32, 1, 32, mask.as_ptr(), bgra.as_ptr()) }.ok()
}

fn run(shared: Arc<Shared>) {
    // SAFETY: standard window class and window creation on this thread; every pointer outlives its call.
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let instance = HINSTANCE(module.0);
        let class = w!("PsytifyTray");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        // Never shown (no WS_VISIBLE), but top-level so the TaskbarCreated broadcast reaches it.
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Psytify"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        ) else {
            return;
        };
        let Some(icon) = make_icon(instance) else {
            let _ = DestroyWindow(hwnd);
            return;
        };
        let local = Local {
            shared: Arc::clone(&shared),
            icon,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
        };
        shared.send(TrayEvent::Available(add_icon(hwnd, &local)));
        LOCAL.with(|cell| *cell.borrow_mut() = Some(local));
        shared.hwnd.store(hwnd.0 as isize, Ordering::Release);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        shared.hwnd.store(0, Ordering::Release);
        let _ = DestroyIcon(icon);
    }
}

/// `&` marks the access key in a Win32 menu: a track title shows it as written.
fn menu_text(text: &str) -> Vec<u16> {
    wide(&text.replace('&', "&&"))
}

fn show_menu(hwnd: HWND, shared: &Shared) {
    let menu = shared.menu().clone();
    // SAFETY: the menu is created, shown and destroyed here; the strings outlive each AppendMenuW.
    unsafe {
        let Ok(popup) = CreatePopupMenu() else { return };
        let rows: [(usize, Vec<u16>, bool); 6] = [
            (0, menu_text(menu.track_label()), false),
            (ID_PLAY, wide(menu.play_label()), true),
            (ID_NEXT, wide("Successivo"), true),
            (ID_PREVIOUS, wide("Precedente"), true),
            (ID_WINDOW, wide(menu.window_label()), true),
            (ID_QUIT, wide("Esci"), true),
        ];
        for (id, text, enabled) in &rows {
            if *id == ID_WINDOW {
                let _ = AppendMenuW(popup, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let flags = if *enabled { MF_STRING } else { MF_STRING | MF_GRAYED };
            let _ = AppendMenuW(popup, flags, *id, PCWSTR(text.as_ptr()));
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        // Without the foreground the menu would not close on an outside click.
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            at.x,
            at.y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(popup);
        let event = match chosen.0 as usize {
            ID_PLAY => TrayEvent::PlayPause,
            ID_NEXT => TrayEvent::Next,
            ID_PREVIOUS => TrayEvent::Previous,
            ID_WINDOW => menu.window_event(),
            ID_QUIT => TrayEvent::Quit,
            _ => return,
        };
        shared.send(event);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let handled = LOCAL.with(|cell| {
        let borrowed = cell.borrow();
        let local = borrowed.as_ref()?;
        match msg {
            WM_TRAY => match (lparam.0 & 0xFFFF) as u32 {
                WM_LBUTTONUP => local.shared.send(TrayEvent::Toggle),
                WM_RBUTTONUP => {
                    let shared = Arc::clone(&local.shared);
                    // The menu runs a nested loop that re-enters this procedure: release the borrow first.
                    drop(borrowed);
                    show_menu(hwnd, &shared);
                }
                _ => {}
            },
            WM_REFRESH => {
                let data = with_tip(icon_data(hwnd), &local.shared.menu().tooltip());
                // SAFETY: `data` is a valid, initialised NOTIFYICONDATAW.
                let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
            }
            WM_CLOSE => {
                // SAFETY: our own window, on its thread.
                let _ = unsafe { DestroyWindow(hwnd) };
            }
            WM_DESTROY => {
                let data = icon_data(hwnd);
                // SAFETY: valid data; quitting the loop of this thread.
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &data);
                    PostQuitMessage(0);
                }
            }
            _ if msg == local.taskbar_created && local.taskbar_created != 0 => {
                local.shared.send(TrayEvent::Available(add_icon(hwnd, local)));
            }
            _ => return None,
        }
        Some(LRESULT(0))
    });
    // SAFETY: default handling of the messages we do not take.
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) })
}
