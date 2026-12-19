const $ = (sel, root = document) => root.querySelector(sel);

const ICONS = {
  brand: '<rect x="5" y="7" width="3.6" height="9" rx="1.8"/><rect x="10.2" y="3.5" width="3.6" height="12.5" rx="1.8"/><rect x="15.4" y="6" width="3.6" height="10" rx="1.8"/><rect x="3.5" y="18" width="17" height="2.2" rx="1.1"/>',
  home: '<path d="M12 2.8 3 9.6V21h6.5v-6.2h5V21H21V9.6z"/>',
  search: '<path d="M10.5 3a7.5 7.5 0 0 1 5.92 12.1l4.79 4.79-1.42 1.41-4.78-4.78A7.5 7.5 0 1 1 10.5 3zm0 2a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11z"/>',
  library: '<path d="M4 3h2.2v18H4zm5 0h2.2v18H9zm4.6 1 2.06-.75 6.16 16.9-2.07.76z"/>',
  plus: '<path d="M11 4h2v7h7v2h-7v7h-2v-7H4v-2h7z"/>',
  minus: '<path d="M5 11h14v2H5z"/>',
  settings: '<path d="M3 6h10v2H3zm15 0h3v2h-3zM14 3.5h2.2v7H14zM3 16h3v2H3zm8 0h10v2H11zM7 13.5h2.2v7H7z"/>',
  close: '<path d="M6.4 5 12 10.6 17.6 5 19 6.4 13.4 12l5.6 5.6-1.4 1.4-5.6-5.6L6.4 19 5 17.6l5.6-5.6L5 6.4z"/>',
  play: '<path d="M7 4.6v14.8a1 1 0 0 0 1.52.85l12.1-7.4a1 1 0 0 0 0-1.7L8.52 3.75A1 1 0 0 0 7 4.6z"/>',
  pause: '<rect x="5.5" y="4" width="4.5" height="16" rx="1"/><rect x="14" y="4" width="4.5" height="16" rx="1"/>',
  loading: '<path d="M12 2.5a9.5 9.5 0 1 0 9.5 9.5h-2.6A6.9 6.9 0 1 1 12 5.1z"/>',
  prev: '<path d="M5 4h2.4v16H5zm3.8 8L20 4.3v15.4z"/>',
  next: '<path d="M16.6 4H19v16h-2.4zM4 4.3 15.2 12 4 19.7z"/>',
  shuffle: '<path d="M3 7h3.2c2 0 3.3.9 4.3 2.6l3 4.8c1 1.7 2.3 2.6 4.3 2.6H21M3 17h3.2c1.2 0 2.1-.3 2.9-1M15 8c.8-.7 1.7-1 2.8-1H21M18 4l3 3-3 3M18 14l3 3-3 3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>',
  repeat: '<path d="M4 12V9.5A3.5 3.5 0 0 1 7.5 6H20M17 3l3 3-3 3M20 12v2.5a3.5 3.5 0 0 1-3.5 3.5H4M7 21l-3-3 3-3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>',
  queue: '<path d="M3 5h18v2H3zm0 6h11v2H3zm0 6h11v2H3zm14-4.5v7l5-3.5z"/>',
  volume: '<path d="M3 9h4l5-4.2v14.4L7 15H3z"/><path d="M15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
  muted: '<path d="M3 9h4l5-4.2v14.4L7 15H3z"/><path d="m16 9.5 5 5m0-5-5 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
  more: '<circle cx="5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="19" cy="12" r="1.8"/>',
  note: '<path d="M9 17.5V6l11-2.2v11.7" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/><circle cx="6.5" cy="17.5" r="2.7"/><circle cx="17.5" cy="15.5" r="2.7"/>',
  clock: '<path d="M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18zm0 2a7 7 0 1 0 0 14 7 7 0 0 0 0-14zm-1 2h2v4.6l3.2 3.2-1.4 1.4-3.8-3.8z"/>',
  edit: '<path d="M4 20h4L19 9l-4-4L4 16z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>',
  trash: '<path d="M4 7h16M10 11v6m4-6v6M6 7l1 13h10l1-13M9 7V4h6v3" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>',
  person: '<path d="M12 3a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9zm0 10.5c4.4 0 8 2.2 8 5.5V21H4v-2c0-3.3 3.6-5.5 8-5.5z"/>',
};

const svg = (name) => `<svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">${ICONS[name]}</svg>`;

function icon(name) {
  const span = document.createElement('span');
  setIcon(span, name);
  return span;
}

function setIcon(span, name) {
  span.dataset.icon = name;
  span.innerHTML = svg(name);
}

function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value == null || value === false) continue;
    if (key === 'class') el.className = value;
    else if (key.startsWith('on')) el.addEventListener(key.slice(2), value);
    else el.setAttribute(key, value === true ? '' : value);
  }
  el.append(...children.flat(Infinity).filter((c) => c != null && c !== false));
  return el;
}

/* Server API */

// The server binds IPv4 loopback only; "localhost" can resolve to ::1 first.
const DEFAULT_SERVER = 'http://127.0.0.1:7878';
const server = () => (localStorage.getItem('server') || DEFAULT_SERVER).replace(/\/+$/, '');

