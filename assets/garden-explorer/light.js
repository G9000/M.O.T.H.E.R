// Apply the Garden's saved light or dark choice before the page paints.
const root = document.documentElement;

/** @param {boolean} morning */
function lighting(morning) {
  root.dataset.light = morning ? 'morning' : 'dusk';
  const toggle = document.getElementById('light');
  if (!toggle) return;
  toggle.title = morning ? 'Switch to dark mode' : 'Switch to light mode';
  toggle.setAttribute('aria-label', toggle.title);
}

function saved() {
  try {
    return localStorage.getItem('garden-light') === 'morning';
  } catch {
    return false;
  }
}

lighting(saved());
document.addEventListener('DOMContentLoaded', () => {
  lighting(root.dataset.light === 'morning');
  document.getElementById('light')?.addEventListener('click', () => {
    lighting(root.dataset.light !== 'morning');
    try {
      localStorage.setItem('garden-light', root.dataset.light ?? 'dusk');
    } catch {
      // The choice still applies to this tab.
    }
  });
});
