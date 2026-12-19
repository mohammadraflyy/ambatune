// The queue and playback position survive a restart through localStorage.
const KEY = 'session';

export const resumeOn = () => localStorage.getItem('resume') !== 'off';

export function saveSession(snapshot) {
  localStorage.setItem(KEY, JSON.stringify(snapshot));
}

export function clearSession() {
  localStorage.removeItem(KEY);
}

// Returns null for a missing or malformed snapshot, so a bad save never blocks startup.
export function loadSession() {
  let s;
  try {
    s = JSON.parse(localStorage.getItem(KEY));
  } catch {
    return null;
  }
  const valid = s && Array.isArray(s.queue) && s.queue.length > 0 && Array.isArray(s.order) && Array.isArray(s.labels)
    && Number.isInteger(s.pos) && s.pos >= 0 && s.pos < s.order.length
    && s.order.every((i) => Number.isInteger(i) && i >= 0 && i < s.queue.length);
  return valid ? s : null;
}