async function api(path, { method = 'GET', body } = {}) {
  let res;
  try {
    res = await fetch(server() + path, {
      method,
      headers: body ? { 'Content-Type': 'application/json' } : undefined,
      body: body && JSON.stringify(body),
    });
  } catch {
    throw new Error(`Can't reach the server at ${server()}. Check that it's running, or change the address in Settings.`);
  }
  if (!res.ok) {
    const data = await res.json().catch(() => null);
    throw new Error(data?.error || `The server replied ${res.status}.`);
  }
  return res.status === 204 ? null : res.json();
}

/* Formatting */

const pad = (n) => String(n).padStart(2, '0');

function clock(seconds) {
  const s = Math.max(0, Math.floor(seconds || 0));
  const hours = Math.floor(s / 3600);
  const mins = Math.floor((s % 3600) / 60);
  return hours ? `${hours}:${pad(mins)}:${pad(s % 60)}` : `${mins}:${pad(s % 60)}`;
}

function length(tracks) {
  const s = tracks.reduce((sum, t) => sum + t.duration, 0);
  const hours = Math.floor(s / 3600);
  const mins = Math.floor((s % 3600) / 60);
  if (hours) return `${hours} hr ${mins} min`;
  return mins ? `${mins} min` : `${s} sec`;
}

const songs = (n) => (n === 1 ? '1 song' : `${n} songs`);

function greeting() {
  const hour = new Date().getHours();
  if (hour < 12) return 'Good morning';
  return hour < 18 ? 'Good afternoon' : 'Good evening';
}

/* Thumbnails and covers */

// mqdefault is 16:9 without the letterbox bars hqdefault has, so a square object-fit crop stays clean.
const thumb = (id) => `https://i.ytimg.com/vi/${id}/mqdefault.jpg`;

function img(id, eager = false) {
  return h('img', { crossorigin: 'anonymous', src: thumb(id), alt: '', width: 320, height: 180, loading: eager ? null : 'lazy', decoding: 'async' });
}

function cover(tracks, name) {
  const ids = [...new Set(tracks.map((t) => t.id))];
  if (ids.length >= 4) return h('div', { class: 'cover mosaic' }, ids.slice(0, 4).map((id) => img(id)));
  if (ids.length) return h('div', { class: 'cover' }, img(ids[0]));
  return h('div', { class: 'cover' }, h('span', { class: 'initial' }, name ? name.trim().charAt(0).toUpperCase() : icon('note')));
}

// Dark tints keep white header text above 4.5:1; used when the cover can't be sampled.
const FALLBACK_TINTS = ['#5b3b2a', '#2f4f6b', '#4b2f5e', '#2e5a46', '#6b3040', '#55501f', '#2d4f5a', '#3f3f6b'];
const tintCache = new Map();

function hashTint(text) {
  let hash = 0;
  for (const ch of text) hash = (hash * 31 + ch.codePointAt(0)) >>> 0;
  return FALLBACK_TINTS[hash % FALLBACK_TINTS.length];
}

const linear = (c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const luminance = ([r, g, b]) => 0.2126 * linear(r / 255) + 0.7152 * linear(g / 255) + 0.0722 * linear(b / 255);

function sampleTint(id) {
  if (tintCache.has(id)) return Promise.resolve(tintCache.get(id));
  return new Promise((resolve) => {
    const image = new Image();
    image.crossOrigin = 'anonymous';
    image.onload = () => {
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 16;
      const ctx = canvas.getContext('2d', { willReadFrequently: true });
      ctx.drawImage(image, 0, 0, 16, 16);
      let data;
      try {
        data = ctx.getImageData(0, 0, 16, 16).data;
      } catch {
        // Tainted canvas: the image host stopped sending CORS headers.
        resolve(null);
        return;
      }
      let rgb = [0, 0, 0];
      for (let i = 0; i < data.length; i += 4) for (let c = 0; c < 3; c++) rgb[c] += data[i + c];
      rgb = rgb.map((v) => v / (data.length / 4));
      while (luminance(rgb) > 0.17) rgb = rgb.map((v) => v * 0.92);
      const color = `rgb(${rgb.map(Math.round).join(' ')})`;
      tintCache.set(id, color);
      resolve(color);
    };
    image.onerror = () => resolve(null);
    image.src = thumb(id);
  });
}

function applyTint(view) {
  const main = $('#main');
  main.style.setProperty('--tint', hashTint(view.title));
  if (!view.tracks?.length) return;
  sampleTint(view.tracks[0].id).then((color) => {
    if (color && state.view === view) main.style.setProperty('--tint', color);
  });
}

/* Toasts */

function toast(message, kind = 'info') {
  const box = $('#toasts');
  const el = h('div', { class: `toast ${kind}`, role: kind === 'error' ? 'alert' : 'status' }, h('span', {}, message));
  const remove = () => el.remove();
  el.append(h('button', { type: 'button', class: 'icon-btn', 'aria-label': 'Dismiss', onclick: remove }, icon('close')));
  box.append(el);
  while (box.children.length > 3) box.firstElementChild.remove();
  setTimeout(remove, 6000);
}

/* Menu */

let menuTrigger = null;

function menuItem(label, iconName, onSelect, cls = '') {
  return h('button', {
    type: 'button', role: 'menuitem', class: `menu-item ${cls}`, tabindex: '-1',
    onclick: () => { closeMenu(true); onSelect(); },
  }, icon(iconName), label);
}

function openMenu(trigger, items, pointer) {
  closeMenu();
  const menu = $('#menu');
  menu.replaceChildren(...items);
  menu.hidden = false;
  menuTrigger = trigger;
  trigger.setAttribute('aria-expanded', 'true');
  const rect = trigger.getBoundingClientRect();
  let left = pointer ? pointer.clientX : rect.right - menu.offsetWidth;
  let top = pointer ? pointer.clientY : rect.bottom + 4;
  left = Math.max(8, Math.min(left, innerWidth - menu.offsetWidth - 8));
  if (top + menu.offsetHeight > innerHeight - 8) top = Math.max(8, (pointer ? pointer.clientY : rect.top - 4) - menu.offsetHeight);
  menu.style.left = `${left}px`;
  menu.style.top = `${top}px`;
  menu.querySelector('[role="menuitem"]')?.focus();
}

function closeMenu(restoreFocus = false) {
  const menu = $('#menu');
  if (menu.hidden) return;
  menu.hidden = true;
  menuTrigger?.setAttribute('aria-expanded', 'false');
  if (restoreFocus && menuTrigger?.isConnected) menuTrigger.focus();
  menuTrigger = null;
}

$('#menu').addEventListener('keydown', (e) => {
  const items = [...$('#menu').querySelectorAll('[role="menuitem"]')];
  const at = items.indexOf(document.activeElement);
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    const step = e.key === 'ArrowDown' ? 1 : -1;
    items[(at + step + items.length) % items.length]?.focus();
  } else if (e.key === 'Escape') {
    e.preventDefault();
    closeMenu(true);
  } else if (e.key === 'Tab') {
    closeMenu(true);
  }
});

