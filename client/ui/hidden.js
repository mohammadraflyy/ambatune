// "Not interested": songs and channels the user hid; autoplay and radio skip them.
export function createHidden({ api, tx, toast }) {
  let items = [];
  const listeners = [];
  const changed = () => listeners.forEach((fn) => fn());
  const key = (kind, id) => `${kind}:${id}`;
  let keys = new Set();

  function set(list) {
    items = list;
    keys = new Set(list.map((x) => key(x.kind, x.id)));
    changed();
  }

  return {
    async load() {
      try {
        set(await api('/hidden'));
      } catch {
        // Without the list nothing is filtered; hiding again still reports its own errors.
        set([]);
      }
    },
    list: () => items,
    isHidden: (track) => keys.has(key('track', track.id)) || keys.has(key('channel', track.channel_id)),
    async hide(kind, id, label) {
      try {
        await api(`/hidden/${kind}/${encodeURIComponent(id)}`, { method: 'PUT', body: { label } });
        set([...items.filter((x) => key(x.kind, x.id) !== key(kind, id)), { kind, id, label }]);
        toast(tx(kind === 'track' ? 'hiddenSong' : 'hiddenChannel', { label }));
      } catch (e) {
        toast(tx('hideError', { msg: e.message }), 'error');
      }
    },
    async unhide(kind, id) {
      try {
        await api(`/hidden/${kind}/${encodeURIComponent(id)}`, { method: 'DELETE' });
        set(items.filter((x) => key(x.kind, x.id) !== key(kind, id)));
      } catch (e) {
        toast(tx('hideError', { msg: e.message }), 'error');
      }
    },
    onChange: (fn) => listeners.push(fn),
  };
}
