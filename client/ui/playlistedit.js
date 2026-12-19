// "Edit details" for a user playlist: name, description and an optional cover image.
const MAX_COVER = 2 * 1024 * 1024;
const COVER_TYPES = ['image/png', 'image/jpeg', 'image/webp'];

export function initPlaylistEditor({ h, tx, api, server, onSaved }) {
  let playlist = null;
  let file = null;
  let removeCover = false;

  const title = h('h2', { id: 'edit-title' });
  const preview = h('div', { class: 'cover edit-cover' });
  const choose = h('button', { type: 'button', class: 'btn-ghost' });
  const remove = h('button', { type: 'button', class: 'btn-ghost' });
  const picker = h('input', { type: 'file', accept: COVER_TYPES.join(','), class: 'sr-only', tabindex: '-1' });
  const nameLabel = h('label', { for: 'edit-name' });
  const name = h('input', { id: 'edit-name', maxlength: '100', required: true, autocomplete: 'off' });
  const descLabel = h('label', { for: 'edit-desc' });
  const desc = h('textarea', { id: 'edit-desc', rows: '3', maxlength: '300' });
  const error = h('p', { class: 'field-error', hidden: true, role: 'alert' });
  const cancel = h('button', { type: 'button', class: 'btn-ghost', onclick: () => dialog.close() });
  const save = h('button', { type: 'submit', class: 'btn-primary' });
  const form = h('form', { method: 'dialog' },
    title,
    h('div', { class: 'edit-grid' },
      h('div', { class: 'edit-cover-col' }, preview, choose, remove, picker),
      h('div', { class: 'edit-fields' }, nameLabel, name, descLabel, desc)),
    error,
    h('div', { class: 'dialog-actions' }, cancel, save));
  const dialog = h('dialog', { id: 'edit-dialog', 'aria-labelledby': 'edit-title' }, form);
  document.body.append(dialog);

  function showPreview(src) {
    preview.replaceChildren(src ? h('img', { src, alt: '', width: 180, height: 180 }) : h('span', { class: 'initial' }, (name.value || '?').charAt(0).toUpperCase()));
    remove.hidden = !src;
  }

  choose.addEventListener('click', () => picker.click());
  picker.addEventListener('change', () => {
    const picked = picker.files[0];
    picker.value = '';
    if (!picked) return;
    if (!COVER_TYPES.includes(picked.type) || picked.size > MAX_COVER) {
      error.textContent = tx('coverInvalid');
      error.hidden = false;
      return;
    }
    error.hidden = true;
    file = picked;
    removeCover = false;
    showPreview(URL.createObjectURL(picked));
  });
  remove.addEventListener('click', () => {
    file = null;
    removeCover = true;
    showPreview(null);
  });

  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    error.hidden = true;
    save.disabled = true;
    try {
      const body = { name: name.value.trim(), description: desc.value.trim() || null };
      await api(`/playlists/${playlist.id}`, { method: 'PUT', body });
      if (file) {
        // The cover endpoint takes the raw image bytes, not JSON.
        const res = await fetch(`${server()}/playlists/${playlist.id}/cover`, { method: 'PUT', headers: { 'Content-Type': file.type }, body: file });
        if (!res.ok) throw new Error((await res.json().catch(() => null))?.error || tx('serverReplied', { status: res.status }));
      } else if (removeCover && playlist.has_cover) {
        await api(`/playlists/${playlist.id}/cover`, { method: 'DELETE' });
      }
      dialog.close();
      onSaved(playlist.id);
    } catch (err) {
      error.textContent = err.message;
      error.hidden = false;
    }
    save.disabled = false;
  });

  return {
    open(p, coverSrc) {
      playlist = p;
      file = null;
      removeCover = false;
      title.textContent = tx('editDetails');
      choose.textContent = tx('chooseCover');
      remove.textContent = tx('removeCover');
      nameLabel.textContent = tx('playlistName');
      descLabel.textContent = tx('description');
      cancel.textContent = tx('cancel');
      save.textContent = tx('save');
      name.value = p.name;
      desc.value = p.description || '';
      error.hidden = true;
      showPreview(coverSrc);
      dialog.showModal();
      name.focus();
    },
  };
}
