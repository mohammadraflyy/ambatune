// In-app updates through the Tauri updater, plus errors from the bundled server.
import { lang } from './i18n.js';

export const STRINGS = {
  en: {
    available: 'Ambatune {version} is available',
    updateNow: 'Update now',
    later: 'Later',
    dialogTitle: 'Update to Ambatune {version}',
    noNotes: 'No release notes.',
    install: 'Download & update',
    downloading: 'Downloading…',
    installing: 'Installing, Ambatune will restart…',
    failed: 'Update failed: {msg}',
    section: 'Updates',
    version: 'Version {version}',
    check: 'Check for updates',
    checking: 'Checking…',
    upToDate: 'You have the latest version.',
    checkFailed: 'Could not check for updates: {msg}',
    dismiss: 'Dismiss',
  },
};

const t = (key, vars = {}) =>
  (STRINGS[lang()]?.[key] ?? STRINGS.en[key]).replace(/\{(\w+)\}/g, (_, name) => vars[name] ?? '');

const tauri = window.__TAURI__;
const SIX_HOURS = 6 * 60 * 60 * 1000;

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

function toast(message, kind, ...actions) {
  const box = document.getElementById('toasts');
  const node = el('div', { className: `toast ${kind}`, role: kind === 'error' ? 'alert' : 'status' }, el('span', {}, message));
  const dismiss = el('button', { type: 'button', className: 'btn-ghost', textContent: t('dismiss'), onclick: () => node.remove() });
  node.append(...actions, dismiss);
  box.append(node);
  return node;
}

let banner = null;

function showBanner(update) {
  banner?.remove();
  const open = el('button', { type: 'button', className: 'btn-primary', textContent: t('updateNow') });
  banner = toast(t('available', { version: update.version }), 'info', open);
  open.addEventListener('click', () => {
    banner.remove();
    openDialog(update);
  });
}

function openDialog(update) {
  const notes = el('p', { textContent: update.body?.trim() || t('noNotes') });
  notes.style.cssText = 'white-space: pre-wrap; max-height: 40vh; overflow-y: auto;';
  const bar = el('progress', { hidden: true });
  bar.style.cssText = 'width: 100%; margin-top: 16px; accent-color: var(--accent);';
  const status = el('p', { className: 'hint', role: 'status' });
  const later = el('button', { type: 'button', className: 'btn-ghost', textContent: t('later') });
  const install = el('button', { type: 'button', className: 'btn-primary', textContent: t('install') });
  const title = el('h2', { id: 'update-title', textContent: t('dialogTitle', { version: update.version }) });
  const dialog = el('dialog', {}, title, notes, bar, status, el('div', { className: 'dialog-actions' }, later, install));
  dialog.setAttribute('aria-labelledby', 'update-title');
  dialog.addEventListener('close', () => dialog.remove());
  later.addEventListener('click', () => dialog.close());

  install.addEventListener('click', async () => {
    install.disabled = later.disabled = true;
    bar.hidden = false;
    status.className = 'hint';
    status.textContent = t('downloading');
    let total = 0;
    let done = 0;
    try {
      await update.downloadAndInstall((event) => {
        if (event.event === 'Started') {
          total = event.data.contentLength ?? 0;
          if (total) bar.max = total;
        } else if (event.event === 'Progress') {
          done += event.data.chunkLength;
          if (total) bar.value = done;
        } else if (event.event === 'Finished') {
          status.textContent = t('installing');
        }
      });
      // Windows exits during install and the installer restarts the app; this covers the other platforms.
      await tauri.process.relaunch();
    } catch (e) {
      bar.hidden = true;
      status.className = 'field-error';
      status.textContent = t('failed', { msg: String(e) });
      install.disabled = later.disabled = false;
    }
  });

  document.body.append(dialog);
  dialog.showModal();
}

async function check() {
  const update = await tauri.updater.check();
  if (update) showBanner(update);
  return update;
}

async function addSettingsSection() {
  const actions = document.querySelector('#settings-form .dialog-actions');
  if (!actions) return;
  const status = el('p', { className: 'hint', role: 'status' });
  const button = el('button', { type: 'button', className: 'btn-ghost', textContent: t('check') });
  const version = el('span', { textContent: t('version', { version: await tauri.app.getVersion() }) });
  button.addEventListener('click', async () => {
    button.disabled = true;
    status.className = 'hint';
    status.textContent = t('checking');
    try {
      const update = await check();
      status.textContent = update ? t('available', { version: update.version }) : t('upToDate');
    } catch (e) {
      status.className = 'hint field-error';
      status.textContent = t('checkFailed', { msg: String(e) });
    }
    button.disabled = false;
  });
  const section = el('section', { id: 'updates' },
    el('h3', { className: 'settings-sub', textContent: t('section') }),
    el('div', { className: 'switch-row' }, version, button),
    status);
  actions.before(section);
}

function watchServer() {
  const show = (message) => message && toast(message, 'error');
  tauri.core.invoke('server_error').then(show);
  tauri.event.listen('server-error', (e) => show(e.payload));
}

if (tauri?.updater) {
  watchServer();
  addSettingsSection();
  // Automatic checks stay quiet: offline or no release yet is not worth a toast.
  const quietCheck = () => check().catch(() => {});
  setTimeout(quietCheck, 10_000);
  setInterval(quietCheck, SIX_HOURS);
}
