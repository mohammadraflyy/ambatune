// Tray icon glue: the menu's playback items, the close-to-tray setting, and the song in the tooltip.
// In a plain browser there is no tray, so everything here is a no-op.
const tauri = window.__TAURI__;

/** Stores the "close button keeps Ambatune running in the tray" setting and tells the app; on by default. */
export function setCloseToTray(on) {
  localStorage.setItem('closeToTray', on ? '1' : '0');
  tauri?.core.invoke('set_close_to_tray', { enabled: on });
}

if (tauri) {
  const { core, event } = tauri;
  const BUTTONS = { toggle: 'play', next: 'next', prev: 'prev' };
  event.listen('tray-action', ({ payload }) => document.getElementById(BUTTONS[payload])?.click());
  core.invoke('set_close_to_tray', { enabled: localStorage.getItem('closeToTray') !== '0' });

  const now = document.getElementById('now');
  let tooltip = '';
  new MutationObserver(() => {
    const title = now.querySelector('.now-title')?.textContent;
    const artist = now.querySelector('.now-ch')?.textContent;
    // Windows cuts tray tooltips at 128 UTF-16 units, without room for the terminator.
    const text = (title ? `${title} — ${artist}` : 'Ambatune').slice(0, 120);
    if (text === tooltip) return;
    tooltip = text;
    core.invoke('tray_set_tooltip', { text });
  }).observe(now, { childList: true, subtree: true, characterData: true });
}
