// Loaded blocking in <head> so the saved theme is in place before the first paint.
document.documentElement.dataset.theme = localStorage.getItem('theme') || 'dark';
document.documentElement.dataset.accent = localStorage.getItem('accent') || 'green';
