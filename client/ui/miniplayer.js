// Mini player: the same window shrunk to the player bar and kept on top of other windows.
const MINI = { width: 380, height: 150 };
const NORMAL_MIN = { width: 800, height: 560 };

export function initMiniPlayer({ appWindow, button, tx, setIcon }) {
  if (!appWindow) {
    button.hidden = true;
    return { active: () => false };
  }
  const { LogicalSize, PhysicalSize, PhysicalPosition } = window.__TAURI__.dpi;
  let saved = null;

  function label() {
    const on = saved !== null;
    button.setAttribute('aria-pressed', String(on));
    button.setAttribute('aria-label', tx(on ? 'miniExit' : 'miniEnter'));
    button.title = tx(on ? 'miniExit' : 'miniEnter');
    setIcon(button.firstElementChild, on ? 'mini-exit' : 'mini');
  }

  async function enter() {
    saved = {
      maximized: await appWindow.isMaximized(),
      position: await appWindow.outerPosition(),
      size: await appWindow.innerSize(),
    };
    if (saved.maximized) await appWindow.unmaximize();
    document.documentElement.classList.add('mini');
    setDragRegions(true);
    await appWindow.setMinSize(new LogicalSize(MINI.width, MINI.height));
    await appWindow.setSize(new LogicalSize(MINI.width, MINI.height));
    await appWindow.setAlwaysOnTop(true);
    label();
  }

  // Puts back the size, position and maximized state from before the mini player.
  async function exit() {
    const before = saved;
    saved = null;
    await appWindow.setAlwaysOnTop(false);
    await appWindow.setMinSize(new LogicalSize(NORMAL_MIN.width, NORMAL_MIN.height));
    await appWindow.setSize(new PhysicalSize(before.size.width, before.size.height));
    await appWindow.setPosition(new PhysicalPosition(before.position.x, before.position.y));
    if (before.maximized) await appWindow.maximize();
    document.documentElement.classList.remove('mini');
    setDragRegions(false);
    label();
  }

  // The title bar is hidden in mini mode, so the empty parts of the player bar move the window instead.
  function setDragRegions(on) {
    for (const el of document.querySelectorAll('.player, .player .now, .player .controls, .player .buttons, .player .progress, .player .extras')) {
      el.toggleAttribute('data-tauri-drag-region', on);
    }
  }

  button.addEventListener('click', () => (saved ? exit() : enter()));
  label();
  return { active: () => saved !== null, relabel: label };
}