document.addEventListener('pointerdown', (e) => {
  if (!e.target.closest('#menu') && !e.target.closest('[aria-expanded="true"]')) closeMenu();
});
addEventListener('resize', () => closeMenu());
$('#main').addEventListener('scroll', () => {
  closeMenu();
  $('.topbar').classList.toggle('scrolled', $('#main').scrollTop > 40);
}, { passive: true });

/* Dialogs */

function confirmDialog(title, text, okLabel) {
  const dialog = $('#confirm');
  $('#confirm-title').textContent = title;
  $('#confirm-text').textContent = text;
  $('#confirm-ok').textContent = okLabel;
  dialog.returnValue = '';
  dialog.showModal();
  return new Promise((resolve) => dialog.addEventListener('close', () => resolve(dialog.returnValue === 'ok'), { once: true }));
}

$('#open-settings').addEventListener('click', () => {
  $('#server-url').value = server();
  $('#server-error').hidden = true;
  $('#settings').showModal();
});
$('#settings-cancel').addEventListener('click', () => $('#settings').close());
$('#settings-form').addEventListener('submit', (e) => {
  e.preventDefault();
  const value = $('#server-url').value.trim();
  let url;
  try {
    url = new URL(value);
  } catch {
    url = null;
  }
  // The app's CSP and the server's CORS only allow local addresses.
  if (!url || url.protocol !== 'http:' || !['localhost', '127.0.0.1'].includes(url.hostname)) {
    $('#server-error').textContent = 'Enter a local address such as http://127.0.0.1:7878.';
    $('#server-error').hidden = false;
    return;
  }
  localStorage.setItem('server', url.origin);
  $('#settings').close();
  state.home = null;
  loadPlaylists();
  go({ type: 'home' });
});

/* App state and views */

const state = {
  view: null,
  home: null,
  homeError: null,
  homeLoading: false,
  playlists: null,
  playlistsError: null,
  lastSearch: null,
};

function go(view) {
  state.view = view;
  closeMenu();
  render();
  $('#main').scrollTop = 0;
  if (view.type === 'home') loadHome();
  else if (view.load && !view.tracks) runLoad(view);
}

async function runLoad(view) {
  view.tracks = null;
  view.error = null;
  if (state.view === view) render();
  try {
    view.tracks = await view.load();
  } catch (e) {
    view.error = e.message;
  }
  if (state.view === view) render();
}

function render() {
  const view = state.view;
  const root = $('#view');
  const scroll = $('#main').scrollTop;
  root.replaceChildren();
  $('#main').style.removeProperty('--tint');
  $('#nav-home').toggleAttribute('aria-current', view.type === 'home');
  $('#nav-search').toggleAttribute('aria-current', view.type === 'search' || view.kind === 'Search');
  if ($('#nav-home').hasAttribute('aria-current')) $('#nav-home').setAttribute('aria-current', 'page');
  if ($('#nav-search').hasAttribute('aria-current')) $('#nav-search').setAttribute('aria-current', 'page');
  if (view.type === 'home') renderHome(root);
  else if (view.type === 'search') renderSearchStart(root);
  else renderList(root, view);
  $('#main').scrollTop = scroll;
  renderPlaylists();
  markPlaying();
}

function errorBox(title, message, retry) {
  return h('div', { class: 'error-box', role: 'alert' },
    h('h2', {}, title), h('p', {}, message),
    retry && h('button', { type: 'button', class: 'btn-ghost', onclick: retry }, 'Try again'));
}

/* Home */

async function loadHome() {
  if (state.homeLoading) return;
  state.homeLoading = true;
  try {
    state.home = await api('/home');
    state.homeError = null;
  } catch (e) {
    if (state.home) toast(`Couldn't refresh Home: ${e.message}`, 'error');
    else state.homeError = e.message;
  }
  state.homeLoading = false;
  if (state.view.type === 'home') render();
}

