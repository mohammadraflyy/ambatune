// Offline downloads: the server keeps the files; this tracks their status and polls only while one is in progress.
export function createDownloads({ api, tx, toast }) {
  const byId = new Map();
  let list = [];
  let timer = 0;
  const listeners = [];
  const changed = () => listeners.forEach((fn) => fn());
  const busy = () => list.some((d) => d.status === 'queued' || d.status === 'downloading');

  async function load() {
    try {
      list = await api('/downloads');
    } catch {
      list = [];
    }
    byId.clear();
    for (const d of list) byId.set(d.track.id, d);
    changed();
    schedule();
  }

  function schedule() {
    if (busy() && !timer) timer = setInterval(load, 2000);
    else if (!busy() && timer) {
      clearInterval(timer);
      timer = 0;
    }
  }

  return {
    load,
    list: () => list,
    status: (id) => byId.get(id)?.status || null,
    async download(track) {
      try {
        await api(`/downloads/${encodeURIComponent(track.id)}`, { method: 'POST', body: track });
        toast(tx('downloadQueued', { title: track.title }));
        await load();
      } catch (e) {
        toast(tx('downloadError', { msg: e.message }), 'error');
      }
    },
    async remove(track) {
      try {
        await api(`/downloads/${encodeURIComponent(track.id)}`, { method: 'DELETE' });
        toast(tx('downloadRemoved', { title: track.title }));
        await load();
      } catch (e) {
        toast(tx('downloadError', { msg: e.message }), 'error');
      }
    },
    totalBytes: () => list.filter((d) => d.status === 'done').reduce((sum, d) => sum + (d.bytes || 0), 0),
    onChange: (fn) => listeners.push(fn),
  };
}
