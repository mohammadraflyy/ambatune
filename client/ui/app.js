import { t as tx, has as hasString, lang } from './i18n.js';
import './updater.js';
import { setCloseToTray } from './tray.js';
import { createLikes } from './likes.js';
import { resumeOn, saveSession, loadSession } from './persist.js';
import { initShortcuts } from './shortcuts.js';
import { initMiniPlayer } from './miniplayer.js';
import { initSearchHistory } from './search.js';
import { initPlaylistImport } from './importer.js';
import { createHidden } from './hidden.js';
import { createDownloads } from './downloads.js';
import { createAudioFx, renderFxSettings, loadFx, fxActive } from './audiofx.js';
import { createSleepTimer } from './sleep.js';
import { initPlaylistEditor } from './playlistedit.js';
import { exportPlaylist, playlistAsText, parsePlaylistFile } from './share.js';
import { initSettingsPage } from './settings.js';
import { LOOK_DEFAULTS, SECTION_KEYS, loadLook, saveLook, applyLook, applyAccent, applyBackground, saveBackgroundImage, reblurBackgroundImage, clearBackgroundImage, contrast } from './appearance.js';

const $ = (sel, root = document) => root.querySelector(sel);

const ICONS = {
  brand: '<rect x="5" y="7" width="3.6" height="9" rx="1.8"/><rect x="10.2" y="3.5" width="3.6" height="12.5" rx="1.8"/><rect x="15.4" y="6" width="3.6" height="10" rx="1.8"/><rect x="3.5" y="18" width="17" height="2.2" rx="1.1"/>',
  home: '<path d="M12 2.8 3 9.6V21h6.5v-6.2h5V21H21V9.6z"/>',
  'home-outline': '<path d="M12 4 4.5 9.7V20h5v-6.2h5V20h5V9.7z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/>',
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
  back: '<path d="M15.5 4 7.5 12l8 8" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>',
  forward: '<path d="m8.5 4 8 8-8 8" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>',
  'win-min': '<path d="M2 12h20" stroke="currentColor" stroke-width="1.6"/>',
  'win-max': '<rect x="3" y="3" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.6"/>',
  'win-restore': '<path d="M7 7V3h14v14h-4" fill="none" stroke="currentColor" stroke-width="1.6"/><rect x="3" y="7" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.6"/>',
  'win-close': '<path d="m3 3 18 18M21 3 3 21" stroke="currentColor" stroke-width="1.6"/>',
  heart: '<path d="M12 20.5s-7.5-4.6-7.5-10.3A4.2 4.2 0 0 1 12 7.6a4.2 4.2 0 0 1 7.5 2.6c0 5.7-7.5 10.3-7.5 10.3z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/>',
  'heart-filled': '<path d="M12 20.5s-7.5-4.6-7.5-10.3A4.2 4.2 0 0 1 12 7.6a4.2 4.2 0 0 1 7.5 2.6c0 5.7-7.5 10.3-7.5 10.3z"/>',
  grip: '<circle cx="9" cy="6" r="1.6"/><circle cx="15" cy="6" r="1.6"/><circle cx="9" cy="12" r="1.6"/><circle cx="15" cy="12" r="1.6"/><circle cx="9" cy="18" r="1.6"/><circle cx="15" cy="18" r="1.6"/>',
  moon: '<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5z"/>',
  keyboard: '<path d="M3 6h18v12H3z" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round"/><path d="M6 9h2v2H6zm4 0h2v2h-2zm4 0h2v2h-2zm-8 4h12v2H6z"/>',
  download: '<path d="M12 4v11m-4.5-4.5L12 15l4.5-4.5M5 20h14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>',
  hide: '<path d="M3 3l18 18M10.6 6.1A9.8 9.8 0 0 1 12 6c5 0 9 6 9 6a16 16 0 0 1-3.1 3.6M6.2 7.6A16.3 16.3 0 0 0 3 12s4 6 9 6c1.4 0 2.7-.4 3.9-1" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
  sliders: '<path d="M4 7h10M18 7h2M4 17h4M12 17h8" stroke="currentColor" stroke-width="2" stroke-linecap="round"/><circle cx="16" cy="7" r="2.5" fill="none" stroke="currentColor" stroke-width="2"/><circle cx="10" cy="17" r="2.5" fill="none" stroke="currentColor" stroke-width="2"/>',
  chart: '<path d="M4 20V10h3.5v10zm6.25 0V4h3.5v16zm6.25 0v-7H20v7z"/>',
  mini: '<rect x="3" y="5" width="18" height="14" rx="1.5" fill="none" stroke="currentColor" stroke-width="2"/><rect x="11.5" y="11.5" width="7" height="5" rx="1"/>',
  'mini-exit': '<rect x="3" y="5" width="18" height="14" rx="1.5" fill="none" stroke="currentColor" stroke-width="2"/><path d="M9 9h6v6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>',
  mic: '<path d="M12 2.5a3.5 3.5 0 0 1 3.5 3.5v5a3.5 3.5 0 0 1-7 0V6A3.5 3.5 0 0 1 12 2.5z"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21m-3.5 0h7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>',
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
// The desktop app moves its server off 7878 when another program holds that port or the server
// restarts, so the default comes from the app; an address saved in Settings still wins.
let defaultServer = 'http://127.0.0.1:7878';
const server = () => (localStorage.getItem('server') || defaultServer).replace(/\/+$/, '');
if (localStorage.getItem('server') === defaultServer) localStorage.removeItem('server');
if (window.__TAURI__) {
  defaultServer = await window.__TAURI__.core.invoke('server_url');
  window.__TAURI__.event.listen('server-url', (e) => { defaultServer = e.payload; });
}

async function api(path, { method = 'GET', body } = {}) {
  let res;
  try {
    res = await fetch(server() + path, {
      method,
      headers: body ? { 'Content-Type': 'application/json' } : undefined,
      body: body && JSON.stringify(body),
    });
  } catch {
    throw new Error(tx('serverUnreachable', { url: server() }));
  }
  if (!res.ok) {
    const data = await res.json().catch(() => null);
    throw Object.assign(new Error(data?.error || tx('serverReplied', { status: res.status })), { status: res.status });
  }
  // 202 and 204 replies may have no body at all.
  const text = await res.text();
  return text ? JSON.parse(text) : null;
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
  if (hours) return tx('lengthHM', { h: hours, m: mins });
  return mins ? tx('lengthM', { m: mins }) : tx('lengthS', { s });
}

const songs = (n) => tx('songs', { n });

function greeting() {
  const hour = new Date().getHours();
  // Indonesian splits the day into pagi, siang, sore and malam.
  if (lang() === 'id') return tx(hour < 11 ? 'morning' : hour < 15 ? 'midday' : hour < 18 ? 'afternoon' : 'evening');
  return tx(hour < 12 ? 'morning' : hour < 18 ? 'afternoon' : 'evening');
}

/* Thumbnails and covers */

// mqdefault is 16:9 without the letterbox bars hqdefault has, so a square object-fit crop stays clean.
const thumb = (id) => `https://i.ytimg.com/vi/${id}/mqdefault.jpg`;

// "TULUS - Monokrom (Official Music Video)" -> { song: "Monokrom", artist: "TULUS" }, so Discord
// shows a clean title and artist instead of the raw upload name.
function songInfo(t) {
  const strip = (s) => s
    .replace(/\s*[([{][^)\]}]*[)\]}]/g, '')
    .replace(/\s*\|.*$/, '')
    .replace(/\s*\b(official\s+)?(music\s+video|lyric\s+video|video\s+lirik|lyrics?|lirik|audio|mv|hd)\s*$/i, '')
    .trim();
  const [left, right] = t.title.split(/\s+[-–—]\s+/, 2);
  const key = (x) => x.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
  // "Song - Artist" uploads: the channel names the right-hand side.
  if (right && key(t.channel) && key(strip(right)).includes(key(t.channel))) {
    return { song: strip(left), artist: strip(right) };
  }
  if (right && strip(right)) return { song: strip(right), artist: strip(left) || t.channel };
  return { song: strip(t.title) || t.title, artist: t.channel.replace(/\s*-\s*Topic$|VEVO$/i, '').trim() };
}

// Catalogue metadata per video id: { song, artist, album, artwork }, or null when there was no confident match.
const metaFound = new Map();
const metaRequests = new Map();

function fetchMeta(t) {
  if (!metaRequests.has(t.id)) {
    const q = new URLSearchParams({ title: t.title, channel: t.channel, duration: String(t.duration) });
    metaRequests.set(t.id, api(`/tracks/${encodeURIComponent(t.id)}/meta?${q}`).then(
      (meta) => { metaFound.set(t.id, meta); return meta; },
      (e) => {
        // A miss is final for this session; a network or server error may succeed on the next play.
        if (e.status === 404) metaFound.set(t.id, null);
        else metaRequests.delete(t.id);
        return null;
      },
    ));
  }
  return metaRequests.get(t.id);
}

// Song identity for Discord and the OS media overlay: catalogue data when matched, the title heuristic otherwise.
function songMeta(t) {
  return metaFound.get(t.id) || { ...songInfo(t), album: null, artwork: null };
}

// Asks the server to resolve a stream ahead of a likely click; purely an optimisation, so failures are ignored.
const prepared = new Set();
function prepare(t) {
  if (!t || prepared.has(t.id)) return;
  prepared.add(t.id);
  api(`/tracks/${encodeURIComponent(t.id)}/prepare?quality=${quality()}`, { method: 'POST' }).catch(() => {});
}

// A short dwell filters out rows that merely pass under the pointer while scrolling.
function prepareOnHover(el, t) {
  let timer = 0;
  el.addEventListener('mouseenter', () => { timer = setTimeout(() => prepare(t), 150); });
  el.addEventListener('mouseleave', () => clearTimeout(timer));
}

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

// action: optional { label, run } shown as a button, e.g. "View" after creating a playlist.
function toast(message, kind = 'info', action = null) {
  const box = $('#toasts');
  const el = h('div', { class: `toast ${kind}`, role: kind === 'error' ? 'alert' : 'status' }, h('span', {}, message));
  const remove = () => el.remove();
  if (action) el.append(h('button', { type: 'button', class: 'toast-action', onclick: () => { remove(); action.run(); } }, action.label));
  el.append(h('button', { type: 'button', class: 'icon-btn', 'aria-label': tx('dismiss'), onclick: remove }, icon('close')));
  box.append(el);
  while (box.children.length > 3) box.firstElementChild.remove();
  setTimeout(remove, 6000);
}

const likes = createLikes({ api, tx, toast });

/* Menu */

let menuTrigger = null;
let submenuParent = null;
const submenu = h('div', { class: 'menu', id: 'submenu', role: 'menu', hidden: true });
document.body.append(submenu);

function menuItem(label, iconName, onSelect, cls = '') {
  return h('button', {
    type: 'button', role: 'menuitem', class: `menu-item ${cls}`, tabindex: '-1',
    onclick: () => { closeMenu(true); onSelect(); },
  }, icon(iconName), label);
}

// An item that opens a nested menu: on hover, click, Enter or ArrowRight. buildItems runs on every open.
function submenuItem(label, iconName, buildItems) {
  const item = h('button', {
    type: 'button', role: 'menuitem', class: 'menu-item has-sub', tabindex: '-1', 'aria-haspopup': 'menu', 'aria-expanded': 'false',
    onclick: () => openSubmenu(item, buildItems()),
  }, icon(iconName), h('span', { class: 'menu-text' }, label), icon('forward'));
  item.addEventListener('mouseenter', () => { if (submenuParent !== item) openSubmenu(item, buildItems(), false); });
  return item;
}

// Places a menu at (x, y), flipping left or up when it would leave the window. Inputs are on-screen
// coordinates; with the interface scaled (zoom on <html>) they are converted back to CSS pixels.
function placeMenu(menu, x, y, flipX, flipY) {
  const z = look.uiScale / 100;
  const [vw, vh] = [innerWidth / z, innerHeight / z];
  let left = x / z;
  let top = y / z;
  if (left + menu.offsetWidth > vw - 8) left = flipX / z - menu.offsetWidth;
  if (top + menu.offsetHeight > vh - 8) top = flipY / z - menu.offsetHeight;
  menu.style.left = `${Math.max(8, left)}px`;
  menu.style.top = `${Math.max(8, top)}px`;
}

function openMenu(trigger, items, pointer) {
  closeMenu();
  const menu = $('#menu');
  menu.replaceChildren(...items);
  menu.hidden = false;
  menuTrigger = trigger;
  trigger.setAttribute('aria-expanded', 'true');
  const rect = trigger.getBoundingClientRect();
  if (pointer) placeMenu(menu, pointer.clientX, pointer.clientY, pointer.clientX, pointer.clientY);
  else placeMenu(menu, rect.right - menu.offsetWidth, rect.bottom + 4, rect.right, rect.top - 4);
  for (const item of menu.querySelectorAll('[role="menuitem"]:not(.has-sub)')) {
    item.addEventListener('mouseenter', () => closeSubmenu(false));
  }
  menu.querySelector('[role="menuitem"]')?.focus();
}

function openSubmenu(parent, items, focusFirst = true) {
  closeSubmenu(false);
  submenu.replaceChildren(...items);
  submenu.hidden = false;
  submenuParent = parent;
  parent.setAttribute('aria-expanded', 'true');
  const rect = parent.getBoundingClientRect();
  placeMenu(submenu, rect.right + 4, rect.top - 4, rect.left - 4, rect.bottom + 4);
  if (focusFirst) submenu.querySelector('input, [role="menuitem"]')?.focus();
}

function closeSubmenu(focusParent) {
  if (submenu.hidden) return;
  submenu.hidden = true;
  submenuParent?.setAttribute('aria-expanded', 'false');
  if (focusParent) submenuParent?.focus();
  submenuParent = null;
}

function closeMenu(restoreFocus = false) {
  closeSubmenu(false);
  const menu = $('#menu');
  if (menu.hidden) return;
  menu.hidden = true;
  menuTrigger?.setAttribute('aria-expanded', 'false');
  if (restoreFocus && menuTrigger?.isConnected) menuTrigger.focus();
  menuTrigger = null;
}

for (const menu of [$('#menu'), submenu]) {
  menu.addEventListener('keydown', (e) => {
    const inSub = menu === submenu;
    const items = [...menu.querySelectorAll('[role="menuitem"]')].filter((el) => !el.hidden);
    const at = items.indexOf(document.activeElement);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const step = e.key === 'ArrowDown' ? 1 : -1;
      items[at < 0 ? (step > 0 ? 0 : items.length - 1) : (at + step + items.length) % items.length]?.focus();
    } else if (e.key === 'ArrowRight' && document.activeElement?.classList.contains('has-sub')) {
      e.preventDefault();
      document.activeElement.click();
    } else if ((e.key === 'ArrowLeft' && e.target.tagName !== 'INPUT') || e.key === 'Escape') {
      e.preventDefault();
      if (inSub) closeSubmenu(true);
      else if (e.key === 'Escape') closeMenu(true);
    } else if (e.key === 'Tab') {
      closeMenu(true);
    }
  });
}

