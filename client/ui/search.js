// Recent searches: the last 10 queries, offered in a dropdown while the empty search box has focus.
const KEY = 'searchHistory';
const LIMIT = 10;

function read() {
  try {
    const list = JSON.parse(localStorage.getItem(KEY) || '[]');
    return Array.isArray(list) ? list.filter((q) => typeof q === 'string') : [];
  } catch {
    return [];
  }
}

const write = (list) => localStorage.setItem(KEY, JSON.stringify(list));

export function initSearchHistory({ h, tx, icon, form, input, onPick }) {
  const box = h('div', { class: 'search-history', id: 'search-history', hidden: true });
  form.append(box);
  input.setAttribute('aria-controls', 'search-history');

  function hide() {
    box.hidden = true;
    input.setAttribute('aria-expanded', 'false');
  }

  function show() {
    const list = read();
    if (input.value !== '' || !list.length) {
      hide();
      return;
    }
    box.replaceChildren(
      h('p', { class: 'menu-label' }, tx('recentSearches')),
      ...list.map((q) => h('div', { class: 'sh-row' },
        h('button', { type: 'button', class: 'sh-item', onclick: () => { input.value = q; hide(); onPick(q); } }, icon('clock'), h('span', {}, q)),
        h('button', { type: 'button', class: 'icon-btn sh-remove', 'aria-label': tx('removeSearch', { q }), onclick: () => { write(read().filter((x) => x !== q)); show(); input.focus(); } }, icon('close')))),
      h('button', { type: 'button', class: 'sh-clear', onclick: () => { write([]); hide(); input.focus(); } }, tx('clearSearches')));
    box.hidden = false;
    input.setAttribute('aria-expanded', 'true');
  }

  input.addEventListener('focus', show);
  input.addEventListener('input', show);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') hide();
    else if (e.key === 'ArrowDown' && !box.hidden) {
      e.preventDefault();
      box.querySelector('.sh-item')?.focus();
    }
  });
  // Close once focus leaves the search box and its dropdown, but not while moving between them.
  form.addEventListener('focusout', (e) => {
    if (!form.contains(e.relatedTarget)) hide();
  });

  return {
    add(q) {
      write([q, ...read().filter((x) => x !== q)].slice(0, LIMIT));
      hide();
    },
  };
}
