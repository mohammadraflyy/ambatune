//! Win32 pieces Slint/winit don't cover: the maximized frameless window's bounds, working-set trimming
//! while hidden, double-click timing, the clipboard and opening links.

use std::time::{Duration, Instant};

use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{MINMAXINFO, SW_SHOWNORMAL, WM_GETMINMAXINFO};

const CF_UNICODETEXT: u32 = 13;

pub fn hwnd(window: &slint::Window) -> Option<HWND> {
    window
        .with_winit_window(|w| match w.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => Some(h.hwnd.get() as HWND),
            _ => None,
        })
        .flatten()
}

/// A frameless window maximizes to the monitor rect plus its hidden resize border, so it overhung the
/// screen; pin the maximized size and position to the monitor's work area instead (taskbar stays visible).
unsafe extern "system" fn subclass(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    // SAFETY: called by Windows with valid arguments for this window; lp points at a MINMAXINFO for this message.
    unsafe {
        let r = DefSubclassProc(hwnd, msg, wp, lp);
        if msg == WM_GETMINMAXINFO {
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) != 0 {
                let (work, mon): (RECT, RECT) = (info.rcWork, info.rcMonitor);
                let mm = &mut *(lp as *mut MINMAXINFO);
                mm.ptMaxPosition.x = work.left - mon.left;
                mm.ptMaxPosition.y = work.top - mon.top;
                mm.ptMaxSize.x = work.right - work.left;
                mm.ptMaxSize.y = work.bottom - work.top;
            }
        }
        r
    }
}

pub fn fix_maximize(window: &slint::Window) -> bool {
    let Some(h) = hwnd(window) else { return false };
    // SAFETY: h is our live top-level window; the subclass proc stays valid for the process lifetime.
    unsafe { SetWindowSubclass(h, Some(subclass), 1, 0) != 0 }
}

/// Hands every page Windows can reclaim back to the OS (EmptyWorkingSet); used when hiding to the tray.
pub fn trim_working_set() {
    // SAFETY: the pseudo handle for this process; (-1, -1) is the documented "trim now" request.
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
}

/// Double-click detection for the title bar: `drag_window()` starts the OS move loop on the first
/// press, so the second click never reaches Slint as a double-click.
pub struct ClickTimer(Option<Instant>);

impl ClickTimer {
    pub fn new() -> ClickTimer {
        ClickTimer(None)
    }

    /// True when this press completes a double-click.
    pub fn press(&mut self) -> bool {
        // SAFETY: no arguments.
        let limit = Duration::from_millis(unsafe { GetDoubleClickTime() } as u64);
        let now = Instant::now();
        let double = self.0.is_some_and(|t| now.duration_since(t) <= limit);
        self.0 = if double { None } else { Some(now) };
        double
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn open_url(url: &str) -> Result<(), String> {
    let (op, file) = (wide("open"), wide(url));
    // SAFETY: NUL-terminated strings that outlive the call.
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if r as isize > 32 { Ok(()) } else { Err(format!("ShellExecute error {}", r as isize)) }
}

pub fn copy_text(text: &str) -> Result<(), String> {
    let data = wide(text);
    // SAFETY: standard clipboard sequence; the global block is filled while locked and owned by the
    // clipboard after SetClipboardData succeeds.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("the clipboard is busy".into());
        }
        EmptyClipboard();
        let bytes = data.len() * 2;
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes);
        let ok = !mem.is_null() && {
            let p = GlobalLock(mem) as *mut u16;
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            GlobalUnlock(mem);
            !SetClipboardData(CF_UNICODETEXT, mem).is_null()
        };
        CloseClipboard();
        if ok { Ok(()) } else { Err("SetClipboardData failed".into()) }
    }
}