document.addEventListener('pointerdown', (e) => {
  if (!e.target.closest('.menu') && !e.target.closest('[aria-expanded="true"]')) closeMenu();
});
addEventListener('resize', () => closeMenu());
$('#main').addEventListener('scroll', () => {
  closeMenu();
}, { passive: true });

/* Dialogs */

function confirmDialog(title, text, okLabel, danger = true) {
  const dialog = $('#confirm');
  $('#confirm-title').textContent = title;
  $('#confirm-text').textContent = text;
  $('#confirm-ok').textContent = okLabel;
  $('#confirm-ok').className = danger ? 'btn-danger' : 'btn-primary';
  dialog.returnValue = '';
  dialog.showModal();
  return new Promise((resolve) => dialog.addEventListener('close', () => resolve(dialog.returnValue === 'ok'), { once: true }));
}

// Puts the saved values into every control on the Settings page.
function fillSettings() {
  $('#server-url').value = server();
  $('#server-error').hidden = true;
  $('#crossfade').value = String(crossfadeSeconds());
  showCrossfade();
  $('#lang').value = lang();
  $('#theme').value = document.documentElement.dataset.theme;
  $('#motion').value = localStorage.getItem('motion') || 'system';
  $('#motion-hint').hidden = !systemReducedMotion.matches;
  $('#autoplay').checked = autoplayOn();
  $('#resume').checked = resumeOn();
  $('#quality').value = quality();
  $('#auto-download').checked = autoDownloadLiked();
  $('#close-to-tray').checked = localStorage.getItem('closeToTray') !== '0';
  renderFxSettings($('#fx-settings'), { h, tx, settings: fxSettings, onChange: (next) => { fxSettings = next; applyFx(); } });
  renderHiddenSettings();
  showAbout();
  $('#discord-on').checked = discordOn();
  showDiscordStatus();
  fillLook();
}

function showCrossfade() {
  const s = Number($('#crossfade').value);
  $('#crossfade-value').textContent = s ? tx('crossfadeValue', { s }) : tx('crossfadeOff');
  $('#crossfade').setAttribute('aria-valuetext', s ? tx('crossfadeAria', { s }) : tx('crossfadeOff'));
  fill($('#crossfade'));
}
$('#crossfade').addEventListener('input', showCrossfade);
// Every setting applies as soon as it changes; only the server address is validated first.
$('#server-url').addEventListener('change', () => {
  const value = $('#server-url').value.trim();
  let url;
  try {
    url = new URL(value);
  } catch {
    url = null;
  }
  // The app's CSP and the server's CORS only allow local addresses.
  if (!url || url.protocol !== 'http:' || !['localhost', '127.0.0.1'].includes(url.hostname)) {
    $('#server-error').textContent = tx('serverError');
    $('#server-error').hidden = false;
    return;
  }
  $('#server-error').hidden = true;
  if (url.origin === server()) return;
  if (url.origin === defaultServer) localStorage.removeItem('server');
  else localStorage.setItem('server', url.origin);
  reloadServerData();
});

function reloadServerData() {
  state.home = null;
  loadPlaylists();
  likes.load();
  hidden.load();
  downloads.load();
}

const saveOnChange = (id, key, read, after) => $(id).addEventListener('change', () => {
  localStorage.setItem(key, read($(id)));
  after?.();
});
saveOnChange('#crossfade', 'crossfade', (el) => el.value);
saveOnChange('#motion', 'motion', (el) => el.value, () => applyMotion());
saveOnChange('#autoplay', 'autoplay', (el) => (el.checked ? 'on' : 'off'));
saveOnChange('#resume', 'resume', (el) => (el.checked ? 'on' : 'off'));
saveOnChange('#quality', 'quality', (el) => el.value);
saveOnChange('#auto-download', 'autoDownload', (el) => (el.checked ? 'on' : 'off'));
saveOnChange('#discord-on', 'discord', (el) => (el.checked ? 'on' : 'off'), () => syncPresence());
$('#close-to-tray').addEventListener('change', () => setCloseToTray($('#close-to-tray').checked));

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

const viewHistory = { stack: [], index: -1 };

function go(view, fromHistory = false) {
  if (!fromHistory) {
    // ponytail: unbounded within a session; trim the stack if sessions ever get very long.
    viewHistory.stack = [...viewHistory.stack.slice(0, viewHistory.index + 1), view];
    viewHistory.index = viewHistory.stack.length - 1;
  }
  $('#nav-back').disabled = viewHistory.index <= 0;
  $('#nav-forward').disabled = viewHistory.index >= viewHistory.stack.length - 1;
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
  parkSettingsPage();
  root.replaceChildren();
  $('#main').style.removeProperty('--tint');
  const navOn = { home: view.type === 'home', recent: view.kind === 'Recent', stats: view.type === 'stats' };
  for (const [name, on] of Object.entries(navOn)) {
    if (on) $(`#nav-${name}`).setAttribute('aria-current', 'page');
    else $(`#nav-${name}`).removeAttribute('aria-current');
  }
  setIcon($('#nav-home').firstElementChild, navOn.home ? 'home' : 'home-outline');
  $('#main').classList.toggle('lyrics-mode', view.type === 'lyrics');
  $('#main').classList.remove('lyrics-synced');
  $('#lyrics-btn').setAttribute('aria-pressed', String(view.type === 'lyrics'));
  if (view.type === 'home') renderHome(root);
  else if (view.type === 'search') (view.q ? renderSearchResults(root, view) : renderSearchStart(root));
  else if (view.type === 'lyrics') renderLyrics(root, view);
  else if (view.type === 'stats') renderStats(root, view);
  else if (view.type === 'settings') renderSettings(root, view);
  else renderList(root, view);
  $('#main').scrollTop = scroll;
  renderPlaylists();
  markPlaying();
}

function errorBox(title, message, retry) {
  return h('div', { class: 'error-box', role: 'alert' },
    h('h2', {}, title), h('p', {}, message),
    retry && h('button', { type: 'button', class: 'btn-ghost', onclick: retry }, tx('tryAgain')));
}

/* Home */

async function loadHome() {
  if (state.homeLoading) return;
  state.homeLoading = true;
  try {
    state.home = await api('/home');
    state.homeError = null;
  } catch (e) {
    if (state.home) toast(tx('homeRefreshError', { msg: e.message }), 'error');
    else state.homeError = e.message;
  }
  state.homeLoading = false;
  if (state.view.type === 'home') render();
}

function renderHome(root) {
  // Home takes its header colour from the accent so the two always match.
  $('#main').style.setProperty('--tint', 'color-mix(in srgb, var(--accent-dark) 40%, #000)');
  const data = state.home;
  const hero = h('section', { class: 'hero', 'aria-labelledby': 'home-title' }, h('h1', { class: 'greeting', id: 'home-title' }, greeting()));
  root.append(hero);

  if (!data && state.homeError) {
    root.append(errorBox(tx('homeError'), state.homeError, () => { state.homeError = null; go({ type: 'home' }); }));
    return;
  }
  if (!data) {
    hero.append(h('p', { class: 'sr-only', role: 'status' }, tx('loadingRecs')),
      h('div', { class: 'tiles' }, Array.from({ length: 8 }, () => h('div', { class: 'sk sk-tile' }))));
    for (const title of [tx('madeForYou'), tx('recommendedPlaylists')]) root.append(cardSkeletons(title));
    return;
  }

  const recent = data.recent.slice(0, 8);
  const visible = look.homeSections.filter(([, shown]) => shown).map(([id]) => id);
  for (const id of visible) {
    if (id === 'recent') {
      // Recently played sits inside the greeting's gradient when it comes first.
      const box = visible[0] === 'recent' ? hero : root.appendChild(h('section', { class: 'section' }));
      box.append(h('div', { class: 'section-head' }, h('h2', {}, tx('recentlyPlayed')),
        h('button', { type: 'button', class: 'show-all', onclick: openRecent }, tx('showAll'))),
      recent.length
        ? h('div', { class: 'tiles' }, recent.map((t, i) => tile(t, recent, i)))
        : h('p', { class: 'muted-line' }, tx('nothingPlayed')));
    } else if (id === 'daily' && data.daily?.length) root.append(cardSection(tx('dailyMixes'), data.daily, 'Mix', ''));
    else if (id === 'mixes') root.append(cardSection(tx('madeForYou'), data.mixes, 'Mix', tx('mixesEmpty')));
    else if (id === 'playlists') root.append(cardSection(tx('recommendedPlaylists'), data.playlists, 'Playlist', tx('playlistsEmpty')));
  }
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
  const el = h('button', { type: 'button', class: 'tile', 'data-id': track.id, 'aria-label': tx('playItem', { title: track.title }), onclick: () => playOrToggle(track.id, () => playList(list, index, tx('recentlyPlayed'), 'recent')) },
    cover([track]), h('span', { class: 'tile-title' }, track.title),
    h('span', { class: 'round-play', 'aria-hidden': 'true' }, playPauseIcons()));
  prepareOnHover(el, track);
  return el;
}

function card(mix, kind) {
  const open = () => go({ type: 'list', kind, title: mix.title, subtitle: mix.subtitle, tracks: mix.tracks });
  const key = `${kind}:${mix.title}`;
  const el = h('article', { class: 'card', 'data-context': key },
    h('div', { class: 'card-art' }, cover(mix.tracks),
      h('button', { type: 'button', class: 'round-play', 'aria-label': tx('playItem', { title: mix.title }), onclick: () => playOrToggle(player.contextKey === key, () => playList(mix.tracks, 0, mix.title, key)), disabled: !mix.tracks.length }, playPauseIcons())),
    h('h3', { class: 'card-title' }, h('button', { type: 'button', class: 'card-open', onclick: open }, mix.title)),
    h('p', { class: 'card-sub' }, mix.subtitle));
  prepareOnHover(el, mix.tracks[0]);
  return el;
}

/* Search */

function renderSearchStart(root) {
  root.append(h('div', { class: 'empty start' },
    h('h1', {}, tx('searchLabel')),
    h('p', {}, tx('searchStartText'))));
}

const SEARCH_KINDS = ['tracks', 'channels', 'playlists'];

// Songs reuse the track list view; channels and playlists have their own result grids.
function runSearch(q, kind = 'tracks') {
  const load = () => api(`/search?q=${encodeURIComponent(q)}&kind=${kind}`);
  state.lastSearch = kind === 'tracks'
    ? { type: 'list', kind: 'Search', title: q, searchKind: kind, load }
    : { type: 'search', q, title: q, searchKind: kind, load };
  go(state.lastSearch);
}

function searchChips(view) {
  return h('div', { class: 'chips', role: 'group', 'aria-label': tx('searchIn') }, SEARCH_KINDS.map((k) => h('button', {
    type: 'button', class: 'chip', 'aria-pressed': String(view.searchKind === k),
    onclick: () => { if (view.searchKind !== k) runSearch(view.title, k); },
  }, tx(`kind_${k}`))));
}

function renderSearchResults(root, view) {
  root.append(h('section', { class: 'hero search-hero' }, h('h1', { class: 'greeting' }, view.title), searchChips(view)));
  if (view.error) {
    root.append(errorBox(tx('searchFailed'), view.error, () => runLoad(view)));
    return;
  }
  if (!view.tracks) {
    root.append(h('p', { class: 'sr-only', role: 'status' }, tx('searching')),
      h('div', { class: 'cards' }, Array.from({ length: 6 }, () => h('div', { class: 'card' }, h('div', { class: 'sk sk-card' }), h('div', { class: 'sk sk-line' })))));
    return;
  }
  if (!view.tracks.length) {
    root.append(h('div', { class: 'empty' }, h('p', {}, tx('emptySearch', { q: view.title }))));
    return;
  }
  if (view.searchKind === 'channels') {
    root.append(h('div', { class: 'cards' }, view.tracks.map((c) => h('article', { class: 'card channel-card' },
      h('div', { class: 'card-art' }, c.thumbnail
        ? h('img', { class: 'avatar', src: c.thumbnail, alt: '', width: 176, height: 176, loading: 'lazy', decoding: 'async', referrerpolicy: 'no-referrer' })
        : h('div', { class: 'avatar initial' }, c.name.charAt(0).toUpperCase())),
      h('h3', { class: 'card-title' }, h('button', { type: 'button', class: 'card-open', onclick: () => openChannel({ channel: c.name, channel_id: c.id }) }, c.name)),
      h('p', { class: 'card-sub' }, tx('kindChannel'))))));
    return;
  }
  root.append(h('div', { class: 'cards' }, view.tracks.map((pl) => h('article', { class: 'card' },
    h('div', { class: 'card-art' }, h('div', { class: 'cover' }, pl.thumbnail
      ? h('img', { src: smallThumb(pl.thumbnail), alt: '', width: 320, height: 180, loading: 'lazy', decoding: 'async' })
      : h('span', { class: 'initial' }, icon('note')))),
    h('h3', { class: 'card-title' }, h('button', { type: 'button', class: 'card-open', onclick: () => openYtPlaylist(pl) }, pl.title)),
    h('p', { class: 'card-sub' }, pl.channel || '')))));
}