function renderHome(root) {
  $('#main').style.setProperty('--tint', '#1d5634');
  const data = state.home;
  const hero = h('section', { class: 'hero', 'aria-labelledby': 'home-title' }, h('h1', { class: 'greeting', id: 'home-title' }, greeting()));
  root.append(hero);

  if (!data && state.homeError) {
    root.append(errorBox("Couldn't load Home", state.homeError, () => { state.homeError = null; go({ type: 'home' }); }));
    return;
  }
  if (!data) {
    hero.append(h('p', { class: 'sr-only', role: 'status' }, 'Loading recommendations'),
      h('div', { class: 'tiles' }, Array.from({ length: 8 }, () => h('div', { class: 'sk sk-tile' }))));
    for (const title of ['Made for you', 'Recommended playlists']) root.append(cardSkeletons(title));
    return;
  }

  const recent = data.recent.slice(0, 8);
  hero.append(recent.length
    ? h('div', { class: 'tiles' }, recent.map((t, i) => tile(t, recent, i)))
    : h('p', { class: 'muted-line' }, 'Nothing played yet. Search for a song and it will show up here.'));

  root.append(cardSection('Made for you', data.mixes, 'Mix', 'Your mixes appear after you play a few songs.'));
  root.append(cardSection('Recommended playlists', data.playlists, 'Playlist', 'No recommended playlists right now. Try again later.'));
}

function cardSkeletons(title) {
  return h('section', { class: 'section' },
    h('div', { class: 'section-head' }, h('h2', {}, title)),
    h('div', { class: 'cards' }, Array.from({ length: 6 }, () => h('div', { class: 'card' },
      h('div', { class: 'sk sk-card' }), h('div', { class: 'sk sk-line' }), h('div', { class: 'sk sk-line short' })))));
}

function cardSection(title, mixes, kind, emptyText) {
  return h('section', { class: 'section' },
    h('div', { class: 'section-head' }, h('h2', {}, title)),
    mixes.length ? h('div', { class: 'cards' }, mixes.map((m) => card(m, kind))) : h('p', { class: 'muted-line' }, emptyText));
}

function tile(track, list, index) {
  return h('button', { type: 'button', class: 'tile', 'data-id': track.id, 'aria-label': `Play ${track.title}`, onclick: () => playList(list, index) },
    cover([track]), h('span', { class: 'tile-title' }, track.title),
    h('span', { class: 'round-play', 'aria-hidden': 'true' }, icon('play')));
}

function card(mix, kind) {
  const open = () => go({ type: 'list', kind, title: mix.title, subtitle: mix.subtitle, tracks: mix.tracks });
  return h('article', { class: 'card' },
    h('div', { class: 'card-art' }, cover(mix.tracks),
      h('button', { type: 'button', class: 'round-play', 'aria-label': `Play ${mix.title}`, onclick: () => playList(mix.tracks, 0), disabled: !mix.tracks.length }, icon('play'))),
    h('h3', { class: 'card-title' }, h('button', { type: 'button', class: 'card-open', onclick: open }, mix.title)),
    h('p', { class: 'card-sub' }, mix.subtitle));
}

/* Search */

function renderSearchStart(root) {
  root.append(h('div', { class: 'empty start' },
    h('h1', {}, 'Search YouTube'),
    h('p', {}, 'Type a song, artist or channel in the box above and press Enter.')));
}

$('#search-form').addEventListener('submit', (e) => {
  e.preventDefault();
  const q = $('#search-input').value.trim();
  if (!q) return;
  state.lastSearch = { type: 'list', kind: 'Search', title: q, load: () => api(`/search?q=${encodeURIComponent(q)}`) };
  go(state.lastSearch);
});

/* List view (search results, channel, mix, playlist) */

function openChannel(track) {
  go({ type: 'list', kind: 'Channel', title: track.channel, load: () => api(`/channels/${encodeURIComponent(track.channel_id)}/tracks`) });
}

function openPlaylist(p) {
  go({ type: 'list', kind: 'Playlist', playlistId: p.id, title: p.name, tracks: p.tracks });
}

const KIND_LABEL = { Search: 'Search results', Channel: 'Channel', Mix: 'Mix', Playlist: 'Playlist' };

function renderList(root, view) {
  const tracks = view.tracks;
  const meta = tracks ? (tracks.length ? `${songs(tracks.length)} · ${length(tracks)}` : songs(0)) : 'Loading';
  const head = h('header', { class: 'list-head' },
    tracks ? cover(tracks, view.kind === 'Playlist' ? view.title : null) : h('div', { class: 'cover sk' }),
    h('div', { class: 'list-info' },
      h('p', { class: 'list-type' }, KIND_LABEL[view.kind]),
      h('h1', { class: 'list-title', title: view.title }, view.title),
      view.subtitle && h('p', { class: 'list-sub' }, view.subtitle),
      h('p', { class: 'list-meta' }, meta)));
  root.append(head);
  applyTint(view);

  if (view.error) {
    root.append(errorBox(view.kind === 'Search' ? 'Search failed' : "Couldn't load these songs", view.error, view.load && (() => runLoad(view))));
    return;
  }
  if (!tracks) {
    root.append(h('div', { class: 'list-actions' }),
      h('p', { class: 'sr-only', role: 'status' }, view.kind === 'Search' ? 'Searching' : 'Loading songs'),
      h('div', { class: 'sk-rows' }, Array.from({ length: 8 }, () => h('div', { class: 'sk-row' },
        h('div', { class: 'sk sk-thumb' }), h('div', { class: 'sk-col' }, h('div', { class: 'sk sk-line' }), h('div', { class: 'sk sk-line short' }))))));
    return;
  }
  if (!tracks.length) {
    const text = {
      Search: `No results for "${view.title}". Try different words.`,
      Channel: 'This channel has no videos to play.',
      Playlist: 'This playlist is empty. Add songs with the More options button on any song.',
      Mix: 'This mix has no songs.',
    }[view.kind];
    root.append(h('div', { class: 'list-actions' }), h('div', { class: 'empty' }, h('p', {}, text)));
    return;
  }
  root.append(
    h('div', { class: 'list-actions' },
      h('button', { type: 'button', class: 'big-play', 'aria-label': `Play ${view.title}`, onclick: () => playList(tracks, 0) }, icon('play'))),
    trackTable(view));
}

