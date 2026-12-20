// Appearance and layout preferences ("look"): applied as attributes and CSS variables on <html>.
// theme.js applies the cheap parts before first paint; this module owns the rest (background, custom accent).
export const LOOK_DEFAULTS = {
  bgType: 'none', bgC1: '#1d3557', bgC2: '#0b0b0b', bgAngle: 160, bgDim: 40, bgBlur: 0, panelOpacity: 85,
  radius: 'normal', uiScale: 100, font: 'inter', density: 'comfortable',
  sidebarSide: 'left', sidebarWidth: 300, barStyle: 'standard', rightPanel: 'closed',
  homeSections: [['recent', true], ['daily', true], ['mixes', true], ['playlists', true]],
  cardSize: 'medium', showQuality: true, showLyricsBtn: true,
};

export const SECTION_KEYS = {
  appearance: ['bgType', 'bgC1', 'bgC2', 'bgAngle', 'bgDim', 'bgBlur', 'panelOpacity', 'radius', 'uiScale', 'font', 'density'],
  layout: ['sidebarSide', 'sidebarWidth', 'barStyle', 'rightPanel', 'homeSections', 'cardSize', 'showQuality', 'showLyricsBtn'],
};

export function loadLook() {
  try {
    return { ...LOOK_DEFAULTS, ...JSON.parse(localStorage.getItem('look') || '{}') };
  } catch {
    return { ...LOOK_DEFAULTS };
  }
}

export function saveLook(look) {
  localStorage.setItem('look', JSON.stringify(look));
}

/* Contrast */

