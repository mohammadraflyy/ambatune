// Sleep timer: pause after N minutes (fading out over the last 10 s) or at the end of the current song.
const FADE_SECONDS = 10;

export function createSleepTimer({ tx, onScale, onExpire }) {
  let endsAt = 0;
  let endOfTrack = false;
  let timer = 0;
  const listeners = [];
  const changed = () => listeners.forEach((fn) => fn());

  function clear() {
    clearInterval(timer);
    timer = 0;
    endsAt = 0;
    endOfTrack = false;
    onScale(1);
    changed();
  }

  // Ticks once a second: updates the countdown and the fade, then pauses at zero.
  function tick() {
    const left = (endsAt - Date.now()) / 1000;
    if (left <= 0) {
      clear();
      onExpire();
      return;
    }
    onScale(left < FADE_SECONDS ? left / FADE_SECONDS : 1);
    changed();
  }

  return {
    setMinutes(minutes) {
      clear();
      endsAt = Date.now() + minutes * 60000;
      timer = setInterval(tick, 1000);
      changed();
    },
    setEndOfTrack() {
      clear();
      endOfTrack = true;
      changed();
    },
    off: clear,
    // Called when a song finishes; true means playback should stop here instead of moving on.
    takeEndOfTrack() {
      if (!endOfTrack) return false;
      clear();
      return true;
    },
    active: () => endsAt > 0 || endOfTrack,
    endsWithTrack: () => endOfTrack,
    label() {
      if (endOfTrack) return tx('sleepEndOfTrack');
      if (!endsAt) return '';
      const left = Math.max(0, Math.round((endsAt - Date.now()) / 1000));
      return `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}`;
    },
    onChange: (fn) => listeners.push(fn),
  };
}