function trackTable(view) {
  return h('table', { class: 'tracks' },
    h('thead', {}, h('tr', {},
      h('th', { class: 'num', scope: 'col' }, '#'),
      h('th', { scope: 'col' }, 'Title'),
      h('th', { class: 'ch', scope: 'col' }, 'Channel'),
      h('th', { class: 'dur', scope: 'col' }, h('span', { class: 'sr-only' }, 'Duration'), h('span', { class: 'dur-head' }, icon('clock'))))),
    h('tbody', {}, view.tracks.map((t, i) => trackRow(view, t, i))));
}

function trackRow(view, track, index) {
  const play = () => playList(view.tracks, index);
  const more = h('button', {
    type: 'button', class: 'icon-btn row-more', 'aria-label': `More options for ${track.title}`, 'aria-haspopup': 'menu', 'aria-expanded': 'false',
    onclick: (e) => { e.stopPropagation(); trackMenu(more, view, track, index); },
  }, icon('more'));
  const row = h('tr', { class: 'row', tabindex: '0', 'data-id': track.id },
    h('td', { class: 'num' }, h('span', { class: 'num-cell' },
      h('span', { class: 'idx' }, String(index + 1)),
      h('span', { class: 'eq', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')),
      h('button', { type: 'button', class: 'row-play', tabindex: '-1', 'aria-label': `Play ${track.title}`, onclick: (e) => { e.stopPropagation(); play(); } }, icon('play')))),
    h('td', {}, h('div', { class: 'title-cell' }, img(track.id),
      h('div', { class: 'tt' }, h('span', { class: 'tt-title', title: track.title }, track.title), h('span', { class: 'tt-sub' }, track.channel)))),
    h('td', { class: 'ch' }, h('button', { type: 'button', class: 'ch-link', tabindex: '-1', onclick: (e) => { e.stopPropagation(); openChannel(track); } }, track.channel)),
    h('td', { class: 'dur' }, h('span', { class: 'dur-cell' }, clock(track.duration), more)));
  row.addEventListener('click', () => {
    document.querySelectorAll('tr.row.selected').forEach((r) => r.classList.remove('selected'));
    row.classList.add('selected');
  });
  row.addEventListener('dblclick', play);
  row.addEventListener('keydown', (e) => {
    if (e.target !== row) return;
    if (e.key === 'Enter') play();
    else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      (e.key === 'ArrowDown' ? row.nextElementSibling : row.previousElementSibling)?.focus();
    } else if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      e.preventDefault();
      trackMenu(more, view, track, index);
    }
  });
  row.addEventListener('contextmenu', (e) => { e.preventDefault(); trackMenu(more, view, track, index, e); });
  return row;
}

function trackMenu(trigger, view, track, index, pointer) {
  const items = [h('p', { class: 'menu-label', role: 'presentation' }, 'Add to playlist')];
  if (state.playlists?.length) {
    for (const p of state.playlists) items.push(menuItem(p.name, 'plus', () => addToPlaylist(p, track)));
  } else {
    items.push(h('p', { class: 'menu-note', role: 'presentation' }, 'No playlists yet. Create one with + in Your Library.'));
  }
  items.push(h('div', { class: 'menu-sep', role: 'separator' }), menuItem('Go to channel', 'person', () => openChannel(track)));
  if (view.kind === 'Playlist') items.push(menuItem('Remove from this playlist', 'minus', () => removeFromPlaylist(view, index), 'danger'));
  openMenu(trigger, items, pointer);
}

/* Playlists */

async function loadPlaylists() {
  try {
    const list = await api('/playlists');
    state.playlists = await Promise.all(list.map(async (p) => ({ ...p, tracks: await api(`/playlists/${p.id}/tracks`) })));
    state.playlistsError = null;
  } catch (e) {
    state.playlistsError = e.message;
  }
  renderPlaylists();
}

async function refreshPlaylist(p) {
  p.tracks = await api(`/playlists/${p.id}/tracks`);
  renderPlaylists();
  if (state.view.playlistId === p.id) {
    state.view.tracks = p.tracks;
    render();
  }
}

async function addToPlaylist(p, track) {
  try {
    await api(`/playlists/${p.id}/tracks`, { method: 'POST', body: track });
    toast(`Added to ${p.name}`);
    await refreshPlaylist(p);
  } catch (e) {
    toast(`Couldn't add to ${p.name}: ${e.message}`, 'error');
  }
}