// Search returns large hq720 frames for playlists; the 320x180 mqdefault of the same video is enough for a card.
function smallThumb(url) {
  const id = url.match(/i\.ytimg\.com\/vi\/([\w-]{11})\//)?.[1];
  return id ? thumb(id) : url;
}

function openYtPlaylist(pl) {
  go({ type: 'list', kind: 'YtPlaylist', title: pl.title, subtitle: pl.channel, ytPlaylistId: pl.id, load: () => api(`/yt-playlists/${encodeURIComponent(pl.id)}/tracks`) });
}

async function saveYtPlaylist(view, button) {
  button.disabled = true;
  try {
    const p = await api('/playlists/import', { method: 'POST', body: { url: `https://www.youtube.com/playlist?list=${view.ytPlaylistId}` } });
    await loadPlaylists();
    toast(tx('savedPlaylist', { name: p.name }), 'info', { label: tx('view'), run: () => openPlaylistById(p.id) });
  } catch (e) {
    toast(tx('importError', { msg: e.message }), 'error');
  }
  button.disabled = false;
}

function openPlaylistById(id) {
  const p = state.playlists?.find((x) => x.id === id);
  if (p) openPlaylist(p);
}

const searchHistory = initSearchHistory({ h, tx, icon, form: $('#search-form'), input: $('#search-input'), onPick: (q) => runSearch(q) });

$('#search-form').addEventListener('submit', (e) => {
  e.preventDefault();
  const q = $('#search-input').value.trim();
  if (!q) return;
  searchHistory.add(q);
  runSearch(q);
});

/* List view (search results, channel, mix, playlist) */

function openChannel(track) {
  go({ type: 'list', kind: 'Channel', title: track.channel, load: () => api(`/channels/${encodeURIComponent(track.channel_id)}/tracks`) });
}

function openPlaylist(p) {
  go({ type: 'list', kind: 'Playlist', playlistId: p.id, title: p.name, subtitle: p.description, tracks: p.tracks });
}

// Covers change under the same URL, so each upload bumps a version in the query string.
const coverVersions = new Map();
const coverUrl = (p) => `${server()}/playlists/${p.id}/cover?v=${coverVersions.get(p.id) || 0}`;

function coverFor(p) {
  if (!p.has_cover) return cover(p.tracks, p.name);
  return h('div', { class: 'cover' }, h('img', { src: coverUrl(p), alt: '', width: 300, height: 300, loading: 'lazy', decoding: 'async' }));
}

/* Lyrics */

const lyricsCache = new Map();
let lyricsReturn = null;
let userScrolledAt = 0;

// Resolves to { synced, plain } or null when the server has none; a failed request is not cached.
function fetchLyrics(t) {
  if (!lyricsCache.has(t.id)) {
    const q = new URLSearchParams({ title: t.title, channel: t.channel, duration: String(t.duration) });
    const request = api(`/tracks/${encodeURIComponent(t.id)}/lyrics?${q}`).catch((e) => {
      if (e.status === 404) return null;
      lyricsCache.delete(t.id);
      throw e;
    });
    lyricsCache.set(t.id, request);
  }
  return lyricsCache.get(t.id);
}

// Warms the cache so the lyrics view opens without a wait; a failure is retried when the view asks again.
function prefetchLyrics(t) {
  fetchLyrics(t).catch(() => {});
}

function renderLyrics(root, view) {
  const t = current();
  view.lineEls = [];
  view.track = null;
  if (!t) {
    root.append(h('div', { class: 'empty' }, h('h1', {}, tx('lyrics')), h('p', {}, tx('lyricsNoTrack'))));
    return;
  }
  view.title = t.title;
  view.tracks = [t];
  applyTint(view);
  const box = h('section', { class: 'lyrics', 'aria-label': tx('lyricsFor', { title: t.title }) });
  root.append(box);
  if (view.trackId !== t.id || !view.loaded) {
    view.trackId = t.id;
    view.loaded = false;
    box.append(h('p', { class: 'sr-only', role: 'status' }, tx('loadingLyrics')),
      ...Array.from({ length: 7 }, () => h('div', { class: 'sk sk-line' })));
    fetchLyrics(t).then((lyrics) => {
      if (state.view !== view || current() !== t) return;
      view.loaded = true;
      view.lyrics = lyrics;
      render();
    }, (e) => {
      if (state.view !== view || current() !== t) return;
      view.loaded = true;
      view.lyrics = { error: e.message };
      render();
    });
    return;
  }
  const lyrics = view.lyrics;
  if (lyrics?.error) {
    box.append(errorBox(tx('lyricsError'), lyrics.error, () => { view.loaded = false; render(); }));
  } else if (lyrics?.synced?.length) {
    const lines = withBreaks(lyrics.synced);
    view.times = lines.map((l) => l.t);
    view.lineEls = lines.map((l, i) => {
      const seek = () => { audio.currentTime = l.t; userScrolledAt = 0; };
      if (l.line) return h('button', { type: 'button', class: 'lyric-line', onclick: seek }, l.line);
      const gap = (lines[i + 1]?.t ?? duration()) - l.t;
      const el = h('button', { type: 'button', class: 'lyric-line lyric-break', 'aria-label': tx('instrumental'), onclick: seek },
        h('span', { class: 'notes', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')));
      el.style.setProperty('--gap', `${Math.max(gap, 1).toFixed(2)}s`);
      return el;
    });
    view.track = h('div', { class: 'lyrics-track' }, view.lineEls);
    box.classList.add('synced');
    $('#main').classList.add('lyrics-synced');
    box.append(view.track);
    view.lineIndex = -1;
    // After render() restores its saved scroll position.
    requestAnimationFrame(() => { syncLyrics(true); startLyricsLoop(); });
  } else if (lyrics?.plain) {
    box.append(h('p', { class: 'lyrics-note' }, tx('lyricsUnsynced')), h('p', { class: 'lyrics-plain' }, lyrics.plain));
  } else {
    box.append(h('p', { class: 'lyrics-note' }, tx('lyricsNone')));
  }
}

// Adds an instrumental marker for a long intro and for very long gaps the LRC file leaves
// unmarked. Slow songs often have 10-15 s between sung lines, so shorter gaps stay unmarked.
function withBreaks(synced) {
  const out = synced[0].t > 5 ? [{ t: 0, line: '' }] : [];
  synced.forEach((l, i) => {
    out.push(l);
    const next = synced[i + 1];
    // ponytail: assumes a sung line lasts ~6 s; timing per word would place the marker exactly.
    if (l.line && next?.line && next.t - l.t > 20) out.push({ t: l.t + 6, line: '' });
  });
  return out;
}

// Highlights land slightly early; exactly on the timestamp they read as late.
const LYRIC_LEAD = 0.15;

// Last line whose timestamp has passed, or -1 before the first one.
function lineAt(times, now) {
  let lo = 0;
  let hi = times.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (times[mid] <= now) {
      found = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return found;
}

let lyricsFrame = 0;

// Per-frame sync while playing; timeupdate only fires about every 250 ms.
function lyricsLoop() {
  lyricsFrame = 0;
  if (state.view?.type !== 'lyrics' || !state.view.track || audio.paused || document.hidden) return;
  syncLyrics();
  lyricsFrame = requestAnimationFrame(lyricsLoop);
}

function startLyricsLoop() {
  if (!lyricsFrame) lyricsFrame = requestAnimationFrame(lyricsLoop);
}

function setTrackOffset(view, offset, instant) {
  const max = view.track.parentElement.clientHeight / 3;
  view.offset = Math.min(max, Math.max(max - view.track.offsetHeight, offset));
  if (instant) view.track.classList.add('instant');
  view.track.style.transform = `translateY(${view.offset}px)`;
  if (instant) requestAnimationFrame(() => view.track.classList.remove('instant'));
}

// Runs every frame but touches the DOM only when the active line changes: two class flips and one transform.
function syncLyrics(jump = false) {
  const view = state.view;
  if (view?.type !== 'lyrics' || !view.track) return;
  const index = lineAt(view.times, audio.currentTime + LYRIC_LEAD);
  if (index === view.lineIndex && !jump) return;
  view.lineEls[view.lineIndex]?.classList.remove('current');
  view.lineEls[index]?.classList.add('current');
  if (jump) view.lineEls.forEach((el, i) => el.classList.toggle('past', i < index));
  else if (index > view.lineIndex) for (let i = Math.max(view.lineIndex, 0); i < index; i++) view.lineEls[i].classList.add('past');
  else for (let i = index; i < view.lineIndex; i++) view.lineEls[i]?.classList.remove('past');
  view.lineIndex = index;
  if (Date.now() - userScrolledAt < 3000) return;
  const target = view.lineEls[Math.max(index, 0)];
  setTrackOffset(view, view.track.parentElement.clientHeight / 3 - target.offsetTop - target.offsetHeight / 2, jump);
}

// The lyrics viewport doesn't scroll natively; the wheel moves the track and pauses auto-follow for 3 s.
$('#main').addEventListener('wheel', (e) => {
  const view = state.view;
  if (view?.type !== 'lyrics' || !view.track) return;
  userScrolledAt = Date.now();
  setTrackOffset(view, view.offset - e.deltaY, true);
}, { passive: true });

document.addEventListener('visibilitychange', () => {
  if (!document.hidden) startLyricsLoop();
});

$('#lyrics-btn').addEventListener('click', () => {
  if (state.view.type === 'lyrics') go(lyricsReturn || { type: 'home' });
  else {
    lyricsReturn = state.view;
    go({ type: 'lyrics' });
  }
});

/* Stats */

const RANGES = ['day', 'week', 'month', 'year', 'all'];

// Listening time as "12 hr 34 min"; the headline and every chart tooltip use it.
function listenTime(seconds) {
  const s = Math.round(seconds);
  const hours = Math.floor(s / 3600);
  const mins = Math.floor((s % 3600) / 60);
  if (hours) return tx('lengthHM', { h: hours, m: mins });
  return mins ? tx('lengthM', { m: mins }) : tx('lengthS', { s });
}

function openStats(range = 'week') {
  go({ type: 'stats', range, title: tx('stats'), load: () => api(`/stats?range=${range}`) });
}

// by_day dates are YYYY-MM-DD, or YYYY-MM for the year and all-time ranges.
function dayLabel(key, long = false) {
  const monthly = key.length === 7;
  const date = new Date(`${monthly ? `${key}-01` : key}T00:00:00`);
  const opts = monthly ? { month: long ? 'long' : 'short', year: 'numeric' } : { day: 'numeric', month: long ? 'long' : 'short' };
  return new Intl.DateTimeFormat(lang(), opts).format(date);
}

// Single-series bar chart: bars carry a hover tooltip; a visually hidden table gives screen readers the numbers.
function barChart(title, points, colHead) {
  const max = Math.max(...points.map((p) => p.value), 1);
  return h('figure', { class: 'chart' },
    h('figcaption', { class: 'chart-title' }, title),
    h('div', { class: 'bars', 'aria-hidden': 'true' }, points.map((p) => {
      const bar = h('span', { class: 'bar', 'data-tip': `${p.long}: ${listenTime(p.value)}` });
      bar.style.setProperty('--v', String(p.value / max));
      return h('span', { class: 'bar-slot' }, bar, h('span', { class: 'bar-label' }, p.short));
    })),
    h('table', { class: 'sr-only' },
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, colHead), h('th', { scope: 'col' }, tx('timeListened')))),
      h('tbody', {}, points.map((p) => h('tr', {}, h('th', { scope: 'row' }, p.long), h('td', {}, listenTime(p.value)))))));
}

function statCard(label, value) {
  return h('div', { class: 'stat-card' }, h('span', { class: 'stat-value' }, value), h('span', { class: 'stat-label' }, label));
}

function renderStats(root, view) {
  $('#main').style.setProperty('--tint', 'color-mix(in srgb, var(--accent-dark) 40%, #000)');
  const tabs = h('div', { class: 'range-tabs', role: 'tablist', 'aria-label': tx('stats') }, RANGES.map((r) => h('button', {
    type: 'button', role: 'tab', class: 'tab', 'aria-selected': String(r === view.range), tabindex: r === view.range ? '0' : '-1',
    onclick: () => { if (r !== view.range) openStats(r); },
    onkeydown: (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!step) return;
      openStats(RANGES[(RANGES.indexOf(view.range) + step + RANGES.length) % RANGES.length]);
      $('.range-tabs [aria-selected="true"]')?.focus();
    },
  }, tx(`range${r[0].toUpperCase()}${r.slice(1)}`))));
  root.append(h('section', { class: 'hero' }, h('h1', { class: 'greeting' }, tx('stats')), tabs));

  const data = view.tracks;
  if (view.error) {
    root.append(errorBox(tx('statsError'), view.error, () => runLoad(view)));
    return;
  }
  if (!data) {
    root.append(h('p', { class: 'sr-only', role: 'status' }, tx('loading')),
      h('div', { class: 'stat-cards' }, Array.from({ length: 5 }, () => h('div', { class: 'stat-card sk' }))));
    return;
  }
  if (!data.total_seconds) {
    root.append(h('div', { class: 'empty' }, h('p', {}, tx('statsEmpty'))));
    return;
  }

  root.append(
    h('p', { class: 'stats-headline' }, tx('listenedFor', { time: listenTime(data.total_seconds) })),
    h('p', { class: 'stats-sub' }, tx('minutesTotal', { n: Math.round(data.total_seconds / 60).toLocaleString(lang()) })),
    h('div', { class: 'stat-cards' },
      statCard(tx('songsPlayed'), data.tracks_played.toLocaleString(lang())),
      statCard(tx('differentSongs'), data.distinct_tracks.toLocaleString(lang())),
      statCard(tx('artists'), data.distinct_artists.toLocaleString(lang())),
      statCard(tx('currentStreak'), tx('days', { n: data.streak_days })),
      statCard(tx('longestStreak'), tx('days', { n: data.longest_streak_days }))));

  const monthly = data.by_day[0]?.date.length === 7;
  const charts = h('div', { class: 'charts' });
  if (data.by_day.length > 1) {
    charts.append(barChart(tx(monthly ? 'byMonthTitle' : 'byDayTitle'),
      // About seven axis labels whatever the range, so they never collide.
      data.by_day.map((d, i, all) => ({ value: d.seconds, short: i % Math.ceil(all.length / 7) === 0 ? dayLabel(d.date) : '', long: dayLabel(d.date, true) })), tx('colDate')));
  }
  charts.append(barChart(tx('byHourTitle'),
    data.by_hour.map((v, hour) => ({ value: v, short: hour % 6 === 0 ? `${hour}:00` : '', long: `${hour}:00` })), tx('colHour')));
  root.append(charts);

  if (data.top_tracks.length) {
    const tracksView = {
      type: 'list', kind: 'Stats', title: tx('topTracks'), tracks: data.top_tracks.map((x) => x.track),
      extra: { head: tx('timeListened'), values: data.top_tracks.map((x) => listenTime(x.seconds)) },
    };
    root.append(h('section', { class: 'section' }, h('div', { class: 'section-head' }, h('h2', {}, tx('topTracks'))), trackTable(tracksView)));
  }
  if (data.top_artists.length) {
    root.append(h('section', { class: 'section' }, h('div', { class: 'section-head' }, h('h2', {}, tx('topArtists'))),
      h('ol', { class: 'artist-list' }, data.top_artists.map((a, i) => {
        const pic = data.top_tracks.find((x) => x.track.channel_id === a.channel_id)?.track;
        return h('li', {}, h('button', {
          type: 'button', class: 'artist-row',
          onclick: () => openChannel({ channel: a.name, channel_id: a.channel_id }),
        },
        h('span', { class: 'artist-rank' }, String(i + 1)),
        pic ? cover([pic]) : h('div', { class: 'cover' }, h('span', { class: 'initial' }, a.name.charAt(0).toUpperCase())),
        h('span', { class: 'tt' }, h('span', { class: 'tt-title' }, a.name), h('span', { class: 'tt-sub' }, tx('plays', { n: a.plays }))),
        h('span', { class: 'artist-time' }, listenTime(a.seconds))));
      }))));
  }
}

/* Listen reporting: time actually heard per track, for the stats page */

const listen = { track: null, startedAt: 0, heard: 0, since: null };

function listenPause() {
  if (listen.since !== null) listen.heard += (performance.now() - listen.since) / 1000;
  listen.since = null;
}

function flushListen() {
  listenPause();
  const { track, startedAt, heard } = listen;
  listen.track = null;
  if (!track || heard < 1) return;
  // keepalive lets the request finish when this runs from pagehide during shutdown; stats are best-effort.
  fetch(`${server()}/listens`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ track, started_at: startedAt, seconds: Math.round(heard) }),
    keepalive: true,
  }).catch(() => {});
}

