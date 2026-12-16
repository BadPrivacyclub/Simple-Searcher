//! Windows integration: acrylic backdrop, placement and focus of the overlay, global hotkey.

use std::ffi::c_void;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::core::BOOL;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, GetSystemMetrics, SetForegroundWindow, MSG, SM_CXSCREEN, SM_CYSCREEN, WM_HOTKEY,
};

fn hwnd(window: &slint::Window) -> Option<HWND> {
    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut c_void)),
        _ => None,
    }
}

fn set_attribute<T>(
    hwnd: HWND,
    attribute: windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE,
    value: &T,
) {
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            attribute,
            value as *const T as *const c_void,
            std::mem::size_of::<T>() as u32,
        );
    }
}

/// Asks the window manager for an acrylic backdrop with rounded corners and dark tint.
/// Windows 10 and disabled transparency effects ignore the request, the panel stays
/// readable on its own because it is drawn with a solid semi-opaque fill.
pub fn apply_glass(window: &slint::Window) {
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    // Prototype switch for comparing backdrop setups: none, backdrop (default), full.
    // Extending the frame into the client area ("full") lets DWM draw ghost caption
    // buttons over the panel, so the backdrop alone is the default.
    let mode = std::env::var("SS_GLASS").unwrap_or_else(|_| "backdrop".into());
    if mode == "none" {
        return;
    }
    set_attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &BOOL(1));
    set_attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_ROUND);
    set_attribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &DWMSBT_TRANSIENTWINDOW);
    if mode == "backdrop" {
        return;
    }
    let margins = MARGINS {
        cxLeftWidth: -1,
        cxRightWidth: -1,
        cyTopHeight: -1,
        cyBottomHeight: -1,
    };
    unsafe {
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

/// Centers the window horizontally, a quarter of the screen height from the top.
pub fn place(window: &slint::Window) {
    let size = window.size();
    let (screen_w, screen_h) =
        unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    let x = (screen_w - size.width as i32) / 2;
    let y = screen_h / 4;
    window.set_position(slint::PhysicalPosition::new(x, y));
}

/// Brings the window to the foreground. Allowed right after the hotkey press,
/// which gives this process the right to activate its windows.
pub fn bring_to_front(window: &slint::Window) {
    if let Some(hwnd) = hwnd(window) {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// Registers Ctrl+Alt+Space on a dedicated thread and calls `on_press` for every press.
/// Returns an error when another program already owns the combination.
pub fn listen_hotkey(on_press: impl Fn() + Send + 'static) -> Result<(), String> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let registered = unsafe {
            RegisterHotKey(
                None,
                1,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                VK_SPACE.0 as u32,
            )
        };
        let ok = registered.is_ok();
        let _ = ready_tx.send(registered.map_err(|e| e.to_string()));
        if !ok {
            return;
        }
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            if msg.message == WM_HOTKEY {
                on_press();
            }
        }
    });
    ready_rx.recv().map_err(|e| e.to_string())?
}