async function removeFromPlaylist(view, index) {
  const p = state.playlists.find((x) => x.id === view.playlistId);
  try {
    await api(`/playlists/${p.id}/tracks/${index}`, { method: 'DELETE' });
    toast(`Removed from ${p.name}`);
    await refreshPlaylist(p);
    const rows = document.querySelectorAll('tr.row');
    (rows[Math.min(index, rows.length - 1)] || $('#nav-home')).focus();
  } catch (e) {
    toast(`Couldn't remove the song: ${e.message}`, 'error');
  }
}

function renderPlaylists() {
  const list = $('#playlists');
  if (list.querySelector('.pl-rename')) return;
  if (state.playlistsError && !state.playlists) {
    list.replaceChildren(h('li', { class: 'lib-empty' }, h('strong', {}, "Couldn't load playlists"), state.playlistsError,
      h('button', { type: 'button', class: 'btn-ghost lib-retry', onclick: loadPlaylists }, 'Try again')));
    return;
  }
  if (!state.playlists) {
    list.replaceChildren(...Array.from({ length: 3 }, () => h('li', { class: 'sk-row lib-sk', 'aria-hidden': 'true' }, h('div', { class: 'sk sk-thumb' }), h('div', { class: 'sk sk-line sk-col' }))));
    return;
  }
  if (!state.playlists.length) {
    list.replaceChildren(h('li', { class: 'lib-empty' }, h('strong', {}, 'Create your first playlist'), 'Press + above, name it, then add songs from any list.'));
    return;
  }
  list.replaceChildren(...state.playlists.map(playlistRow));
}

function playlistRow(p) {
  const active = state.view?.playlistId === p.id;
  const more = h('button', {
    type: 'button', class: 'icon-btn pl-more', 'aria-label': `Options for ${p.name}`, 'aria-haspopup': 'menu', 'aria-expanded': 'false',
    onclick: () => playlistMenu(more, p),
  }, icon('more'));
  const row = h('li', { class: `pl-row${active ? ' active' : ''}` },
    h('button', { type: 'button', class: 'pl-open', 'aria-label': p.name, title: p.name, 'aria-current': active ? 'page' : null, onclick: () => openPlaylist(p) },
      cover(p.tracks, p.name),
      h('span', { class: 'pl-text', 'aria-hidden': 'true' }, h('span', { class: 'pl-name' }, p.name), h('span', { class: 'pl-meta' }, `Playlist · ${songs(p.tracks.length)}`))),
    more);
  row.addEventListener('contextmenu', (e) => { e.preventDefault(); playlistMenu(more, p, e); });
  return row;
}

function playlistMenu(trigger, p, pointer) {
  openMenu(trigger, [
    menuItem('Rename', 'edit', () => startRename(p)),
    menuItem('Delete', 'trash', () => deletePlaylist(p), 'danger'),
  ], pointer);
}

function startRename(p) {
  const row = [...$('#playlists').children].find((li) => li.querySelector('.pl-open')?.getAttribute('aria-label') === p.name);
  if (!row) return;
  const input = h('input', { class: 'pl-rename', value: p.name, maxlength: '100', 'aria-label': `New name for ${p.name}` });
  let done = false;
  const finish = async (save) => {
    if (done) return;
    done = true;
    const name = input.value.trim();
    input.remove();
    if (save && name && name !== p.name) {
      try {
        await api(`/playlists/${p.id}`, { method: 'PUT', body: { name } });
        p.name = name;
        if (state.view.playlistId === p.id) state.view.title = name;
      } catch (e) {
        toast(`Couldn't rename the playlist: ${e.message}`, 'error');
      }
    }
    render();
    $('#playlists .pl-open[aria-current]')?.focus();
  };
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') finish(true);
    else if (e.key === 'Escape') finish(false);
  });
  input.addEventListener('blur', () => finish(false));
  row.replaceChildren(input);
  input.focus();
  input.select();
}

async function deletePlaylist(p) {
  const ok = await confirmDialog('Delete playlist?', `"${p.name}" and its ${songs(p.tracks.length)} will be removed from your library.`, 'Delete');
  if (!ok) return;
  try {
    await api(`/playlists/${p.id}`, { method: 'DELETE' });
    state.playlists = state.playlists.filter((x) => x.id !== p.id);
    toast(`Deleted ${p.name}`);
    if (state.view.playlistId === p.id) go({ type: 'home' });
    else renderPlaylists();
  } catch (e) {
    toast(`Couldn't delete the playlist: ${e.message}`, 'error');
  }
}

const createForm = $('#create-form');
const createInput = $('#create-name');

$('#new-playlist').addEventListener('click', () => {
  createForm.hidden = !createForm.hidden;
  if (!createForm.hidden) {
    createInput.value = '';
    createInput.focus();
  }
});
createInput.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    createForm.hidden = true;
    $('#new-playlist').focus();
  }
});
createInput.addEventListener('blur', () => {
  if (!createInput.disabled) createForm.hidden = true;
});
createForm.addEventListener('submit', async (e) => {
  e.preventDefault();
  const name = createInput.value.trim();
  if (!name) return;
  createInput.disabled = true;
  try {
    const p = await api('/playlists', { method: 'POST', body: { name } });
    const created = { ...p, tracks: [] };
    state.playlists = [...(state.playlists || []), created];
    createForm.hidden = true;
    openPlaylist(created);
  } catch (err) {
    toast(`Couldn't create the playlist: ${err.message}`, 'error');
  }
  createInput.disabled = false;
});

/* Player */

const audio = new Audio();
audio.preload = 'auto';