function listenStart(t) {
  flushListen();
  Object.assign(listen, { track: t, startedAt: Math.floor(Date.now() / 1000), heard: 0, since: null });
}

addEventListener('pagehide', flushListen);

function openRecent() {
  go({ type: 'list', kind: 'Recent', title: tx('recentlyPlayed'), load: () => api('/history') });
}

// Keeps an open "Recently played" page current without flashing the loading state.
function refreshRecent() {
  const view = state.view;
  if (view?.kind !== 'Recent' || !view.tracks) return;
  view.load().then((tracks) => {
    if (state.view !== view) return;
    view.tracks = tracks;
    render();
  }, (e) => toast(tx('recentRefreshError', { msg: e.message }), 'error'));
}


function renderList(root, view) {
  const tracks = view.tracks;
  let meta = tx('loading');
  if (tracks) meta = tracks.length && view.kind !== 'Recent' ? `${songs(tracks.length)} · ${length(tracks)}` : songs(tracks.length);
  const head = h('header', { class: 'list-head' },
    tracks ? (playlistOf(view) ? coverFor(playlistOf(view)) : cover(tracks, null)) : h('div', { class: 'cover sk' }),
    h('div', { class: 'list-info' },
      h('p', { class: 'list-type' }, tx(`kind${view.kind}`)),
      h('h1', { class: 'list-title', title: view.title }, view.title),
      view.subtitle && h('p', { class: 'list-sub' }, view.subtitle),
      h('p', { class: 'list-meta' }, meta)));
  root.append(head);
  if (view.kind === 'Search') head.querySelector('.list-info').append(searchChips(view));
  applyTint(view);

  if (view.error) {
    root.append(errorBox(view.kind === 'Search' ? tx('searchFailed') : tx('listError'), view.error, view.load && (() => runLoad(view))));
    return;
  }
  if (!tracks) {
    root.append(h('div', { class: 'list-actions' }),
      h('p', { class: 'sr-only', role: 'status' }, view.kind === 'Search' ? tx('searching') : tx('loadingSongs')),
      h('div', { class: 'sk-rows' }, Array.from({ length: 8 }, () => h('div', { class: 'sk-row' },
        h('div', { class: 'sk sk-thumb' }), h('div', { class: 'sk-col' }, h('div', { class: 'sk sk-line' }), h('div', { class: 'sk sk-line short' }))))));
    return;
  }
  if (!tracks.length) {
    const text = {
      Search: tx('emptySearch', { q: view.title }),
      Channel: tx('emptyChannel'),
      Playlist: tx('emptyPlaylist'),
      Mix: tx('emptyMix'),
      Recent: tx('emptyRecent'),
      Liked: tx('emptyLiked'),
      Downloads: tx('emptyDownloads'),
      YtPlaylist: tx('emptyYt'),
    }[view.kind];
    root.append(h('div', { class: 'list-actions' }), h('div', { class: 'empty' }, h('p', {}, text)));
    return;
  }
  root.append(
    h('div', { class: 'list-actions' },
      h('button', { type: 'button', class: 'big-play', 'aria-label': tx('playItem', { title: view.title }), onclick: () => playFromView(view, 0) }, icon('play')),
      view.ytPlaylistId && h('button', { type: 'button', class: 'btn-ghost', onclick: (e) => saveYtPlaylist(view, e.currentTarget) }, tx('saveAsPlaylist'))),
    trackTable(view));
}

function trackTable(view) {
  return h('table', { class: 'tracks' },
    h('thead', {}, h('tr', {},
      h('th', { class: 'num', scope: 'col' }, '#'),
      h('th', { scope: 'col' }, tx('colTitle')),
      h('th', { class: 'ch', scope: 'col' }, tx('colChannel')),
      view.extra && h('th', { class: 'extra', scope: 'col' }, view.extra.head),
      h('th', { class: 'dur', scope: 'col' }, h('span', { class: 'sr-only' }, tx('colDuration')), h('span', { class: 'dur-head' }, icon('clock'))))),
    h('tbody', {}, view.tracks.map((t, i) => trackRow(view, t, i))));
}

function trackRow(view, track, index) {
  const play = () => playFromView(view, index);
  const row = h('tr', { class: 'row', tabindex: '0', 'data-id': track.id });
  const more = attachTrackMenu(row, view, track, index);
  // The optional extra column is absent outside the stats page; append() would print it as "undefined".
  row.append(...[
    h('td', { class: 'num' }, h('span', { class: 'num-cell' },
      h('span', { class: 'idx' }, String(index + 1)),
      h('span', { class: 'eq', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')),
      h('button', { type: 'button', class: 'row-play', tabindex: '-1', 'aria-label': tx('playItem', { title: track.title }), onclick: (e) => { e.stopPropagation(); playOrToggle(track.id, play); } }, playPauseIcons()))),
    h('td', {}, h('div', { class: 'title-cell' }, img(track.id),
      h('div', { class: 'tt' }, h('span', { class: 'tt-title', title: track.title }, track.title, downloadMark(track.id)), h('span', { class: 'tt-sub' }, track.channel)))),
    h('td', { class: 'ch' }, h('button', { type: 'button', class: 'ch-link', tabindex: '-1', onclick: (e) => { e.stopPropagation(); openChannel(track); } }, track.channel)),
    view.extra && h('td', { class: 'extra' }, view.extra.values[index]),
    h('td', { class: 'dur' }, h('span', { class: 'dur-cell' }, clock(track.duration), more)),
  ].filter(Boolean));
  row.addEventListener('click', () => {
    document.querySelectorAll('tr.row.selected').forEach((r) => r.classList.remove('selected'));
    row.classList.add('selected');
  });
  row.addEventListener('dblclick', play);
  if (view.kind === 'Playlist') makeReorderable(row, index, view.tracks.length, (from, to) => movePlaylistTrack(view, from, to));
  prepareOnHover(row, track);
  row.addEventListener('focus', () => prepare(track));
  row.addEventListener('keydown', (e) => {
    if (e.target !== row) return;
    if (e.key === 'Enter') play();
    else if (!e.altKey && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault();
      (e.key === 'ArrowDown' ? row.nextElementSibling : row.previousElementSibling)?.focus();
    }
  });
  return row;
}

const watchUrl = (t) => `https://www.youtube.com/watch?v=${t.id}`;

// "New playlist" first, a filter once the list gets long, then every playlist.
function playlistSubmenu(track) {
  const items = [menuItem(tx('newPlaylist'), 'plus', () => newPlaylistWith(track))];
  const lists = state.playlists || [];
  if (lists.length) items.push(h('div', { class: 'menu-sep', role: 'separator' }));
  const rows = lists.map((p) => menuItem(p.name, 'library', () => addToPlaylist(p, track)));
  if (lists.length > 8) {
    const filter = h('input', { class: 'menu-filter', type: 'search', placeholder: tx('findPlaylist'), 'aria-label': tx('findPlaylist') });
    filter.addEventListener('input', () => {
      const q = filter.value.trim().toLowerCase();
      rows.forEach((row, i) => { row.hidden = q !== '' && !lists[i].name.toLowerCase().includes(q); });
    });
    filter.addEventListener('keydown', (e) => {
      if (e.key !== 'ArrowDown') return;
      e.preventDefault();
      rows.find((row) => !row.hidden)?.focus();
    });
    items.push(filter);
  }
  return [...items, ...rows];
}

// ctx is the list the row lives in; only a user playlist offers removal.
function trackMenu(trigger, ctx, track, index, pointer) {
  const items = [
    submenuItem(tx('addToPlaylist'), 'plus', () => playlistSubmenu(track)),
    menuItem(tx('addToQueue'), 'queue', () => addToQueue(track)),
    menuItem(tx(likes.has(track.id) ? 'unlike' : 'like'), likes.has(track.id) ? 'heart-filled' : 'heart', () => toggleLike(track)),
    downloads.status(track.id)
      ? menuItem(tx('removeDownload'), 'trash', () => downloads.remove(track))
      : menuItem(tx('download'), 'download', () => downloads.download(track)),
    h('div', { class: 'menu-sep', role: 'separator' }),
    menuItem(tx('hideSong'), 'hide', () => hidden.hide('track', track.id, track.title)),
    menuItem(tx('hideChannel', { channel: track.channel }), 'hide', () => hidden.hide('channel', track.channel_id, track.channel)),
    h('div', { class: 'menu-sep', role: 'separator' }),
    menuItem(tx('goToChannel'), 'person', () => openChannel(track)),
    menuItem(tx('openOnYouTube'), 'forward', () => openExternal(watchUrl(track))),
    menuItem(tx('copyLink'), 'edit', () => copyLink(track)),
  ];
  if (ctx?.kind === 'Playlist') items.push(h('div', { class: 'menu-sep', role: 'separator' }), menuItem(tx('removeFromPlaylist'), 'minus', () => removeFromPlaylist(ctx, index), 'danger'));
  openMenu(trigger, items, pointer);
}

// The system browser through the shell plugin in the desktop app; a new tab in a plain browser.
function openExternal(url) {
  if (!invoke) {
    window.open(url, '_blank', 'noopener');
    return;
  }
  invoke('plugin:shell|open', { path: url }).catch((e) => toast(tx('openError', { msg: String(e) }), 'error'));
}

async function copyLink(track) {
  try {
    await navigator.clipboard.writeText(watchUrl(track));
    toast(tx('linkCopied'));
  } catch (e) {
    toast(tx('copyError', { msg: e.message }), 'error');
  }
}

async function newPlaylistWith(track) {
  try {
    const p = { ...(await api('/playlists', { method: 'POST', body: { name: songMeta(track).song || track.title } })), tracks: [] };
    state.playlists = [...(state.playlists || []), p];
    await api(`/playlists/${p.id}/tracks`, { method: 'POST', body: track });
    await refreshPlaylist(p);
    toast(tx('addedTo', { name: p.name }), 'info', { label: tx('view'), run: () => openPlaylist(p) });
  } catch (e) {
    toast(tx('createError', { msg: e.message }), 'error');
  }
}

// Wraps a ⋯ button and right-click / Shift+F10 / ContextMenu around any track element.
function attachTrackMenu(el, ctx, track, index) {
  const more = h('button', {
    type: 'button', class: 'icon-btn row-more', 'aria-label': tx('moreOptions', { title: track.title }), 'aria-haspopup': 'menu', 'aria-expanded': 'false',
    onclick: (e) => { e.stopPropagation(); trackMenu(more, ctx, track, index); },
  }, icon('more'));
  el.addEventListener('contextmenu', (e) => { e.preventDefault(); trackMenu(more, ctx, track, index, e); });
  el.addEventListener('keydown', (e) => {
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      e.preventDefault();
      trackMenu(more, ctx, track, index);
    }
  });
  return more;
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
  if (p.tracks?.some((x) => x.id === track.id)
    && !(await confirmDialog(tx('alreadyAddedTitle'), tx('alreadyAddedText', { title: track.title, name: p.name }), tx('addAnyway'), false))) return;
  try {
    await api(`/playlists/${p.id}/tracks`, { method: 'POST', body: track });
    toast(tx('addedTo', { name: p.name }));
    await refreshPlaylist(p);
  } catch (e) {
    toast(tx('addError', { name: p.name, msg: e.message }), 'error');
  }
}

async function removeFromPlaylist(view, index) {
  const p = state.playlists.find((x) => x.id === view.playlistId);
  try {
    await api(`/playlists/${p.id}/tracks/${index}`, { method: 'DELETE' });
    toast(tx('removedFrom', { name: p.name }));
    await refreshPlaylist(p);
    const rows = document.querySelectorAll('tr.row');
    (rows[Math.min(index, rows.length - 1)] || $('#nav-home')).focus();
  } catch (e) {
    toast(tx('removeError', { msg: e.message }), 'error');
  }
}

function renderPlaylists() {
  const list = $('#playlists');
  if (list.querySelector('.pl-rename')) return;
  renderPlaylistRows(list);
  list.prepend(likedRow());
}

function renderPlaylistRows(list) {
  if (state.playlistsError && !state.playlists) {
    list.replaceChildren(h('li', { class: 'lib-empty' }, h('strong', {}, tx('playlistsError')), state.playlistsError,
      h('button', { type: 'button', class: 'btn-ghost lib-retry', onclick: loadPlaylists }, tx('tryAgain'))));
    return;
  }
  if (!state.playlists) {
    list.replaceChildren(...Array.from({ length: 3 }, () => h('li', { class: 'sk-row lib-sk', 'aria-hidden': 'true' }, h('div', { class: 'sk sk-thumb' }), h('div', { class: 'sk sk-line sk-col' }))));
    return;
  }
  if (!state.playlists.length) {
    list.replaceChildren(h('li', { class: 'lib-empty' }, h('strong', {}, tx('firstPlaylistTitle')), tx('firstPlaylistText')));
    return;
  }
  list.replaceChildren(...state.playlists.map(playlistRow));
}

// Liked Songs is pinned above the playlists and always present, even before any playlist exists.
function likedRow() {
  const active = state.view?.kind === 'Liked';
  return h('li', { class: `pl-row liked-row${active ? ' active' : ''}`, 'data-context': 'liked' },
    h('button', { type: 'button', class: 'pl-open', 'aria-label': tx('likedSongs'), title: tx('likedSongs'), 'aria-current': active ? 'page' : null, onclick: openLiked },
      h('div', { class: 'cover liked-cover' }, icon('heart-filled')),
      h('span', { class: 'pl-text', 'aria-hidden': 'true' }, h('span', { class: 'pl-name' }, tx('likedSongs')), h('span', { class: 'pl-meta' }, tx('playlistMeta', { songs: songs(likes.count()) })))));
}

function openLiked() {
  go({ type: 'list', kind: 'Liked', title: tx('likedSongs'), load: () => api('/likes') });
}

function playlistRow(p) {
  const active = state.view?.playlistId === p.id;
  const more = h('button', {
    type: 'button', class: 'icon-btn pl-more', 'aria-label': tx('playlistOptions', { name: p.name }), 'aria-haspopup': 'menu', 'aria-expanded': 'false',
    onclick: () => playlistMenu(more, p),
  }, icon('more'));
  const key = `playlist:${p.id}`;
  const row = h('li', { class: `pl-row${active ? ' active' : ''}`, 'data-context': key },
    h('button', { type: 'button', class: 'pl-open', 'aria-label': p.name, title: p.name, 'aria-current': active ? 'page' : null, onclick: () => openPlaylist(p) },
      coverFor(p),
      h('span', { class: 'pl-text', 'aria-hidden': 'true' }, h('span', { class: 'pl-name' }, p.name), h('span', { class: 'pl-meta' }, tx('playlistMeta', { songs: songs(p.tracks.length) })))),
    p.tracks.length > 0 && h('button', {
      type: 'button', class: 'pl-play', 'aria-label': tx('playItem', { title: p.name }),
      onclick: () => playOrToggle(player.contextKey === key, () => playList(p.tracks, 0, p.name, key)),
    }, playPauseIcons()),
    more);
  row.addEventListener('contextmenu', (e) => { e.preventDefault(); playlistMenu(more, p, e); });
  return row;
}

function playlistMenu(trigger, p, pointer) {
  openMenu(trigger, [
    menuItem(tx('rename'), 'edit', () => startRename(p)),
    menuItem(tx('editDetails'), 'edit', () => playlistEditor.open(p, p.has_cover ? coverUrl(p) : null)),
    menuItem(tx('exportPlaylist'), 'download', () => exportPlaylist(p, p.tracks)),
    menuItem(tx('copyAsText'), 'edit', () => navigator.clipboard.writeText(playlistAsText(p, p.tracks)).then(() => toast(tx('copied')), (e) => toast(tx('copyError', { msg: e.message }), 'error'))),
    h('div', { class: 'menu-sep', role: 'separator' }),
    menuItem(tx('delete'), 'trash', () => deletePlaylist(p), 'danger'),
  ], pointer);
}

const playlistOf = (view) => (view.playlistId ? state.playlists?.find((x) => x.id === view.playlistId) : null);

const playlistEditor = initPlaylistEditor({
  h, tx, api, server,
  onSaved: async (id) => {
    coverVersions.set(id, Date.now());
    await loadPlaylists();
    const p = state.playlists?.find((x) => x.id === id);
    if (p && state.view?.playlistId === id) {
      Object.assign(state.view, { title: p.name, subtitle: p.description });
      render();
    }
  },
});

// Ambatune playlist file → a new playlist with the same name, description and songs.
const playlistFilePicker = h('input', { type: 'file', accept: '.json,application/json', class: 'sr-only', tabindex: '-1' });
document.body.append(playlistFilePicker);
playlistFilePicker.addEventListener('change', async () => {
  const file = playlistFilePicker.files[0];
  playlistFilePicker.value = '';
  if (!file) return;
  try {
    const data = parsePlaylistFile(await file.text(), tx('playlistFileInvalid'));
    const created = await api('/playlists', { method: 'POST', body: { name: data.name } });
    if (data.description) await api(`/playlists/${created.id}`, { method: 'PUT', body: { name: data.name, description: data.description } });
    if (data.tracks.length) await api(`/playlists/${created.id}/tracks/bulk`, { method: 'POST', body: data.tracks });
    await loadPlaylists();
    openPlaylistById(created.id);
    toast(tx('playlistFileImported', { name: data.name, n: data.tracks.length }));
  } catch (e) {
    toast(tx('importFailed', { msg: e.message }), 'error');
  }
});

function startRename(p) {
  const row = [...$('#playlists').children].find((li) => li.querySelector('.pl-open')?.getAttribute('aria-label') === p.name);
  if (!row) return;
  const input = h('input', { class: 'pl-rename', value: p.name, maxlength: '100', 'aria-label': tx('newNameFor', { name: p.name }) });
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
        toast(tx('renameError', { msg: e.message }), 'error');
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
  const ok = await confirmDialog(tx('deleteTitle'), tx('deleteText', { name: p.name, songs: songs(p.tracks.length) }), tx('delete'));
  if (!ok) return;
  try {
    await api(`/playlists/${p.id}`, { method: 'DELETE' });
    state.playlists = state.playlists.filter((x) => x.id !== p.id);
    toast(tx('deleted', { name: p.name }));
    if (state.view.playlistId === p.id) go({ type: 'home' });
    else renderPlaylists();
  } catch (e) {
    toast(tx('deleteError', { msg: e.message }), 'error');
  }
}

const createForm = $('#create-form');
const createInput = $('#create-name');

function showCreateForm() {
  createForm.hidden = false;
  createInput.value = '';
  createInput.focus();
}

const playlistImport = initPlaylistImport({
  h, tx, api, toast,
  onImported: async (p) => {
    await loadPlaylists();
    openPlaylistById(p.id);
  },
});

$('#new-playlist').setAttribute('aria-haspopup', 'menu');
$('#new-playlist').setAttribute('aria-expanded', 'false');
$('#new-playlist').addEventListener('click', () => openMenu($('#new-playlist'), [
  menuItem(tx('createPlaylist'), 'plus', showCreateForm),
  menuItem(tx('importPlaylist'), 'library', () => playlistImport.open()),
  menuItem(tx('importPlaylistFile'), 'download', () => playlistFilePicker.click()),
]));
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
    toast(tx('createError', { msg: err.message }), 'error');
  }
  createInput.disabled = false;
});

