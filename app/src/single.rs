//! One running instance: a named mutex claims it, a named event asks the first one to show itself.

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject,
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Returns false when another instance already runs (it has been told to show its window).
/// Otherwise `on_show` runs on a background thread each time a later launch asks.
pub fn claim(name: &str, on_show: impl Fn() + Send + 'static) -> bool {
    let mutex = wide(&format!("Local\\{name}.instance"));
    let event = wide(&format!("Local\\{name}.show"));
    // SAFETY: plain Win32 calls with NUL-terminated names; the mutex and event handles are
    // deliberately kept open for the life of the process.
    unsafe {
        CreateMutexW(std::ptr::null(), 0, mutex.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let h = OpenEventW(EVENT_MODIFY_STATE, 0, event.as_ptr());
            if !h.is_null() {
                SetEvent(h);
            }
            return false;
        }
        let h = CreateEventW(std::ptr::null(), 0, 0, event.as_ptr()) as usize;
        std::thread::spawn(move || {
            while WaitForSingleObject(h as _, INFINITE) == 0 {
                on_show();
            }
        });
    }
    true
}
