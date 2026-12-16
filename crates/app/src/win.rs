//! Windows integration: acrylic backdrop, placement and focus of the overlay, global
//! hotkey, single instance.

use std::cell::RefCell;
use std::ffi::c_void;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, WAIT_OBJECT_0,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, CreateEventW, GetCurrentThreadId, SetEvent, WaitForSingleObject, INFINITE,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SetFocus, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VIRTUAL_KEY,
    VK_CONTROL, VK_MENU, VK_SPACE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId,
    MessageBoxW, SetForegroundWindow, EVENT_SYSTEM_FOREGROUND, MB_ICONWARNING, MB_OK, MSG,
    SM_CXSCREEN, SM_CYSCREEN, WINEVENT_OUTOFCONTEXT, WM_HOTKEY,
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

/// Brings the window to the foreground with keyboard focus. Windows refuses to activate
/// a window of a background process in some situations (for example when the desktop is
/// in front), so the input of this thread is attached to the foreground thread for the
/// time of the activation, which lifts the restriction.
pub fn bring_to_front(window: &slint::Window) {
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    unsafe {
        let foreground = GetForegroundWindow();
        let this_thread = GetCurrentThreadId();
        let foreground_thread = GetWindowThreadProcessId(foreground, None);
        let attach = foreground_thread != 0 && foreground_thread != this_thread;
        if attach {
            let _ = AttachThreadInput(this_thread, foreground_thread, true);
        }
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        if attach {
            let _ = AttachThreadInput(this_thread, foreground_thread, false);
        }
    }
}

/// Waits up to a second until Ctrl and Alt of the hotkey are released. Their key-up
/// events would otherwise arrive while the input of the overlay thread is attached to
/// another thread, and the overlay would keep treating both keys as held down.
fn wait_modifiers_released() {
    let held = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } < 0;
    for _ in 0..100 {
        if !held(VK_CONTROL) && !held(VK_MENU) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// The first running copy of the app. A second start sets the named event and exits,
/// the first copy shows its search in response.
pub struct Instance(usize);

const SHOW_EVENT: PCWSTR = w!("Local\\SimpleSearch.Show");

/// None when another copy runs already: it has been asked to show its search. When the
/// event cannot be created at all, the app runs without the single instance check.
pub fn single_instance() -> Option<Instance> {
    unsafe {
        let Ok(event) = CreateEventW(None, false, false, SHOW_EVENT) else {
            return Some(Instance(0));
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = SetEvent(event);
            let _ = CloseHandle(event);
            return None;
        }
        // HANDLE is not Send, the raw value crosses to the waiting thread.
        Some(Instance(event.0 as usize))
    }
}

impl Instance {
    /// Calls `on_show` every time another start of the app asks for the search.
    /// The event stays open for the life of the process.
    pub fn on_show(self, on_show: impl Fn() + Send + 'static) {
        if self.0 == 0 {
            return;
        }
        std::thread::spawn(move || {
            let event = HANDLE(self.0 as *mut c_void);
            while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
                on_show();
            }
        });
    }
}

/// Shows a warning box. The release build has no console to print to.
pub fn warn(text: &str) {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            w!("Simple Search"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

/// True when the window is the active window of the desktop.
pub fn is_foreground(window: &slint::Window) -> bool {
    hwnd(window).is_some_and(|hwnd| unsafe { GetForegroundWindow() } == hwnd)
}

thread_local! {
    static ON_FOREGROUND: RefCell<Option<Box<dyn Fn()>>> = RefCell::new(None);
}

unsafe extern "system" fn foreground_changed(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    ON_FOREGROUND.with(|f| {
        if let Some(f) = f.borrow().as_ref() {
            f();
        }
    });
}

/// Registers Ctrl+Alt+Space on a dedicated thread and calls `on_press` for every press.
/// The same thread reports every change of the active window through `on_foreground`:
/// winit does not deliver focus events for the overlay, so focus loss is taken from
/// the system instead. Returns an error when another program already owns the hotkey.
pub fn listen(
    on_press: impl Fn() + Send + 'static,
    on_foreground: impl Fn() + Send + 'static,
) -> Result<(), String> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        ON_FOREGROUND.with(|f| *f.borrow_mut() = Some(Box::new(on_foreground)));
        // Out-of-context hooks are called on this thread from its message loop.
        let _hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(foreground_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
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
                wait_modifiers_released();
                on_press();
            }
        }
    });
    ready_rx.recv().map_err(|e| e.to_string())?
}
