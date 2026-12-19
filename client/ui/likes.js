// Liked Songs: the set of liked video ids, kept in sync with the server and toggled optimistically.
export function createLikes({ api, tx, toast }) {
  const ids = new Set();
  const listeners = [];
  const changed = () => listeners.forEach((fn) => fn());

  async function load() {
    try {
      const list = await api('/likes/ids');
      ids.clear();
      for (const id of list) ids.add(id);
    } catch {
      // Without the list every heart starts empty; toggling still reports its own errors.
      ids.clear();
    }
    changed();
  }

  async function toggle(track) {
    const liked = ids.has(track.id);
    if (liked) ids.delete(track.id);
    else ids.add(track.id);
    changed();
    try {
      if (liked) await api(`/likes/${encodeURIComponent(track.id)}`, { method: 'DELETE' });
      else await api(`/likes/${encodeURIComponent(track.id)}`, { method: 'PUT', body: track });
      toast(tx(liked ? 'unliked' : 'liked'));
    } catch (e) {
      if (liked) ids.add(track.id);
      else ids.delete(track.id);
      changed();
      toast(tx('likeError', { msg: e.message }), 'error');
    }
  }

  return {
    has: (id) => ids.has(id),
    count: () => ids.size,
    load,
    toggle,
    onChange: (fn) => listeners.push(fn),
  };
}
