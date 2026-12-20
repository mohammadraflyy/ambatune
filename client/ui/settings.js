// The Settings page shell: category navigation, search by label, and the reset buttons.
// The individual controls keep their own handlers in app.js; this only moves around and filters them.
export function initSettingsPage({ h, tx, page, onReset, onResetAll, confirmReset }) {
  const nav = page.querySelector('#settings-nav');
  const search = page.querySelector('#settings-search');
  const sections = [...page.querySelectorAll('.settings-section')];
  const empty = page.querySelector('#settings-empty');

  // Labels are i18n'd, so the navigation is rebuilt from the section headings each time it's shown.
  function buildNav() {
    nav.replaceChildren(...sections.map((section) => h('button', {
      type: 'button', 'data-target': section.dataset.section,
      onclick: () => {
        section.scrollIntoView({ block: 'start' });
        markCurrent(section.dataset.section);
      },
    }, section.querySelector('h2').textContent)));
  }

  function markCurrent(name) {
    for (const b of nav.children) b.setAttribute('aria-current', String(b.dataset.target === name));
  }

  function filter() {
    const q = search.value.trim().toLowerCase();
    let any = false;
    for (const section of sections) {
      const title = section.querySelector('h2').textContent.toLowerCase();
      let shown = 0;
      for (const item of section.querySelectorAll('.setting')) {
        const match = !q || title.includes(q) || item.textContent.toLowerCase().includes(q)
          || [...item.querySelectorAll('option')].some((o) => o.textContent.toLowerCase().includes(q));
        item.hidden = !match;
        if (match) shown += 1;
      }
      const sectionShown = !q || shown > 0 || title.includes(q);
      section.hidden = !sectionShown;
      nav.querySelector(`[data-target="${section.dataset.section}"]`)?.toggleAttribute('hidden', !sectionShown);
      if (sectionShown) any = true;
    }
    empty.hidden = any;
  }

  search.addEventListener('input', filter);
  for (const section of sections) {
    section.querySelector('.reset-section')?.addEventListener('click', async () => {
      if (await confirmReset(tx('resetSectionConfirm', { section: section.querySelector('h2').textContent }))) onReset(section.dataset.section);
    });
  }
  page.querySelector('#reset-all').addEventListener('click', async () => {
    if (await confirmReset(tx('resetAllConfirm'))) onResetAll();
  });

  return {
    // Called when the page is shown (and after a language change) to refresh labels and the filter.
    refresh(section) {
      buildNav();
      filter();
      markCurrent(section || sections[0].dataset.section);
      if (section) page.querySelector(`[data-section="${section}"]`)?.scrollIntoView({ block: 'start' });
    },
  };
}