const player = { queue: [], order: [], pos: -1, shuffle: false, repeat: 'off', failures: 0, reported: false, seeking: false };
const current = () => player.queue[player.order[player.pos]];

function shuffled(items) {
  const a = items.slice();
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

function setOrder(first) {
  const all = player.queue.map((_, i) => i);
  if (player.shuffle) {
    player.order = [first, ...shuffled(all.filter((i) => i !== first))];
    player.pos = 0;
  } else {
    player.order = all;
    player.pos = first;
  }
}

function playList(tracks, start) {
  if (!tracks.length) return;
  player.queue = tracks.slice();
  setOrder(start);
  startCurrent();
}

function startCurrent() {
  const t = current();
  if (!t) return;
  player.reported = false;
  audio.src = `${server()}/tracks/${encodeURIComponent(t.id)}/stream`;
  setLoading(true);
  audio.play().catch((e) => {
    // Media errors arrive through the 'error' event; only an autoplay refusal needs handling here.
    if (e.name === 'NotAllowedError') setLoading(false);
  });
  renderNow();
  renderQueue();
  markPlaying();
  updateMediaSession(t);
}

// mode: 'ended' honours repeat-one, 'skip' stops at the end of the queue, 'user' is a button press.
function next(mode = 'user') {
  if (!current()) return;
  if (mode === 'ended' && player.repeat === 'one') {
    audio.currentTime = 0;
    audio.play();
    return;
  }
  if (player.pos + 1 < player.order.length) player.pos += 1;
  else if (player.repeat !== 'off') player.pos = 0;
  else {
    if (mode !== 'user') setLoading(false);
    return;
  }
  startCurrent();
}

function prev() {
  if (!current()) return;
  if (audio.currentTime > 3 || player.pos === 0) {
    audio.currentTime = 0;
    return;
  }
  player.pos -= 1;
  startCurrent();
}

function togglePlay() {
  if (!current()) return;
  if (audio.error) startCurrent();
  else if (audio.paused) audio.play();
  else audio.pause();
}

function setLoading(on) {
  $('#play').classList.toggle('loading', on);
  updatePlayButton();
}

function updatePlayButton() {
  const btn = $('#play');
  const loading = btn.classList.contains('loading');
  btn.disabled = !current();
  setIcon(btn.firstElementChild, loading ? 'loading' : audio.paused ? 'play' : 'pause');
  btn.setAttribute('aria-label', loading ? 'Loading' : audio.paused ? 'Play' : 'Pause');
  for (const id of ['prev', 'next', 'seek']) $(`#${id}`).disabled = !current();
}

function markPlaying() {
  const id = current()?.id;
  const live = id && !audio.paused;
  document.querySelectorAll('[data-id]').forEach((el) => {
    const on = el.dataset.id === id;
    el.classList.toggle('playing', on);
    el.classList.toggle('playing-now', on && live);
    if (el.tagName === 'TR') el.toggleAttribute('aria-current', on);
  });
}

function renderNow() {
  const t = current();
  const now = $('#now');
  if (!t) {
    now.replaceChildren(h('p', { class: 'now-idle' }, 'Pick a song to start listening.'));
    return;
  }
  now.replaceChildren(img(t.id, true),
    h('div', { class: 'now-text' },
      h('span', { class: 'now-title', title: t.title }, t.title),
      h('button', { type: 'button', class: 'now-ch', onclick: () => openChannel(t) }, t.channel)));
}

function duration() {
  return Number.isFinite(audio.duration) && audio.duration > 0 ? audio.duration : current()?.duration || 0;
}

function fill(slider) {
  const span = slider.max - slider.min;
  slider.style.setProperty('--p', `${span > 0 ? ((slider.value - slider.min) / span) * 100 : 0}%`);
}

function updateProgress() {
  const seek = $('#seek');
  const total = duration();
  seek.max = String(Math.floor(total));
  if (!player.seeking) seek.value = String(Math.floor(audio.currentTime));
  $('#elapsed').textContent = clock(player.seeking ? Number(seek.value) : audio.currentTime);
  $('#total').textContent = clock(total);
  seek.setAttribute('aria-valuetext', `${clock(seek.value)} of ${clock(total)}`);
  fill(seek);
}

audio.addEventListener('playing', () => {
  setLoading(false);
  player.failures = 0;
  const t = current();
  if (t && !player.reported) {
    player.reported = true;
    // History only feeds Home recommendations; a failed write must not interrupt playback.
    api('/history', { method: 'POST', body: t }).catch(() => {});
  }
});
audio.addEventListener('waiting', () => setLoading(true));
for (const ev of ['play', 'pause']) audio.addEventListener(ev, () => { updatePlayButton(); markPlaying(); });
for (const ev of ['timeupdate', 'durationchange', 'loadedmetadata']) audio.addEventListener(ev, updateProgress);
audio.addEventListener('ended', () => next('ended'));
audio.addEventListener('error', () => {
  const t = current();
  if (!t || !audio.error) return;
  player.failures += 1;
  if (player.failures >= 3) {
    setLoading(false);
    toast(`Couldn't play "${t.title}". Stopped after 3 songs failed in a row; check that the server is running.`, 'error');
    return;
  }
  toast(`Couldn't play "${t.title}". Skipping to the next song.`, 'error');
  next('skip');
});

$('#play').addEventListener('click', togglePlay);
$('#next').addEventListener('click', () => next('user'));
$('#prev').addEventListener('click', prev);

$('#shuffle').addEventListener('click', () => {
  player.shuffle = !player.shuffle;
  $('#shuffle').setAttribute('aria-pressed', String(player.shuffle));
  if (current()) setOrder(player.order[player.pos]);
  renderQueue();
});

const REPEAT_NEXT = { off: 'all', all: 'one', one: 'off' };
$('#repeat').addEventListener('click', () => {
  player.repeat = REPEAT_NEXT[player.repeat];
  const btn = $('#repeat');
  btn.setAttribute('aria-label', `Repeat: ${player.repeat}`);
  btn.title = { off: 'Repeat is off', all: 'Repeating the queue', one: 'Repeating this song' }[player.repeat];
  btn.classList.toggle('on', player.repeat !== 'off');
  btn.querySelector('.badge')?.remove();
  if (player.repeat === 'one') btn.append(h('span', { class: 'badge', 'aria-hidden': 'true' }, '1'));
  renderQueue();
});

const seek = $('#seek');
seek.addEventListener('input', () => {
  player.seeking = true;
  updateProgress();
});
seek.addEventListener('change', () => {
  audio.currentTime = Number(seek.value);
  player.seeking = false;
  updateProgress();
});

const volume = $('#volume');
let lastVolume = Number(localStorage.getItem('volume') ?? 1) || 1;

function setVolume(v) {
  audio.volume = v;
  volume.value = String(v);
  localStorage.setItem('volume', String(v));
  fill(volume);
  const silent = v === 0;
  setIcon($('#mute').firstElementChild, silent ? 'muted' : 'volume');
  $('#mute').setAttribute('aria-label', silent ? 'Unmute' : 'Mute');
}

volume.addEventListener('input', () => {
  const v = Number(volume.value);
  if (v > 0) lastVolume = v;
  setVolume(v);
});
$('#mute').addEventListener('click', () => setVolume(audio.volume > 0 ? 0 : lastVolume));

/* Queue panel */

function renderQueue() {
  if ($('#queue').hidden) return;
  const body = $('#queue-body');
  if (!current()) {
    body.replaceChildren(h('p', { class: 'q-empty' }, 'The queue is empty. Play a song or a list to fill it.'));
    return;
  }
  const upcoming = player.order.slice(player.pos + 1).map((_, k) => queueItem(player.pos + 1 + k));
  const endNote = player.repeat === 'off' ? 'Nothing after this song.' : 'The queue starts over after this song.';
  body.replaceChildren(
    h('h3', {}, 'Now playing'), queueItem(player.pos),
    h('h3', {}, 'Next up'), ...(upcoming.length ? upcoming : [h('p', { class: 'q-empty' }, endNote)]));
}

function queueItem(pos) {
  const t = player.queue[player.order[pos]];
  const isCurrent = pos === player.pos;
  return h('button', {
    type: 'button', class: `q-item${isCurrent ? ' current' : ''}`, 'aria-current': isCurrent ? 'true' : null,
    'aria-label': `${isCurrent ? 'Now playing' : 'Play'} ${t.title} by ${t.channel}`,
    onclick: () => { if (!isCurrent) { player.pos = pos; startCurrent(); } },
  }, img(t.id), h('span', { class: 'tt' }, h('span', { class: 'tt-title' }, t.title), h('span', { class: 'tt-sub' }, t.channel)));
}

function setQueueOpen(open) {
  $('#queue').hidden = !open;
  $('#app').classList.toggle('queue-open', open);
  $('#queue-btn').setAttribute('aria-pressed', String(open));
  renderQueue();
}

$('#queue-btn').addEventListener('click', () => setQueueOpen($('#queue').hidden));
$('#close-queue').addEventListener('click', () => {
  setQueueOpen(false);
  $('#queue-btn').focus();
});

/* Keyboard and media keys */

document.addEventListener('keydown', (e) => {
  if (e.code !== 'Space' || e.repeat || e.ctrlKey || e.altKey || e.metaKey) return;
  if (e.target.closest('input, textarea, select, button, [contenteditable], dialog, #menu')) return;
  e.preventDefault();
  togglePlay();
});

function updateMediaSession(t) {
  if (!('mediaSession' in navigator)) return;
  navigator.mediaSession.metadata = new MediaMetadata({
    title: t.title,
    artist: t.channel,
    album: 'tunebox',
    artwork: [
      { src: thumb(t.id), sizes: '320x180', type: 'image/jpeg' },
      { src: `https://i.ytimg.com/vi/${t.id}/hqdefault.jpg`, sizes: '480x360', type: 'image/jpeg' },
    ],
  });
}

if ('mediaSession' in navigator) {
  const handlers = {
    play: () => audio.play(),
    pause: () => audio.pause(),
    previoustrack: prev,
    nexttrack: () => next('user'),
    seekto: (d) => { audio.currentTime = d.seekTime; },
  };
  for (const [action, fn] of Object.entries(handlers)) navigator.mediaSession.setActionHandler(action, fn);
}

/* Start */

document.querySelectorAll('[data-icon]').forEach((el) => setIcon(el, el.dataset.icon));
$('#nav-home').addEventListener('click', () => go({ type: 'home' }));
$('#nav-search').addEventListener('click', () => {
  go(state.lastSearch || { type: 'search' });
  $('#search-input').focus();
});

setVolume(Number(localStorage.getItem('volume') ?? 1));
renderNow();
updatePlayButton();
updateProgress();
loadPlaylists();
go({ type: 'home' });
