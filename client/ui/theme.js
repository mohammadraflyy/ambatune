// Loaded blocking in <head> so the saved theme and layout are in place before the first paint.
// The background image and custom accent shades need more work and are applied by appearance.js.
(() => {
  const root = document.documentElement;
  root.dataset.theme = localStorage.getItem('theme') || 'dark';
  root.dataset.accent = localStorage.getItem('accent') || 'green';
  let look = {};
  try {
    look = JSON.parse(localStorage.getItem('look') || '{}') || {};
  } catch {
    look = {};
  }
  root.dataset.radius = look.radius || 'normal';
  root.dataset.font = look.font || 'inter';
  root.dataset.density = look.density || 'comfortable';
  root.dataset.side = look.sidebarSide || 'left';
  root.dataset.bar = look.barStyle || 'standard';
  root.dataset.cards = look.cardSize || 'medium';
  root.style.setProperty('--ui-scale', String((look.uiScale || 100) / 100));
  root.style.setProperty('--side-width', `${look.sidebarWidth || 300}px`);
})();
