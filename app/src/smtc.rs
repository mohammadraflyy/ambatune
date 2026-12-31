//! Media overlay + media keys through souvlaki: SystemMediaTransportControls on Windows, MPRIS on Linux.

use std::time::Duration;

use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};

pub struct Smtc(MediaControls);

#[cfg(windows)]
fn hwnd(window: &slint::Window) -> Result<Option<*mut std::ffi::c_void>, String> {
    use slint::winit_030::WinitWindowAccessor;
    use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let hwnd = window
        .with_winit_window(|w| match w.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => Some(h.hwnd.get() as *mut std::ffi::c_void),
            _ => None,
        })
        .flatten()
        .ok_or("no Win32 window handle")?;
    Ok(Some(hwnd))
}

/// MPRIS needs no window, but souvlaki panics on its own thread when it can't reach the session
/// bus or take the player's name, so both are checked first.
#[cfg(target_os = "linux")]
fn hwnd(_: &slint::Window) -> Result<Option<*mut std::ffi::c_void>, String> {
    let taken = crate::win::answer_within(Duration::from_millis(500), || {
        let name = "org.mpris.MediaPlayer2.ambatune".try_into().map_err(zbus::Error::from)?;
        let conn = zbus::blocking::Connection::session()?;
        Ok::<bool, zbus::Error>(zbus::blocking::fdo::DBusProxy::new(&conn)?.name_has_owner(name)?)
    });
    match taken {
        Some(Ok(false)) => Ok(None),
        Some(Ok(true)) => Err("another Ambatune has the MPRIS name".into()),
        Some(Err(e)) => Err(e.to_string()),
        None => Err("the session bus did not answer".into()),
    }
}

impl Smtc {
    /// Needs the window's HWND, so call it once the event loop runs (e.g. from a zero-delay Timer).
    pub fn new(window: &slint::Window, on_event: impl Fn(MediaControlEvent) + Send + 'static) -> Result<Smtc, String> {
        let config = PlatformConfig { display_name: "Ambatune", dbus_name: "ambatune", hwnd: hwnd(window)? };
        let mut controls = MediaControls::new(config).map_err(|e| e.to_string())?;
        controls.attach(on_event).map_err(|e| e.to_string())?;
        Ok(Smtc(controls))
    }

    pub fn now_playing(&mut self, title: &str, artist: &str, cover_url: &str, duration: Duration) {
        let meta = MediaMetadata {
            title: Some(title),
            artist: Some(artist),
            cover_url: Some(cover_url),
            duration: Some(duration),
            ..Default::default()
        };
        self.0.set_metadata(meta).ok();
    }

    pub fn playback(&mut self, playing: bool, position: Duration) {
        let progress = Some(MediaPosition(position));
        let state = if playing { MediaPlayback::Playing { progress } } else { MediaPlayback::Paused { progress } };
        self.0.set_playback(state).ok();
    }
}