/* Player */

// Two decks: `audio` plays the current song while the other one preloads the next song or fades out the last.
const decks = [new Audio(), new Audio()];
for (const deck of decks) {
  deck.preload = 'auto';
  // Web Audio only reads cross-origin media fetched in CORS mode; set before any src.
  deck.crossOrigin = 'anonymous';
}
const quality = () => (localStorage.getItem('quality') === 'saver' ? 'saver' : 'high');
let audio = decks[0];
const spare = () => (audio === decks[0] ? decks[1] : decks[0]);
const streamUrl = (t) => `${server()}/tracks/${encodeURIComponent(t.id)}/stream?quality=${quality()}`;
const crossfadeSeconds = () => Number(localStorage.getItem('crossfade')) || 0;
let userVolume = 1;
// The sleep timer's fade multiplies the user's volume without changing the saved setting.
let sleepScale = 1;
const level = () => userVolume * sleepScale;
let fade = null;

// labels[i] names where queue[i] came from; `context` is the label the user picked, the rest came from autoplay.
const player = {
  queue: [], labels: [], order: [], pos: -1, context: '', session: 0,
  shuffle: false, repeat: 'off', failures: 0, reported: false, seeking: false, started: false,
  played: new Set(), radioSeeds: new Set(), radio: null, waiting: false,
  // Queue indices added with "Add to queue"; they play before the rest of the list.
  manual: new Set(), contextKey: '',
};
const current = () => player.queue[player.order[player.pos]];
const autoplayOn = () => localStorage.getItem('autoplay') !== 'off';

