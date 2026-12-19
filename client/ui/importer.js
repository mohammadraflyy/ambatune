// "Import playlist": from a Spotify / Apple Music / Deezer / YouTube link, or from pasted text or a CSV/TXT export.
// The server runs the import as a job; this dialog starts it, shows progress, and can let it finish in the background.
const SERVICES = [
  [/(^|\.)spotify\.(com|link)$/, 'Spotify'],
  [/(^|\.)music\.apple\.com$/, 'Apple Music'],
  [/(^|\.)deezer\.(com|page\.link)$/, 'Deezer'],
  [/(^|\.)music\.youtube\.com$/, 'YouTube Music'],
  [/(^|\.)(youtube\.com|youtu\.be)$/, 'YouTube'],
];

function serviceOf(text) {
  let host;
  try {
    host = new URL(text.trim()).hostname.toLowerCase();
  } catch {
    return null;
  }
  return SERVICES.find(([re]) => re.test(host))?.[1] ?? '';
}

export function initPlaylistImport({ h, tx, api, toast, onImported }) {
  let tab = 'link';
  let job = null;
  let timer = 0;
  let fileText = '';

  const title = h('h2', { id: 'import-title' });
  const tabLink = h('button', { type: 'button', role: 'tab', class: 'tab', id: 'import-tab-link', 'aria-controls': 'import-link' });
  const tabText = h('button', { type: 'button', role: 'tab', class: 'tab', id: 'import-tab-text', 'aria-controls': 'import-text' });
  const tabs = h('div', { class: 'tabs import-tabs', role: 'tablist' }, tabLink, tabText);

  const urlLabel = h('label', { for: 'import-url' });
  const url = h('input', { id: 'import-url', type: 'url', autocomplete: 'off', placeholder: 'https://open.spotify.com/playlist/…' });
  const detected = h('p', { class: 'hint import-detected', 'aria-live': 'polite' });
  const urlHint = h('p', { class: 'hint' });
  const linkPanel = h('div', { id: 'import-link', role: 'tabpanel', 'aria-labelledby': 'import-tab-link' }, urlLabel, url, detected, urlHint);

  const textLabel = h('label', { for: 'import-lines' });
  const lines = h('textarea', { id: 'import-lines', rows: '7', spellcheck: 'false' });
  const fileInput = h('input', { type: 'file', accept: '.csv,.txt,text/csv,text/plain', class: 'sr-only', id: 'import-file', tabindex: '-1' });
  const fileButton = h('button', { type: 'button', class: 'btn-ghost', onclick: () => fileInput.click() });
  const fileName = h('span', { class: 'hint import-file-name' });
  const nameLabel = h('label', { for: 'import-name' });
  const name = h('input', { id: 'import-name', autocomplete: 'off', maxlength: '100' });
  const textPanel = h('div', { id: 'import-text', role: 'tabpanel', 'aria-labelledby': 'import-tab-text', hidden: true },
    textLabel, lines, h('div', { class: 'import-file' }, fileButton, fileInput, fileName), nameLabel, name);

  const error = h('p', { class: 'field-error', hidden: true, role: 'alert' });
  const cancel = h('button', { type: 'button', class: 'btn-ghost' });
  const submit = h('button', { type: 'submit', class: 'btn-primary' });
  const actions = h('div', { class: 'dialog-actions' }, cancel, submit);

  const status = h('p', { class: 'import-status', 'aria-live': 'polite' });
  const bar = h('progress', { class: 'import-progress', max: '1', value: '0' });
  const result = h('div', { class: 'import-result' });
  const progressView = h('div', { class: 'import-progress-view', hidden: true }, status, bar, result);

  const form = h('form', { method: 'dialog' }, title, tabs, linkPanel, textPanel, progressView, error, actions);
  const dialog = h('dialog', { id: 'import-dialog', 'aria-labelledby': 'import-title' }, form);
  document.body.append(dialog);

  let backgroundToast = null;

  function setTab(next) {
    tab = next;
    for (const [btn, panel, key] of [[tabLink, linkPanel, 'link'], [tabText, textPanel, 'text']]) {
      btn.setAttribute('aria-selected', String(tab === key));
      btn.tabIndex = tab === key ? 0 : -1;
      panel.hidden = tab !== key;
    }
  }

  function showDetected() {
    const service = serviceOf(url.value);
    detected.textContent = url.value.trim() === '' ? '' : service ? tx('importDetected', { service }) : tx('importUnknownLink');
  }

  function progressText(j) {
    if (j.status === 'parsing' || !j.total) return tx('importReading');
    return tx('importMatching', { done: j.matched + j.unmatched.length, total: j.total });
  }

  function stopPolling() {
    clearInterval(timer);
    timer = 0;
  }

  function finish(j) {
    stopPolling();
    job = null;
    backgroundToast?.remove();
    backgroundToast = null;
    onImported(j.playlist);
    if (!dialog.open) {
      toast(tx('importDone', { name: j.playlist.name, matched: j.matched, total: j.total }), 'info');
      return;
    }
    if (!j.unmatched.length && !j.truncated) {
      dialog.close();
      return;
    }
    // Keep the dialog open to list what couldn't be matched.
    status.textContent = tx('importDone', { name: j.playlist.name, matched: j.matched, total: j.total });
    bar.value = 1;
    bar.max = 1;
    result.replaceChildren();
    if (j.truncated) result.append(h('p', { class: 'hint' }, tx('importTruncated', { n: j.total })));
    if (j.unmatched.length) {
      const text = j.unmatched.map((u) => (u.artist ? `${u.artist} - ${u.title}` : u.title)).join('\n');
      result.append(h('details', { class: 'import-unmatched' },
        h('summary', {}, tx('importUnmatched', { n: j.unmatched.length })),
        h('pre', {}, text),
        h('button', { type: 'button', class: 'btn-ghost', onclick: () => navigator.clipboard.writeText(text).then(() => toast(tx('copied')), (e) => toast(tx('copyError', { msg: e.message }), 'error')) }, tx('copyList'))));
    }
    cancel.textContent = tx('close');
    submit.hidden = true;
  }

  function fail(message) {
    stopPolling();
    job = null;
    backgroundToast?.remove();
    backgroundToast = null;
    if (!dialog.open) {
      toast(tx('importFailed', { msg: message }), 'error');
      return;
    }
    progressView.hidden = true;
    tabs.hidden = false;
    setTab(tab);
    error.textContent = message;
    error.hidden = false;
    submit.hidden = false;
    submit.disabled = false;
    cancel.textContent = tx('cancel');
  }

  async function poll() {
    if (!job) return;
    let j;
    try {
      j = await api(`/imports/${encodeURIComponent(job)}`);
    } catch (e) {
      fail(e.message);
      return;
    }
    if (j.status === 'done') finish(j);
    else if (j.status === 'error') fail(j.error || tx('importFailedGeneric'));
    else {
      status.textContent = progressText(j);
      bar.max = Math.max(1, j.total || 1);
      bar.value = j.matched + j.unmatched.length;
      if (backgroundToast) backgroundToast.firstElementChild.textContent = progressText(j);
    }
  }

  async function start() {
    error.hidden = true;
    const body = tab === 'link' ? { url: url.value.trim() } : { text: lines.value.trim() || fileText, name: name.value.trim() || undefined };
    if (tab === 'link' ? !body.url : !body.text) {
      error.textContent = tx(tab === 'link' ? 'importNeedLink' : 'importNeedText');
      error.hidden = false;
      return;
    }
    submit.disabled = true;
    try {
      job = (await api('/imports', { method: 'POST', body })).job_id;
    } catch (e) {
      submit.disabled = false;
      // 422: the link was understood but can't be read; text or a CSV export still works.
      error.textContent = e.status === 422 ? `${e.message} ${tx('importUseText')}` : e.message;
      error.hidden = false;
      return;
    }
    tabs.hidden = true;
    linkPanel.hidden = true;
    textPanel.hidden = true;
    progressView.hidden = false;
    result.replaceChildren();
    status.textContent = tx('importReading');
    bar.removeAttribute('value');
    submit.hidden = true;
    cancel.textContent = tx('cancel');
    timer = setInterval(poll, 1000);
  }

  tabLink.addEventListener('click', () => setTab('link'));
  tabText.addEventListener('click', () => setTab('text'));
  tabs.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    setTab(tab === 'link' ? 'text' : 'link');
    (tab === 'link' ? tabLink : tabText).focus();
  });
  url.addEventListener('input', showDetected);
  fileInput.addEventListener('change', async () => {
    const file = fileInput.files[0];
    if (!file) return;
    fileText = await file.text();
    fileName.textContent = file.name;
    if (!name.value) name.value = file.name.replace(/\.(csv|txt)$/i, '');
  });
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    start();
  });
  cancel.addEventListener('click', async () => {
    if (job) {
      const id = job;
      stopPolling();
      job = null;
      api(`/imports/${encodeURIComponent(id)}`, { method: 'DELETE' }).catch((err) => toast(tx('importFailed', { msg: err.message }), 'error'));
    }
    dialog.close();
  });
  // Closing with Esc while a job runs leaves it running; a toast keeps showing its progress.
  dialog.addEventListener('close', () => {
    if (!job || backgroundToast) return;
    backgroundToast = h('div', { class: 'toast', role: 'status' }, h('span', {}, status.textContent));
    document.querySelector('#toasts').append(backgroundToast);
  });

  return {
    // Copy is filled on every open so it follows the current language.
    open() {
      if (job) {
        backgroundToast?.remove();
        backgroundToast = null;
        dialog.showModal();
        return;
      }
      title.textContent = tx('importPlaylist');
      tabLink.textContent = tx('importFromLink');
      tabText.textContent = tx('importFromText');
      urlLabel.textContent = tx('playlistLink');
      urlHint.textContent = tx('importLinkHint');
      textLabel.textContent = tx('importLinesLabel');
      lines.placeholder = tx('importLinesPlaceholder');
      fileButton.textContent = tx('importChooseFile');
      nameLabel.textContent = tx('importNameLabel');
      cancel.textContent = tx('cancel');
      submit.textContent = tx('import');
      url.value = '';
      lines.value = '';
      name.value = '';
      fileText = '';
      fileName.textContent = '';
      detected.textContent = '';
      error.hidden = true;
      progressView.hidden = true;
      tabs.hidden = false;
      submit.hidden = false;
      submit.disabled = false;
      setTab('link');
      dialog.showModal();
    },
  };
}
