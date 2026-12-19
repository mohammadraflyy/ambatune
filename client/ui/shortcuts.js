// Global keyboard shortcuts and the "Keyboard shortcuts" dialog that lists them.
// Space (play/pause) and Ctrl+B (sidebar) are handled in app.js; they are listed here too.
const LIST = [
  ['Space', 'scPlayPause'],
  ['← / →', 'scSeek'],
  ['Ctrl + ← / →', 'scPrevNext'],
  ['↑ / ↓', 'scVolume'],
  ['M', 'scMute'],
  ['Ctrl + K  /  /', 'scSearch'],
  ['L', 'scLyrics'],
  ['Q', 'scQueue'],
  ['Ctrl + B', 'scSidebar'],
  ['Alt + Shift + B', 'scLike'],
  ['?', 'scHelp'],
];

// Text fields and dialogs keep every key; menus, tabs and lists keep the arrow keys for moving around.
const TYPING = 'input, textarea, select, [contenteditable], dialog';
const ARROW_OWNERS = '.menu, [role="tablist"], [role="radiogroup"], tr.row, .q-row, .slider';

export function initShortcuts({ h, tx, actions }) {
  const dialog = h('dialog', { id: 'shortcuts', 'aria-labelledby': 'shortcuts-title' });
  document.body.append(dialog);

  function openHelp() {
    dialog.replaceChildren(
      h('h2', { id: 'shortcuts-title' }, tx('shortcutsTitle')),
      h('table', { class: 'shortcuts-table' }, h('tbody', {}, LIST.map(([keys, label]) => h('tr', {},
        h('td', {}, h('kbd', {}, keys)), h('td', {}, tx(label)))))),
      h('div', { class: 'dialog-actions' }, h('button', { type: 'button', class: 'btn-primary', onclick: () => dialog.close() }, tx('close'))));
    dialog.showModal();
  }

  document.addEventListener('keydown', (e) => {
    if (e.defaultPrevented || e.metaKey) return;
    const target = e.target instanceof Element ? e.target : null;
    if (target?.closest(TYPING)) return;
    const key = e.key;
    if (key.startsWith('Arrow') && target?.closest(ARROW_OWNERS)) return;
    let handled = true;
    if (e.altKey && e.shiftKey && key.toLowerCase() === 'b') actions.like();
    else if (e.altKey) handled = false;
    else if (e.ctrlKey && key === 'ArrowLeft') actions.prev();
    else if (e.ctrlKey && key === 'ArrowRight') actions.next();
    else if ((e.ctrlKey && key.toLowerCase() === 'k') || (!e.ctrlKey && key === '/')) actions.focusSearch();
    else if (e.ctrlKey) handled = false;
    else if (key === 'ArrowLeft') actions.seek(-5);
    else if (key === 'ArrowRight') actions.seek(5);
    else if (key === 'ArrowUp') actions.volume(0.05);
    else if (key === 'ArrowDown') actions.volume(-0.05);
    else if (key === 'm' || key === 'M') actions.mute();
    else if (key === 'l' || key === 'L') actions.lyrics();
    else if (key === 'q' || key === 'Q') actions.queue();
    else if (key === '?') openHelp();
    else handled = false;
    if (handled) e.preventDefault();
  });

  return { openHelp };
}