function shuffled(items) {
  const a = items.slice();
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

// key identifies the list being played (e.g. "playlist:3") so its play button can show pause.
function startQueue(tracks, first, label, key = '') {
  player.session += 1;
  player.contextKey = key;
  player.manual.clear();
  player.queue = tracks.slice();
  player.labels = tracks.map(() => label);
  player.context = label;
  player.radio = null;
  player.waiting = false;
  player.radioSeeds.clear();
  const all = tracks.map((_, i) => i);
  if (player.shuffle) {
    player.order = [first, ...shuffled(all.filter((i) => i !== first))];
    player.pos = 0;
  } else {
    player.order = all;
    player.pos = first;
  }
}

function playList(tracks, start, label, key = '') {
  if (!tracks.length) return;
  startQueue(tracks, start, label, key);
  startCurrent(300);
}

// A search result plays alone and pulls similar songs in behind it, instead of queueing the other results.
function playRadio(track) {
  const label = tx('radioLabel', { title: track.title });
  startQueue([track], 0, label);
  loadRadio(track, label, true);
  startCurrent(300);
}

const viewKey = (view) => (view.playlistId ? `playlist:${view.playlistId}` : `${view.kind}:${view.title}`);

function playFromView(view, index) {
  if (view.kind === 'Search') playRadio(view.tracks[index]);
  else playList(view.tracks, index, view.title, viewKey(view));
}

// Inserts after the songs already added this way, ahead of the rest of the list.
function addToQueue(track) {
  if (!current()) {
    playList([track], 0, tx('nextInQueue'));
    return;
  }
  let at = player.pos + 1;
  while (at < player.order.length && player.manual.has(player.order[at])) at += 1;
  player.queue.push(track);
  player.labels.push(tx('nextInQueue'));
  player.manual.add(player.queue.length - 1);
  player.order.splice(at, 0, player.queue.length - 1);
  retargetPreload();
  renderQueue();
  updatePlayButton();
  toast(tx('addedToQueue'));
}

function appendTracks(tracks, label, shuffle) {
  const seen = new Set([...player.played, ...player.queue.map((t) => t.id)]);
  const fresh = [];
  for (const t of tracks) {
    if (seen.has(t.id) || hidden.isHidden(t)) continue;
    seen.add(t.id);
    fresh.push(t);
  }
  const start = player.queue.length;
  const added = fresh.map((_, k) => start + k);
  player.queue.push(...fresh);
  player.labels.push(...fresh.map(() => label));
  player.order.push(...(shuffle ? shuffled(added) : added));
  retargetPreload();
  updatePlayButton();
  return fresh.length;
}

// Resolves to how many songs were appended; each seed is fetched once per queue.
function loadRadio(seed, label, isContext) {
  if (player.radioSeeds.has(seed.id)) return player.radio || Promise.resolve(0);
  player.radioSeeds.add(seed.id);
  const session = player.session;
  const request = api(`/tracks/${encodeURIComponent(seed.id)}/radio`).then(
    (tracks) => {
      if (session !== player.session) return 0;
      const added = appendTracks(tracks, label, isContext && player.shuffle);
      if (!added) toast(tx('noMoreLike', { title: seed.title }));
      return added;
    },
    (e) => {
      if (session === player.session) toast(tx('radioError', { title: seed.title, msg: e.message }), 'error');
      return 0;
    },
  ).finally(() => {
    if (player.radio === request) player.radio = null;
    renderQueue();
  });
  player.radio = request;
  renderQueue();
  return request;
}

// Autoplay fetches while one song is still left so the next one is ready when the queue would run out.
function prefetchRadio() {
  if (!autoplayOn() || player.repeat !== 'off' || player.radio) return;
  if (player.order.length - player.pos - 1 > 1) return;
  const last = player.queue[player.order[player.order.length - 1]];
  loadRadio(last, tx('radioLabel', { title: last.title }), false);
}

function nextPos() {
  if (player.pos + 1 < player.order.length) return player.pos + 1;
  return player.repeat === 'all' && player.order.length > 1 ? 0 : -1;
}

// Loads the song after the current one on the idle deck so the server resolves it before it is needed.
function retargetPreload() {
  if (!player.started || fade) return;
  const pos = nextPos();
  const t = pos >= 0 ? player.queue[player.order[pos]] : null;
  const deck = spare();
  if (!t || deck.dataset.id === t.id) return;
  deck.dataset.id = t.id;
  deck.src = streamUrl(t);
  prefetchLyrics(t);
  fetchMeta(t);
}

// Moves sound from `from` to `to` over `ms` with an equal-power curve, then silences and frees `from`.
function crossfade(from, to, ms) {
  finishFade();
  const started = performance.now();
  const step = () => {
    const p = ms > 0 ? Math.min(1, (performance.now() - started) / ms) : 1;
    fx.setLevel(to, level() * Math.sin((p * Math.PI) / 2));
    fx.setLevel(from, level() * Math.cos((p * Math.PI) / 2));
    if (p >= 1) finishFade();
  };
  fade = { from, to, timer: setInterval(step, 50) };
  step();
}

function finishFade() {
  if (!fade) return;
  const { from, to, timer } = fade;
  fade = null;
  clearInterval(timer);
  from.pause();
  from.removeAttribute('src');
  from.load();
  delete from.dataset.id;
  fx.setLevel(to, level());
  retargetPreload();
}

// fadeMs: 0 for gapless auto-advance, ~300 for a manual skip, the crossfade length near the end of a song.
function startCurrent(fadeMs = 0) {
  const t = current();
  if (!t) return;
  player.played.add(t.id);
  listenStart(t);
  player.reported = false;
  player.started = false;
  finishFade();
  const old = audio;
  const deck = spare();
  if (deck.dataset.id !== t.id || deck.error) {
    deck.dataset.id = t.id;
    deck.src = streamUrl(t);
  } else if (deck.currentTime > 0) {
    deck.currentTime = 0;
  }
  audio = deck;
  crossfade(old, deck, fadeMs);
  setLoading(deck.readyState < HTMLMediaElement.HAVE_FUTURE_DATA);
  deck.play().catch((e) => {
    // Media errors arrive through the 'error' event; only an autoplay refusal needs handling here.
    if (e.name === 'NotAllowedError') setLoading(false);
  });
  updateProgress();
  renderNow();
  prefetchLyrics(t);
  showQuality(t);
  if (look.bgType === 'cover') refreshBackground();
  if (!metaFound.has(t.id)) {
    // Presence and the media overlay went out with the title heuristic; correct them once the match lands.
    fetchMeta(t).then((meta) => {
      if (!meta || current() !== t) return;
      updateMediaSession(t);
      syncPresence();
    });
  }
  if (state.view?.type === 'lyrics') render();
  prefetchRadio();
  renderQueue();
  markPlaying();
  updateMediaSession(t);
}

// mode: 'ended' honours repeat-one, 'skip' stops at the end of the queue, 'user' is a button press.
function next(mode = 'user') {
  if (!current()) return;
  if (mode === 'ended' && sleepTimer.takeEndOfTrack()) {
    setLoading(false);
    return;
  }
  if (mode === 'ended' && player.repeat === 'one') {
    audio.currentTime = 0;
    audio.play();
    return;
  }
  if (player.pos + 1 < player.order.length) player.pos += 1;
  else if (player.repeat !== 'off') player.pos = 0;
  else {
    const seed = current();
    const pending = player.radio || (autoplayOn() && loadRadio(seed, tx('radioLabel', { title: seed.title }), false));
    if (pending && !player.waiting) {
      const session = player.session;
      player.waiting = true;
      if (mode !== 'user') setLoading(true);
      pending.then((added) => {
        if (session !== player.session) return;
        player.waiting = false;
        if (added) next(mode);
        else if (mode !== 'user') setLoading(false);
      });
    } else if (!pending && mode !== 'user') {
      setLoading(false);
    }
    return;
  }
  startCurrent({ user: 300, crossfade: crossfadeSeconds() * 1000 }[mode] || 0);
}

function prev() {
  if (!current()) return;
  if (audio.currentTime > 3 || player.pos === 0) {
    audio.currentTime = 0;
    return;
  }
  player.pos -= 1;
  startCurrent(300);
}

// Starts the preloaded next song early so the two overlap; skipped when it isn't buffered yet.
function maybeCrossfade() {
  const seconds = crossfadeSeconds();
  if (!seconds || fade || player.repeat === 'one' || !player.started || audio.paused || sleepTimer.endsWithTrack()) return;
  const left = duration() - audio.currentTime;
  if (left > seconds || left <= 0.5) return;
  const pos = nextPos();
  const deck = spare();
  if (pos < 0 || deck.dataset.id !== player.queue[player.order[pos]].id || deck.readyState < HTMLMediaElement.HAVE_FUTURE_DATA) return;
  next('crossfade');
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
  btn.setAttribute('aria-label', tx(loading ? 'loading' : audio.paused ? 'play' : 'pause'));
  for (const id of ['prev', 'next', 'seek']) $(`#${id}`).disabled = !current();
}

// Both glyphs are always present; CSS shows pause inside anything marked .playing-now.
function playPauseIcons() {
  return [h('span', { class: 'i-play' }, icon('play')), h('span', { class: 'i-pause' }, icon('pause'))];
}

// Hover play buttons pause the song or list that is already playing instead of restarting it.
function playOrToggle(isCurrent, start) {
  if (isCurrent === true || (typeof isCurrent === 'string' && current()?.id === isCurrent)) togglePlay();
  else start();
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
  document.querySelectorAll('[data-context]').forEach((el) => {
    const on = !!id && el.dataset.context === player.contextKey;
    el.classList.toggle('playing', on);
    el.classList.toggle('playing-now', on && live);
  });
}

function renderNow() {
  const t = current();
  const now = $('#now');
  if (!t) {
    now.replaceChildren(h('p', { class: 'now-idle' }, tx('pickSong')));
    return;
  }
  now.replaceChildren(img(t.id, true),
    h('div', { class: 'now-text' },
      h('span', { class: 'now-title', title: t.title }, t.title),
      h('span', { class: 'quality-badge', id: 'quality-badge', hidden: true }),
      h('button', { type: 'button', class: 'now-ch', onclick: () => openChannel(t) }, t.channel)),
    h('button', { type: 'button', class: 'ctl like-btn', id: 'like-btn', onclick: () => toggleLike(t) }, icon('heart')));
  updateLikeButton();
}

function updateLikeButton() {
  const btn = $('#like-btn');
  const t = current();
  if (!btn || !t) return;
  const liked = likes.has(t.id);
  btn.setAttribute('aria-pressed', String(liked));
  btn.setAttribute('aria-label', tx(liked ? 'unlike' : 'like'));
  btn.title = tx(liked ? 'unlike' : 'like');
  setIcon(btn.firstElementChild, liked ? 'heart-filled' : 'heart');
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
  seek.setAttribute('aria-valuetext', tx('timeOf', { a: clock(seek.value), b: clock(total) }));
  fill(seek);
}

// Events from the idle deck (preloading, fading out) never drive the player.
function onActive(type, handler) {
  for (const deck of decks) deck.addEventListener(type, (e) => { if (e.target === audio) handler(e); });
}

// Only time spent audibly playing counts; pauses, buffering and seeks stop the clock.
onActive('playing', () => { if (listen.track && listen.since === null) listen.since = performance.now(); });
for (const ev of ['pause', 'waiting', 'seeking', 'ended']) onActive(ev, listenPause);
onActive('seeked', () => { if (listen.track && !audio.paused && listen.since === null) listen.since = performance.now(); });
onActive('playing', () => {
  setLoading(false);
  player.failures = 0;
  player.started = true;
  retargetPreload();
  const t = current();
  if (t && !player.reported) {
    player.reported = true;
    // History only feeds Home recommendations; a failed write must not interrupt playback.
    api('/history', { method: 'POST', body: t }).then(() => {
      refreshRecent();
      if (panelShows('recent')) loadRecentPanel();
    }, () => {});
  }
});
onActive('waiting', () => setLoading(true));
for (const ev of ['play', 'pause']) onActive(ev, () => { updatePlayButton(); markPlaying(); $('#main').classList.toggle('is-playing', !audio.paused); });
for (const ev of ['timeupdate', 'durationchange', 'loadedmetadata']) onActive(ev, updateProgress);
onActive('timeupdate', maybeCrossfade);
onActive('playing', startLyricsLoop);
onActive('seeked', () => syncLyrics(true));
onActive('ended', () => next('ended'));
onActive('error', () => {
  const t = current();
  if (!t || !audio.error) return;
  player.failures += 1;
  if (player.failures >= 3) {
    setLoading(false);
    toast(tx('playFailedStop', { title: t.title }), 'error');
    return;
  }
  toast(tx('playFailedSkip', { title: t.title }), 'error');
  next('skip');
});

$('#play').addEventListener('click', togglePlay);
$('#next').addEventListener('click', () => next('user'));
$('#prev').addEventListener('click', prev);

$('#shuffle').addEventListener('click', () => {
  player.shuffle = !player.shuffle;
  $('#shuffle').setAttribute('aria-pressed', String(player.shuffle));
  // Only the upcoming songs of the chosen list or radio move; autoplay additions keep their place at the end.
  const rest = player.order.slice(player.pos + 1);
  const manual = rest.filter((i) => player.manual.has(i));
  const inContext = rest.filter((i) => !player.manual.has(i) && player.labels[i] === player.context);
  const others = rest.filter((i) => !player.manual.has(i) && player.labels[i] !== player.context);
  player.order = [...player.order.slice(0, player.pos + 1), ...manual, ...(player.shuffle ? shuffled(inContext) : inContext.sort((a, b) => a - b)), ...others];
  retargetPreload();
  renderQueue();
});

const REPEAT_NEXT = { off: 'all', all: 'one', one: 'off' };
const REPEAT_KEY = { off: 'Off', all: 'All', one: 'One' };

function updateRepeatButton() {
  const btn = $('#repeat');
  btn.setAttribute('aria-label', tx(`repeat${REPEAT_KEY[player.repeat]}`));
  btn.title = tx(`repeat${REPEAT_KEY[player.repeat]}Title`);
  btn.classList.toggle('on', player.repeat !== 'off');
  btn.querySelector('.badge')?.remove();
  if (player.repeat === 'one') btn.append(h('span', { class: 'badge', 'aria-hidden': 'true' }, '1'));
}

$('#repeat').addEventListener('click', () => {
  player.repeat = REPEAT_NEXT[player.repeat];
  updateRepeatButton();
  retargetPreload();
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
  userVolume = v;
  if (!fade) fx.setLevel(audio, level());
  volume.value = String(v);
  localStorage.setItem('volume', String(v));
  fill(volume);
  const silent = v === 0;
  setIcon($('#mute').firstElementChild, silent ? 'muted' : 'volume');
  $('#mute').setAttribute('aria-label', tx(silent ? 'unmute' : 'mute'));
}

volume.addEventListener('input', () => {
  const v = Number(volume.value);
  if (v > 0) lastVolume = v;
  setVolume(v);
});
$('#mute').addEventListener('click', () => setVolume(userVolume > 0 ? 0 : lastVolume));

/* Queue panel */

function renderQueue() {
  if ($('#queue').hidden) return;
  const body = $('#queue-body');
  if (!current()) {
    body.replaceChildren(h('p', { class: 'q-empty' }, tx('queueEmpty')));
    return;
  }
  const from = player.labels[player.order[player.pos]];
  const parts = [h('h3', {}, tx('nowPlaying')), queueItem(player.pos)];
  // The "Next from" heading below already names the source while more songs from it are queued.
  if (player.labels[player.order[player.pos + 1]] !== from) parts.push(h('p', { class: 'q-from' }, tx('playingFrom', { from })));
  let group = null;
  player.order.slice(player.pos + 1).forEach((index, k) => {
    if (player.labels[index] !== group) {
      group = player.labels[index];
      parts.push(h('h3', {}, player.manual.has(index) ? group : tx('nextFrom', { from: group })));
    }
    parts.push(queueItem(player.pos + 1 + k));
  });
  if (player.radio) {
    parts.push(h('p', { class: 'q-empty', role: 'status' }, tx('findingSimilar')));
  } else if (group === null) {
    const endNote = tx(player.repeat === 'off' ? 'nothingAfter' : 'queueRestarts');
    parts.push(h('h3', {}, tx('nextUp')), h('p', { class: 'q-empty' }, endNote));
  }
  body.replaceChildren(...parts);
}

// A side-panel row: the main button plays (or pauses the current song), the thumbnail shows a play/pause overlay.
function panelRow(t, label, onPlay, isCurrent = false, ctx = null) {
  const row = h('div', { class: `q-row${isCurrent ? ' current' : ''}`, 'data-id': t.id });
  const play = h('button', {
    type: 'button', class: 'q-item', 'aria-current': isCurrent ? 'true' : null, 'aria-label': label,
    onclick: () => playOrToggle(t.id, onPlay),
  }, h('span', { class: 'q-thumb' }, img(t.id), h('span', { class: 'thumb-play', 'aria-hidden': 'true' }, playPauseIcons())),
  h('span', { class: 'tt' }, h('span', { class: 'tt-title' }, t.title), h('span', { class: 'tt-sub' }, t.channel)));
  row.append(play, attachTrackMenu(row, ctx, t, 0));
  return row;
}

function queueItem(pos) {
  const t = player.queue[player.order[pos]];
  const isCurrent = pos === player.pos;
  const row = panelRow(t, tx(isCurrent ? 'nowPlayingBy' : 'playBy', { title: t.title, channel: t.channel }),
    () => { player.pos = pos; startCurrent(300); }, isCurrent);
  if (pos > player.pos) {
    row.append(h('button', { type: 'button', class: 'icon-btn q-remove', 'aria-label': tx('removeFromQueue', { title: t.title }), onclick: () => removeFromQueue(pos) }, icon('close')));
    const first = player.pos + 1;
    makeReorderable(row, pos - first, player.order.length - first, (from, to) => moveInQueue(first + from, first + to));
  }
  return row;
}

// Upcoming songs only: the current one and history stay put.
function moveInQueue(from, to) {
  const [entry] = player.order.splice(from, 1);
  player.order.splice(to, 0, entry);
  retargetPreload();
  renderQueue();
  // Row 0 in the panel is the current song, so upcoming position `to` is row to - pos.
  document.querySelectorAll('#queue-body .q-row')[to - player.pos]?.querySelector('.q-item').focus();
}

function removeFromQueue(pos) {
  const [entry] = player.order.splice(pos, 1);
  player.manual.delete(entry);
  retargetPreload();
  renderQueue();
}

let panelTab = 'queue';

// tab: 'queue' | 'recent', or null to close the side panel.
function setPanel(tab) {
  const open = tab !== null;
  if (open) panelTab = tab;
  $('#queue').hidden = !open;
  $('#app').classList.toggle('queue-open', open);
  for (const name of ['queue', 'recent']) {
    const on = panelTab === name;
    $(`#tab-${name}`).setAttribute('aria-selected', String(on));
    $(`#tab-${name}`).tabIndex = on ? 0 : -1;
    $(`#${name}-body`).hidden = !on;
    $(`#${name}-btn`).setAttribute('aria-pressed', String(open && on));
  }
  renderQueue();
  if (open && panelTab === 'recent') loadRecentPanel();
}

const panelShows = (tab) => !$('#queue').hidden && panelTab === tab;

async function loadRecentPanel() {
  const body = $('#recent-body');
  if (!body.firstChild) body.replaceChildren(...Array.from({ length: 6 }, () => h('div', { class: 'sk-row' }, h('div', { class: 'sk sk-thumb' }), h('div', { class: 'sk sk-line sk-col' }))));
  let tracks;
  try {
    tracks = await api('/history');
  } catch (e) {
    body.replaceChildren(h('p', { class: 'q-empty', role: 'alert' }, tx('recentLoadError', { msg: e.message })));
    return;
  }
  if (!tracks.length) {
    body.replaceChildren(h('p', { class: 'q-empty' }, tx('emptyRecent')));
    return;
  }
  body.replaceChildren(...tracks.map((t, i) => panelRow(t, tx('playBy', { title: t.title, channel: t.channel }),
    () => playList(tracks, i, tx('recentlyPlayed'), 'recent'))));
  markPlaying();
}

$('#queue-btn').addEventListener('click', () => setPanel(panelShows('queue') ? null : 'queue'));
$('#recent-btn').addEventListener('click', () => setPanel(panelShows('recent') ? null : 'recent'));
for (const name of ['queue', 'recent']) $(`#tab-${name}`).addEventListener('click', () => setPanel(name));
$('#queue .tabs').addEventListener('keydown', (e) => {
  if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
  e.preventDefault();
  setPanel(panelTab === 'queue' ? 'recent' : 'queue');
  $(`#tab-${panelTab}`).focus();
});
$('#close-queue').addEventListener('click', () => {
  const tab = panelTab;
  setPanel(null);
  $(`#${tab}-btn`).focus();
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
  const meta = songMeta(t);
  navigator.mediaSession.metadata = new MediaMetadata({
    title: meta.song,
    artist: meta.artist,
    album: meta.album || 'Ambatune',
    artwork: [
      ...(meta.artwork ? [{ src: meta.artwork, sizes: '512x512', type: 'image/jpeg' }] : []),
      { src: thumb(t.id), sizes: '320x180', type: 'image/jpeg' },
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

/* Discord status (desktop app only) */

const DISCORD_APP_ID = '1583936187373060270';
const invoke = window.__TAURI__?.core?.invoke;
const discordOn = () => localStorage.getItem('discord') !== 'off';
// An override from an older build would point presence at another app; the ID is fixed now.
localStorage.removeItem('discordAppId');
// A dictionary key while things are normal, or the raw error text from the Rust side.
let discordState = 'discordWaiting';
let presenceQueue = Promise.resolve();

function showDiscordStatus() {
  let text;
  if (!invoke) text = tx('discordDesktopOnly');
  else if (!discordOn()) text = tx('discordOff');
  else text = tx('discordStatus', { state: hasString(discordState) ? tx(discordState) : discordState });
  $('#discord-status').textContent = text;
}

// Paused or stopped clears the activity, which is what Discord shows for other players that stop.
async function pushPresence() {
  const t = current();
  const live = t && !audio.paused && !$('#play').classList.contains('loading');
  try {
    if (live && discordOn()) {
      const start = Date.now() - audio.currentTime * 1000;
      const meta = songMeta(t);
      await invoke('discord_update', {
        appId: DISCORD_APP_ID,
        title: meta.song,
        channel: meta.artist,
        thumbnailUrl: meta.artwork || thumb(t.id),
        album: meta.album,
        videoId: t.id,
        startMs: Math.round(start),
        endMs: Math.round(start + duration() * 1000),
      });
      discordState = 'discordConnected';
    } else {
      await invoke('discord_clear');
    }
  } catch (e) {
    discordState = String(e);
  }
  showDiscordStatus();
}

// Calls run one at a time and read the player state when they run, so the last change always wins.
function syncPresence() {
  if (!invoke) return;
  presenceQueue = presenceQueue.then(pushPresence);
}

for (const ev of ['playing', 'pause', 'seeked', 'ended', 'error']) onActive(ev, syncPresence);

/* Motion preference and window chrome */

const systemReducedMotion = matchMedia('(prefers-reduced-motion: reduce)');

// Windows' animation switch shows up as prefers-reduced-motion; Settings can override it either way.
function applyMotion() {
  const choice = localStorage.getItem('motion') || 'system';
  const reduce = choice === 'off' || (choice === 'system' && systemReducedMotion.matches);
  document.documentElement.classList.toggle('reduce-motion', reduce);
}
systemReducedMotion.addEventListener('change', applyMotion);
applyMotion();

// Theme and accent apply as soon as they are picked; theme.js restores them before the next first paint.
function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  localStorage.setItem('theme', theme);
  applyAccent();
  refreshBackground();
}

function setAccent(accent) {
  document.documentElement.dataset.accent = accent;
  localStorage.setItem('accent', accent);
  for (const swatch of document.querySelectorAll('.swatch')) {
    const on = swatch.dataset.accent === accent;
    swatch.setAttribute('aria-checked', String(on));
    swatch.tabIndex = on ? 0 : -1;
  }
  applyAccent();
  showAccentNote();
}

$('#theme').addEventListener('change', () => setTheme($('#theme').value));
$('#accent').addEventListener('click', (e) => {
  const swatch = e.target.closest('.swatch');
  if (swatch) setAccent(swatch.dataset.accent);
});
$('#accent').addEventListener('keydown', (e) => {
  const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
  if (!step) return;
  e.preventDefault();
  const swatches = [...document.querySelectorAll('.swatch')];
  const at = swatches.findIndex((sw) => sw.dataset.accent === document.documentElement.dataset.accent);
  const next = swatches[(at + step + swatches.length) % swatches.length];
  setAccent(next.dataset.accent);
  next.focus();
});
setAccent(document.documentElement.dataset.accent);

$('#nav-back').addEventListener('click', () => {
  if (viewHistory.index > 0) go(viewHistory.stack[--viewHistory.index], true);
});
$('#nav-forward').addEventListener('click', () => {
  if (viewHistory.index < viewHistory.stack.length - 1) go(viewHistory.stack[++viewHistory.index], true);
});

const appWindow = window.__TAURI__?.window?.getCurrentWindow();
// Set up after the title bar, but applyLanguage() relabels its button.
let mini = null;

async function syncMaximized() {
  const max = await appWindow.isMaximized();
  setIcon($('#win-max').firstElementChild, max ? 'win-restore' : 'win-max');
  $('#win-max').setAttribute('aria-label', tx(max ? 'restore' : 'maximize'));
}

if (appWindow) {
  $('#window-controls').hidden = false;
  $('#win-min').addEventListener('click', () => appWindow.minimize());
  $('#win-max').addEventListener('click', () => appWindow.toggleMaximize());
  $('#win-close').addEventListener('click', () => appWindow.close());
  appWindow.onResized(syncMaximized);
  syncMaximized();
}

/* Language */

// Fills static markup from data-i18n attributes and redraws everything built in JS, so a switch needs no reload.
function applyLanguage() {
  document.documentElement.lang = lang();
  for (const el of document.querySelectorAll('[data-i18n]')) el.textContent = tx(el.dataset.i18n);
  for (const el of document.querySelectorAll('[data-i18n-aria]')) el.setAttribute('aria-label', tx(el.dataset.i18nAria));
  for (const el of document.querySelectorAll('[data-i18n-placeholder]')) el.placeholder = tx(el.dataset.i18nPlaceholder);
  for (const el of document.querySelectorAll('[data-i18n-title]')) el.title = tx(el.dataset.i18nTitle);
  updatePlayButton();
  updateRepeatButton();
  setVolume(userVolume);
  showCrossfade();
  showDiscordStatus();
  applySidebar();
  mini?.relabel?.();
  if (appWindow) syncMaximized();
  renderNow();
  renderQueue();
  renderPlaylists();
  if (panelShows('recent')) loadRecentPanel();
  if (state.view) render();
  showAccentNote();
  showLookOutputs();
}

$('#lang').addEventListener('change', () => {
  localStorage.setItem('lang', $('#lang').value);
  applyLanguage();
});

/* Reordering: drag and drop plus Alt+Up/Down, shared by playlist rows and the queue panel */

let dragFrom = null;

// index/count are positions within the reorderable list; move(from, to) applies the change.
function makeReorderable(el, index, count, move) {
  el.draggable = true;
  el.classList.add('reorderable');
  el.addEventListener('dragstart', (e) => {
    dragFrom = index;
    e.dataTransfer.effectAllowed = 'move';
    e.dataTransfer.setData('text/plain', String(index));
    el.classList.add('dragging');
  });
  el.addEventListener('dragend', () => {
    dragFrom = null;
    el.classList.remove('dragging');
    document.querySelectorAll('.drop-before, .drop-after').forEach((x) => x.classList.remove('drop-before', 'drop-after'));
  });
  el.addEventListener('dragover', (e) => {
    if (dragFrom === null) return;
    e.preventDefault();
    const r = el.getBoundingClientRect();
    const before = e.clientY < r.top + r.height / 2;
    el.classList.toggle('drop-before', before);
    el.classList.toggle('drop-after', !before);
  });
  el.addEventListener('dragleave', () => el.classList.remove('drop-before', 'drop-after'));
  el.addEventListener('drop', (e) => {
    e.preventDefault();
    const before = el.classList.contains('drop-before');
    el.classList.remove('drop-before', 'drop-after');
    if (dragFrom === null) return;
    // Index in the list once the dragged item has been taken out.
    const slot = before ? index : index + 1;
    const to = slot > dragFrom ? slot - 1 : slot;
    if (to !== dragFrom) move(dragFrom, to);
  });
  el.addEventListener('keydown', (e) => {
    if (!e.altKey || (e.key !== 'ArrowUp' && e.key !== 'ArrowDown')) return;
    const to = index + (e.key === 'ArrowUp' ? -1 : 1);
    if (to < 0 || to >= count) return;
    e.preventDefault();
    e.stopPropagation();
    move(index, to);
  });
}

// Moves the row at once and puts it back if the server refuses.
async function movePlaylistTrack(view, from, to) {
  const list = view.tracks;
  const shift = (a, b) => list.splice(b, 0, list.splice(a, 1)[0]);
  shift(from, to);
  render();
  document.querySelectorAll('tr.row')[to]?.focus();
  try {
    await api(`/playlists/${view.playlistId}/tracks/order`, { method: 'PUT', body: { from, to } });
  } catch (e) {
    shift(to, from);
    if (state.view === view) render();
    toast(tx('reorderError', { msg: e.message }), 'error');
  }
}

/* Resume where I left off */

let lastSessionSave = 0;

function persistSession() {
  if (!resumeOn() || !current()) return;
  saveSession({
    queue: player.queue, labels: player.labels, order: player.order, pos: player.pos,
    context: player.context, contextKey: player.contextKey, manual: [...player.manual], time: audio.currentTime,
  });
}

onActive('timeupdate', () => {
  if (Date.now() - lastSessionSave < 5000) return;
  lastSessionSave = Date.now();
  persistSession();
});
addEventListener('pagehide', persistSession);

// Loads the saved queue and cues the song at its old position without starting playback.
function restoreSession() {
  if (!resumeOn()) return;
  const s = loadSession();
  if (!s) return;
  Object.assign(player, {
    queue: s.queue, labels: s.labels, order: s.order, pos: s.pos,
    context: s.context || '', contextKey: s.contextKey || '', manual: new Set(s.manual || []),
  });
  const t = current();
  const deck = audio;
  deck.preload = 'metadata';
  deck.dataset.id = t.id;
  deck.src = streamUrl(t);
  deck.addEventListener('loadedmetadata', () => { deck.currentTime = s.time || 0; deck.preload = 'auto'; }, { once: true });
  player.played.add(t.id);
  listenStart(t);
  updateMediaSession(t);
  showQuality(t);
}

/* Hidden songs and channels, offline downloads, sleep timer, sound */

const hidden = createHidden({ api, tx, toast });
const downloads = createDownloads({ api, tx, toast });
const fx = createAudioFx(decks);
let fxSettings = loadFx();

const autoDownloadLiked = () => localStorage.getItem('autoDownload') === 'on';

// Liking can also queue the song for offline use when that setting is on.
async function toggleLike(track) {
  const wasLiked = likes.has(track.id);
  await likes.toggle(track);
  if (!wasLiked && likes.has(track.id) && autoDownloadLiked() && !downloads.status(track.id)) downloads.download(track);
}

function downloadMark(id) {
  const status = downloads.status(id);
  if (!status) return null;
  return h('span', { class: `dl-mark dl-${status}`, title: tx(`dl_${status}`), 'aria-label': tx(`dl_${status}`), role: 'img' }, icon('download'));
}

function downloadsFields() {
  const list = downloads.list();
  return {
    subtitle: tx('downloadsSize', { size: formatBytes(downloads.totalBytes()) }),
    tracks: list.map((d) => d.track),
    extra: { head: tx('dlStatus'), values: list.map((d) => (d.status === 'done' ? formatBytes(d.bytes) : tx(`dl_${d.status}`))) },
  };
}

function openDownloads() {
  go({ type: 'list', kind: 'Downloads', title: tx('downloads'), ...downloadsFields() });
}

function formatBytes(bytes) {
  const mb = (bytes || 0) / (1024 * 1024);
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${mb.toFixed(mb < 10 ? 1 : 0)} MB`;
}

downloads.onChange(() => {
  // Status marks live inside rows, so a visible list redraws when a download changes state.
  if (state.view?.type !== 'list') return;
  if (state.view.kind === 'Downloads') Object.assign(state.view, downloadsFields());
  render();
});

function renderHiddenSettings() {
  const box = $('#hidden-settings');
  const items = hidden.list();
  box.replaceChildren(items.length
    ? h('ul', { class: 'hidden-list' }, items.map((x) => h('li', {},
      h('span', {}, x.kind === 'channel' ? tx('hiddenChannelLabel', { label: x.label }) : x.label),
      h('button', { type: 'button', class: 'btn-ghost', onclick: async () => { await hidden.unhide(x.kind, x.id); renderHiddenSettings(); } }, tx('unhide')))))
    : h('p', { class: 'hint' }, tx('hiddenEmpty')));
}

// Quality badge: codec and bitrate of the stream actually playing.
const formats = new Map();

async function showQuality(t) {
  const key = `${t.id}:${quality()}`;
  if (!formats.has(key)) formats.set(key, api(`/tracks/${encodeURIComponent(t.id)}/format?quality=${quality()}`).catch(() => null));
  const f = await formats.get(key);
  if (current() !== t || !$('#quality-badge')) return;
  if (!f) {
    $('#quality-badge').hidden = true;
    return;
  }
  const el = $('#quality-badge');
  el.textContent = `${f.codec.toUpperCase()} · ${Math.round(f.bitrate_kbps)} kbps`;
  el.title = tx(quality() === 'high' ? 'qualityTipHigh' : 'qualityTipSaver', { khz: Math.round(f.sample_rate / 100) / 10 });
  el.hidden = false;
}

function applyFx() {
  fx.apply(fxSettings);
  const on = fxActive(fxSettings);
  $('#fx-btn').setAttribute('aria-pressed', String(on));
  $('#fx-btn').title = tx(on ? 'fxOn' : 'fxOff');
  $('#fx-btn').setAttribute('aria-label', tx(on ? 'fxOn' : 'fxOff'));
}

// The quick toggle switches between Off and the last preset used (Clarity the first time).
$('#fx-btn').addEventListener('click', () => {
  if (fxActive(fxSettings)) {
    fxSettings = { ...fxSettings, lastPreset: fxSettings.preset === 'off' ? fxSettings.lastPreset : fxSettings.preset, preset: 'off', spatial: false, bass: false, normalize: false, crossfeed: false };
  } else {
    fxSettings = { ...fxSettings, preset: fxSettings.lastPreset || 'clarity' };
  }
  localStorage.setItem('fx', JSON.stringify(fxSettings));
  applyFx();
});
onActive('play', () => fx.resume());

const sleepTimer = createSleepTimer({
  tx,
  onScale: (scale) => {
    sleepScale = scale;
    if (!fade) fx.setLevel(audio, level());
  },
  onExpire: () => audio.pause(),
});

function updateSleepButton() {
  const on = sleepTimer.active();
  $('#sleep-btn').setAttribute('aria-pressed', String(on));
  $('#sleep-btn').setAttribute('aria-label', on ? tx('sleepOnLabel', { left: sleepTimer.label() }) : tx('sleepTimer'));
  $('#sleep-label').textContent = sleepTimer.label();
}
sleepTimer.onChange(updateSleepButton);

$('#sleep-btn').addEventListener('click', () => openMenu($('#sleep-btn'), [
  h('p', { class: 'menu-label', role: 'presentation' }, tx('sleepTimer')),
  ...[15, 30, 45, 60].map((m) => menuItem(tx('sleepMinutes', { n: m }), 'moon', () => sleepTimer.setMinutes(m))),
  menuItem(tx('sleepEndOfTrack'), 'moon', () => sleepTimer.setEndOfTrack()),
  sleepTimer.active() && menuItem(tx('sleepOff'), 'close', () => sleepTimer.off()),
].filter(Boolean)));

/* About and feedback */

const ISSUES = 'https://github.com/mohammadraflyy/ambatune/issues/new';

async function appVersion() {
  return window.__TAURI__?.app ? window.__TAURI__.app.getVersion() : 'web';
}

async function showAbout() {
  $('#about-version').textContent = tx('aboutVersion', { version: await appVersion() });
}

// Opens a prefilled GitHub issue with the versions that matter for a bug report.
async function sendFeedback() {
  const version = await appVersion();
  let health = null;
  try {
    health = await api('/health');
  } catch (e) {
    health = { error: e.message };
  }
  const os = navigator.userAgentData?.platform || navigator.userAgent;
  const body = [
    '**What happened**', '', '', '**What did you expect**', '', '', '**Steps to reproduce**', '1. ', '',
    '---',
    `App: ${version}`,
    `Server: ${health.version || '?'} (yt-dlp ${health.ytdlp || '?'})${health.error ? ` - unreachable: ${health.error}` : ''}`,
    `OS: ${os}`,
  ].join('\n');
  openExternal(`${ISSUES}?title=${encodeURIComponent('[Bug] ')}&body=${encodeURIComponent(body)}`);
}

$('#feedback-btn').addEventListener('click', sendFeedback);

/* Settings page and look (appearance + layout) */

let look = loadLook();

function updateLook(changes) {
  look = { ...look, ...changes };
  saveLook(look);
  applyLook(look);
  showLookOutputs();
}

function refreshBackground() {
  const t = current();
  applyBackground(look, t ? thumb(t.id) : null).then(({ clamped }) => {
    $('#contrast-note').textContent = clamped ? tx('contrastClamped') : '';
  });
}

// Live value labels next to the sliders, and which background options apply to the chosen type.
function showLookOutputs() {
  $('#bg-angle-out').textContent = `${look.bgAngle}°`;
  $('#bg-blur-out').textContent = `${look.bgBlur}px`;
  $('#bg-dim-out').textContent = `${look.bgDim}%`;
  $('#panel-opacity-out').textContent = `${look.panelOpacity}%`;
  $('#ui-scale-out').textContent = `${look.uiScale}%`;
  $('#sidebar-width-out').textContent = `${look.sidebarWidth}px`;
  for (const el of document.querySelectorAll('.bg-opt')) el.hidden = !el.dataset.for.split(' ').includes(look.bgType);
  for (const slider of document.querySelectorAll('#settings-page input[type="range"]')) fill(slider);
}

function showAccentNote() {
  const note = $('#accent-note');
  if (!note) return;
  if (document.documentElement.dataset.accent !== 'custom') {
    note.textContent = '';
    return;
  }
  const hex = localStorage.getItem('accentCustom') || '#1ed760';
  const raw = Math.min(contrast(hex, '#121212'), contrast(hex, '#ffffff'));
  note.textContent = raw < 3 ? tx('accentAdjusted') : '';
}

function fillLook() {
  $('#accent-custom').value = localStorage.getItem('accentCustom') || '#1ed760';
  $('#bg-type').value = look.bgType;
  $('#bg-c1').value = look.bgC1;
  $('#bg-c2').value = look.bgC2;
  $('#bg-angle').value = String(look.bgAngle);
  $('#bg-blur').value = String(look.bgBlur);
  $('#bg-dim').value = String(look.bgDim);
  $('#panel-opacity').value = String(look.panelOpacity);
  $('#radius').value = look.radius;
  $('#ui-scale').value = String(look.uiScale);
  $('#font').value = look.font;
  $('#density').value = look.density;
  $('#sidebar-side').value = look.sidebarSide;
  $('#sidebar-width').value = String(look.sidebarWidth);
  $('#bar-style').value = look.barStyle;
  $('#right-panel').value = look.rightPanel;
  $('#card-size').value = look.cardSize;
  $('#show-quality').checked = look.showQuality;
  $('#show-lyrics').checked = look.showLyricsBtn;
  renderHomeSectionsSetting();
  showLookOutputs();
  showAccentNote();
}

const HOME_SECTION_LABEL = { recent: 'recentlyPlayed', daily: 'dailyMixes', mixes: 'madeForYou', playlists: 'recommendedPlaylists' };

function renderHomeSectionsSetting() {
  const list = look.homeSections;
  const move = (i, d) => {
    const next = list.slice();
    [next[i], next[i + d]] = [next[i + d], next[i]];
    updateLook({ homeSections: next });
    renderHomeSectionsSetting();
    $(`#home-sections li:nth-child(${i + d + 1}) .icon-btn:${d < 0 ? 'first-of-type' : 'last-of-type'}`)?.focus();
  };
  $('#home-sections').replaceChildren(...list.map(([id, shown], i) => {
    const box = h('input', { type: 'checkbox', id: `home-${id}` });
    box.checked = shown;
    box.addEventListener('change', () => updateLook({ homeSections: list.map((x) => (x[0] === id ? [id, box.checked] : x)) }));
    const name = tx(HOME_SECTION_LABEL[id]);
    return h('li', {}, box, h('label', { for: `home-${id}` }, name),
      h('button', { type: 'button', class: 'icon-btn', 'aria-label': tx('moveUp', { name }), disabled: i === 0, onclick: () => move(i, -1) }, icon('back')),
      h('button', { type: 'button', class: 'icon-btn', 'aria-label': tx('moveDown', { name }), disabled: i === list.length - 1, onclick: () => move(i, 1) }, icon('forward')));
  }));
}

$('#accent-custom').addEventListener('input', () => {
  localStorage.setItem('accentCustom', $('#accent-custom').value);
  setAccent('custom');
});

const lookControl = (id, key, read, after) => $(id).addEventListener('input', () => {
  updateLook({ [key]: read($(id)) });
  after?.();
});
lookControl('#bg-type', 'bgType', (el) => el.value, refreshBackground);
lookControl('#bg-c1', 'bgC1', (el) => el.value, refreshBackground);
lookControl('#bg-c2', 'bgC2', (el) => el.value, refreshBackground);
lookControl('#bg-angle', 'bgAngle', (el) => Number(el.value), refreshBackground);
lookControl('#bg-dim', 'bgDim', (el) => Number(el.value), refreshBackground);
lookControl('#panel-opacity', 'panelOpacity', (el) => Number(el.value), refreshBackground);
lookControl('#bg-blur', 'bgBlur', (el) => Number(el.value));
// Re-baking the blurred image is the expensive part, so it waits until the slider is let go.
$('#bg-blur').addEventListener('change', async () => {
  if (look.bgType === 'image') await reblurBackgroundImage(look.bgBlur);
  refreshBackground();
});
lookControl('#radius', 'radius', (el) => el.value);
lookControl('#ui-scale', 'uiScale', (el) => Number(el.value));
lookControl('#font', 'font', (el) => el.value);
lookControl('#density', 'density', (el) => el.value);
lookControl('#sidebar-side', 'sidebarSide', (el) => el.value);
lookControl('#sidebar-width', 'sidebarWidth', (el) => Number(el.value));
lookControl('#bar-style', 'barStyle', (el) => el.value);
lookControl('#right-panel', 'rightPanel', (el) => el.value);
lookControl('#card-size', 'cardSize', (el) => el.value);
lookControl('#show-quality', 'showQuality', (el) => el.checked);
lookControl('#show-lyrics', 'showLyricsBtn', (el) => el.checked);
for (const id of ['#bg-type', '#radius', '#font', '#density', '#sidebar-side', '#bar-style', '#right-panel', '#card-size']) {
  // Selects fire "change" rather than "input" in some engines; both lead to the same update.
  $(id).addEventListener('change', () => $(id).dispatchEvent(new Event('input')));
}

$('#bg-pick').addEventListener('click', () => $('#bg-file').click());
$('#bg-file').addEventListener('change', async () => {
  const file = $('#bg-file').files[0];
  $('#bg-file').value = '';
  if (!file) return;
  try {
    await saveBackgroundImage(file, look.bgBlur);
    updateLook({ bgType: 'image' });
    $('#bg-type').value = 'image';
    refreshBackground();
  } catch (e) {
    toast(tx('bgImageError', { msg: e.message }), 'error');
  }
});

// Sidebar width: drag the edge or use the arrow keys on it; the icon rail keeps its own width.
(() => {
  const handle = $('#sidebar-resizer');
  const clamp = (w) => Math.max(220, Math.min(480, Math.round(w)));
  const scale = () => look.uiScale / 100;
  handle.addEventListener('pointerdown', (e) => {
    handle.setPointerCapture(e.pointerId);
    handle.classList.add('dragging');
    const startX = e.clientX;
    const start = look.sidebarWidth;
    const sign = look.sidebarSide === 'right' ? -1 : 1;
    const onMove = (ev) => {
      const w = clamp(start + (sign * (ev.clientX - startX)) / scale());
      document.documentElement.style.setProperty('--side-width', `${w}px`);
      handle.setAttribute('aria-valuenow', String(w));
    };
    const onUp = (ev) => {
      handle.removeEventListener('pointermove', onMove);
      handle.classList.remove('dragging');
      updateLook({ sidebarWidth: clamp(start + (sign * (ev.clientX - startX)) / scale()) });
    };
    handle.addEventListener('pointermove', onMove);
    handle.addEventListener('pointerup', onUp, { once: true });
  });
  handle.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    const grow = (e.key === 'ArrowRight') === (look.sidebarSide === 'left');
    updateLook({ sidebarWidth: clamp(look.sidebarWidth + (grow ? 20 : -20)) });
  });
  handle.setAttribute('aria-valuemin', '220');
  handle.setAttribute('aria-valuemax', '480');
  handle.setAttribute('aria-valuenow', String(look.sidebarWidth));
})();

const settingsPage = $('#settings-page');

function parkSettingsPage() {
  if (settingsPage.parentElement === document.body) return;
  settingsPage.hidden = true;
  document.body.append(settingsPage);
}

function renderSettings(root, view) {
  $('#main').style.setProperty('--tint', 'var(--panel)');
  root.append(settingsPage);
  settingsPage.hidden = false;
  $('.updates-web').hidden = !!window.__TAURI__?.updater;
  fillSettings();
  settingsShell.refresh(view.section);
}

function openSettings(section) {
  if (state.view?.type === 'settings') settingsShell.refresh(section);
  else go({ type: 'settings', section });
}

// Keys each section owns in localStorage, for "Reset this section" and "Reset all settings".
const SECTION_STORAGE = {
  appearance: ['theme', 'accent', 'accentCustom', 'motion'],
  layout: ['sidebar'],
  playback: ['crossfade', 'autoplay', 'resume', 'quality'],
  sound: ['fx'],
  library: ['autoDownload'],
  window: ['closeToTray'],
  discord: ['discord'],
  language: ['lang'],
  about: ['server'],
};

async function resetSection(name) {
  for (const key of SECTION_STORAGE[name] || []) localStorage.removeItem(key);
  if (SECTION_KEYS[name]) {
    const defaults = Object.fromEntries(SECTION_KEYS[name].map((k) => [k, LOOK_DEFAULTS[k]]));
    updateLook(defaults);
    if (name === 'appearance') await clearBackgroundImage();
  }
  if (name === 'appearance') {
    setTheme('dark');
    setAccent('green');
    applyMotion();
  }
  if (name === 'layout') applySidebar();
  if (name === 'sound') {
    fxSettings = loadFx();
    applyFx();
  }
  if (name === 'window') setCloseToTray(true);
  if (name === 'discord') syncPresence();
  if (name === 'language') applyLanguage();
  if (name === 'about') reloadServerData();
  refreshBackground();
  fillSettings();
}

const settingsShell = initSettingsPage({
  h, tx, page: settingsPage,
  confirmReset: (text) => confirmDialog(tx('resetTitle'), text, tx('reset')),
  onReset: (name) => resetSection(name),
  onResetAll: async () => {
    for (const name of Object.keys(SECTION_STORAGE)) await resetSection(name);
    toast(tx('resetDone'));
  },
});

$('#open-settings').addEventListener('click', () => openSettings());
$('#titlebar-settings').addEventListener('click', () => openSettings());
document.addEventListener('keydown', (e) => {
  if (e.ctrlKey && e.key === ',') {
    e.preventDefault();
    openSettings();
  } else if (e.key === 'Escape' && state.view?.type === 'settings' && !document.querySelector('dialog[open]')
    && !(e.target instanceof Element && e.target.closest('input, select, textarea, .menu'))) {
    e.preventDefault();
    if (viewHistory.index > 0) go(viewHistory.stack[--viewHistory.index], true);
    else go({ type: 'home' });
  }
});

/* Start */

document.querySelectorAll('[data-icon]').forEach((el) => setIcon(el, el.dataset.icon));
$('#nav-home').addEventListener('click', () => go({ type: 'home' }));
$('#nav-recent').addEventListener('click', openRecent);
$('#nav-downloads').addEventListener('click', openDownloads);
$('#nav-stats').addEventListener('click', () => openStats());

/* Sidebar collapse */

const narrow = matchMedia('(max-width: 900px)');

// Below 900px the sidebar is always the icon rail, so the toggle only exists above that width.
function applySidebar() {
  const collapsed = localStorage.getItem('sidebar') === 'collapsed';
  const rail = collapsed || narrow.matches;
  $('#app').classList.toggle('rail', rail);
  const toggle = $('#sidebar-toggle');
  toggle.disabled = narrow.matches;
  toggle.setAttribute('aria-expanded', String(!rail));
  toggle.title = tx(rail ? 'expandLibrary' : 'collapseLibrary');
}

function toggleSidebar() {
  if (narrow.matches) return;
  const collapsed = localStorage.getItem('sidebar') === 'collapsed';
  localStorage.setItem('sidebar', collapsed ? 'expanded' : 'collapsed');
  applySidebar();
}

$('#sidebar-toggle').addEventListener('click', toggleSidebar);
narrow.addEventListener('change', applySidebar);
document.addEventListener('keydown', (e) => {
  if (!e.ctrlKey || e.altKey || e.metaKey || e.key.toLowerCase() !== 'b') return;
  if (e.target instanceof Element && e.target.closest('input, textarea, select, [contenteditable]')) return;
  e.preventDefault();
  toggleSidebar();
});

setVolume(Number(localStorage.getItem('volume') ?? 1));
applyLook(look);
applyAccent();
// The saved sidebar width applies without the width animation on startup.
$('#app').style.transition = 'none';
applyLanguage();
requestAnimationFrame(() => $('#app').style.removeProperty('transition'));
restoreSession();
renderNow();
updatePlayButton();
updateProgress();
loadPlaylists();
likes.onChange(() => {
  updateLikeButton();
  renderPlaylists();
  // The Liked Songs page lists what the server has; reload it after a like or unlike.
  if (state.view?.kind === 'Liked' && state.view.tracks) runLoad(state.view);
});
likes.load();
hidden.load();
downloads.load();
applyFx();
updateSleepButton();
refreshBackground();
if (look.rightPanel !== 'closed') setPanel(look.rightPanel);
go({ type: 'home' });
mini = initMiniPlayer({ appWindow, button: $('#mini-btn'), tx, setIcon });
initShortcuts({
  h,
  tx,
  actions: {
    seek: (d) => { if (current()) audio.currentTime = Math.max(0, Math.min(duration(), audio.currentTime + d)); },
    prev,
    next: () => next('user'),
    volume: (d) => setVolume(Math.round(Math.max(0, Math.min(1, userVolume + d)) * 100) / 100),
    mute: () => $('#mute').click(),
    focusSearch: () => { $('#search-input').focus(); $('#search-input').select(); },
    lyrics: () => $('#lyrics-btn').click(),
    queue: () => $('#queue-btn').click(),
    like: () => { if (current()) toggleLike(current()); },
  },
});
