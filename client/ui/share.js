// Sharing playlists: export to a .ambatune.json file, import such a file, or copy the list as plain text.
const FORMAT = 'ambatune-playlist';

export function exportPlaylist(p, tracks) {
  const data = { format: FORMAT, version: 1, name: p.name, description: p.description || null, tracks };
  const url = URL.createObjectURL(new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' }));
  const a = document.createElement('a');
  a.href = url;
  a.download = `${p.name.replace(/[\\/:*?"<>|]+/g, '_')}.ambatune.json`;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

export function playlistAsText(p, tracks) {
  const lines = tracks.map((t, i) => `${i + 1}. ${t.title} (${t.channel}) https://www.youtube.com/watch?v=${t.id}`);
  return [p.name, ...lines].join('\n');
}

const isTrack = (t) => t && typeof t.id === 'string' && /^[\w-]{11}$/.test(t.id) && typeof t.title === 'string'
  && typeof t.channel === 'string' && typeof t.channel_id === 'string' && Number.isFinite(t.duration);

// Throws a readable message when the file isn't an Ambatune playlist export.
export function parsePlaylistFile(text, invalidMessage) {
  let data;
  try {
    data = JSON.parse(text);
  } catch {
    throw new Error(invalidMessage);
  }
  if (data?.format !== FORMAT || data.version !== 1 || typeof data.name !== 'string' || !Array.isArray(data.tracks) || !data.tracks.every(isTrack)) {
    throw new Error(invalidMessage);
  }
  return data;
}