const channel = (c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const rgbOf = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const hexOf = (rgb) => `#${rgb.map((v) => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, '0')).join('')}`;
const luminance = (hex) => { const [r, g, b] = rgbOf(hex).map((v) => channel(v / 255)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
export const contrast = (a, b) => { const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };
const mix = (a, b, t) => hexOf(rgbOf(a).map((v, i) => v + (rgbOf(b)[i] - v) * t));

// Moves a colour toward white (or black) in small steps until it reaches the wanted contrast with `against`.
function reach(hex, against, target, toward) {
  let c = hex;
  for (let i = 1; i <= 20 && contrast(c, against) < target; i++) c = mix(hex, toward, i / 20);
  return c;
}

// A custom accent gets a shade for dark surfaces and one for light surfaces, each readable as text (4.5:1),
// plus black or white text for buttons filled with it.
export function deriveAccent(hex) {
  const dark = reach(hex, '#121212', 4.5, '#ffffff');
  const light = reach(hex, '#ffffff', 4.5, '#000000');
  const onText = (bg) => (contrast(bg, '#000000') >= contrast(bg, '#ffffff') ? '#000000' : '#ffffff');
  return { dark, light, onDark: onText(dark), onLight: onText(light), adjusted: dark !== hex || light !== hex, raw: Math.min(contrast(hex, '#121212'), contrast(hex, '#ffffff')) };
}

export function applyAccent() {
  const root = document.documentElement;
  if (root.dataset.accent !== 'custom') {
    for (const v of ['--accent-dark', '--accent-light', '--on-accent']) root.style.removeProperty(v);
    return null;
  }
  const a = deriveAccent(localStorage.getItem('accentCustom') || '#1ed760');
  root.style.setProperty('--accent-dark', a.dark);
  root.style.setProperty('--accent-light', a.light);
  root.style.setProperty('--on-accent', root.dataset.theme === 'light' ? a.onLight : a.onDark);
  return a;
}

/* Background */

// The darkest text the panels must keep readable; the worst-case backdrop is pure white (dark themes) or black (light).
const PANEL = { dark: '#121212', black: '#000000', light: '#ffffff' };
const MUTED = { dark: '#b3b3b3', black: '#b3b3b3', light: '#595959' };

// Highest transparency that keeps muted text at 4.5:1 whatever image sits behind the panel.
export function safePanelOpacity(theme, wanted, dim) {
  const panel = PANEL[theme] || PANEL.dark;
  const worst = theme === 'light' ? '#000000' : '#ffffff';
  const behind = mix(worst, panel, dim / 100);
  for (let o = wanted; o <= 100; o += 1) {
    if (contrast(MUTED[theme] || MUTED.dark, mix(behind, panel, o / 100)) >= 4.5) return o;
  }
  return 100;
}

/* Image storage: one processed image in IndexedDB, never on the server */

function db() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open('ambatune', 1);
    req.onupgradeneeded = () => req.result.createObjectStore('blobs');
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function idb(mode, fn) {
  const d = await db();
  return new Promise((resolve, reject) => {
    const tx = d.transaction('blobs', mode);
    const req = fn(tx.objectStore('blobs'));
    tx.oncomplete = () => { d.close(); resolve(req?.result); };
    tx.onerror = () => { d.close(); reject(tx.error); };
  });
}

const getBlob = (key) => idb('readonly', (s) => s.get(key));
const putBlob = (key, blob) => idb('readwrite', (s) => s.put(blob, key));
export const clearBackgroundImage = () => idb('readwrite', (s) => { s.delete('bg-original'); return s.delete('bg-current'); });

// Downscales to at most 1920px and bakes the blur in once, since live CSS blur is costly without a GPU.
async function bake(source, blurPx) {
  const bitmap = await createImageBitmap(source);
  const scale = Math.min(1, 1920 / Math.max(bitmap.width, bitmap.height));
  const canvas = new OffscreenCanvas(Math.round(bitmap.width * scale), Math.round(bitmap.height * scale));
  const ctx = canvas.getContext('2d');
  if (blurPx) {
    ctx.filter = `blur(${blurPx}px)`;
    // Drawing slightly larger hides the soft transparent edge a blur leaves around the image.
    const pad = blurPx * 2;
    ctx.drawImage(bitmap, -pad, -pad, canvas.width + pad * 2, canvas.height + pad * 2);
  } else {
    ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  }
  bitmap.close();
  return canvas.convertToBlob({ type: 'image/jpeg', quality: 0.85 });
}

export async function saveBackgroundImage(file, blurPx) {
  const original = await bake(file, 0);
  await putBlob('bg-original', original);
  await putBlob('bg-current', blurPx ? await bake(original, blurPx) : original);
}

export async function reblurBackgroundImage(blurPx) {
  const original = await getBlob('bg-original');
  if (original) await putBlob('bg-current', blurPx ? await bake(original, blurPx) : original);
}

// "Current song's cover": a small blurred copy per song, kept for the last few songs only.
const coverCache = new Map();

async function coverBackground(url, blurPx) {
  const key = `${url}|${blurPx}`;
  if (coverCache.has(key)) return coverCache.get(key);
  const img = new Image();
  img.crossOrigin = 'anonymous';
  img.src = url;
  await img.decode();
  const canvas = document.createElement('canvas');
  canvas.width = 320;
  canvas.height = 180;
  const ctx = canvas.getContext('2d');
  ctx.filter = `blur(${Math.max(blurPx, 8) / 3}px)`;
  ctx.drawImage(img, -16, -16, 352, 212);
  const data = canvas.toDataURL('image/jpeg', 0.8);
  coverCache.set(key, data);
  if (coverCache.size > 8) coverCache.delete(coverCache.keys().next().value);
  return data;
}

let imageUrl = null;

// Paints the single background layer. coverUrl is the current song's thumbnail, used by the "cover" type.
export async function applyBackground(look, coverUrl) {
  const root = document.documentElement;
  const layer = document.getElementById('backdrop');
  const on = look.bgType !== 'none';
  root.classList.toggle('has-backdrop', on);
  const theme = root.dataset.theme || 'dark';
  const opacity = on ? safePanelOpacity(theme, look.panelOpacity, look.bgDim) : 100;
  root.style.setProperty('--panel-opacity', `${opacity}%`);
  root.style.setProperty('--backdrop-dim', `${look.bgDim}%`);
  let image = 'none';
  let color = look.bgC1;
  if (look.bgType === 'gradient') image = `linear-gradient(${look.bgAngle}deg, ${look.bgC1}, ${look.bgC2})`;
  else if (look.bgType === 'image') {
    const blob = await getBlob('bg-current');
    if (imageUrl) URL.revokeObjectURL(imageUrl);
    imageUrl = blob ? URL.createObjectURL(blob) : null;
    image = imageUrl ? `url("${imageUrl}")` : 'none';
    color = '#000';
  } else if (look.bgType === 'cover') {
    color = '#000';
    if (coverUrl) {
      try {
        image = `url("${await coverBackground(coverUrl, look.bgBlur)}")`;
      } catch {
        // A thumbnail that fails to load leaves the plain dimmed colour behind the panels.
        image = 'none';
      }
    }
  }
  if (look.bgType !== 'image' && imageUrl) {
    URL.revokeObjectURL(imageUrl);
    imageUrl = null;
  }
  layer.style.backgroundColor = on ? color : '';
  layer.style.backgroundImage = on ? image : '';
  return { opacity, clamped: on && opacity > look.panelOpacity };
}

/* Everything else is attributes and variables */

export function applyLook(look) {
  const root = document.documentElement;
  root.dataset.radius = look.radius;
  root.dataset.font = look.font;
  root.dataset.density = look.density;
  root.dataset.side = look.sidebarSide;
  root.dataset.bar = look.barStyle;
  root.dataset.cards = look.cardSize;
  root.style.setProperty('--ui-scale', String(look.uiScale / 100));
  root.style.setProperty('--side-width', `${look.sidebarWidth}px`);
  root.classList.toggle('hide-quality', !look.showQuality);
  root.classList.toggle('hide-lyrics-btn', !look.showLyricsBtn);
}
