//! Windows only: the window frame tweaks GPUI does not expose.
//!
//! With client decorations Windows 11 still draws its 1 px accent or grey border around the window, which sat
//! next to the panels' own edge as a second, lighter border. `DWMWA_BORDER_COLOR = DWMWA_COLOR_NONE` removes it;
//! Windows 10 does not know the attribute and the call fails harmlessly.
#![allow(unsafe_code)]

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DwmSetWindowAttribute};

/// Removes the system border of `window` (best effort: any failure leaves the default border).
pub fn drop_system_border(window: &gpui::Window) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else { return };
    let hwnd = HWND(win32.hwnd.get() as *mut core::ffi::c_void);
    let none: u32 = DWMWA_COLOR_NONE;
    // SAFETY: `hwnd` is the live window GPUI just created on this thread; the attribute reads a `u32` from a
    // pointer valid for the duration of the call, with its exact size.
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&raw const none).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    // Windows 10 refuses the attribute: the default border stays, nothing to report.
    let _ = result;
}
