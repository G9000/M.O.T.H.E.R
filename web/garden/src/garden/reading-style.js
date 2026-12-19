const sizes = [15, 16, 17, 18, 19, 20, 22, 24];

export function recall(key, fallback) {
  try {
    return localStorage.getItem(key) ?? fallback;
  } catch {
    return fallback;
  }
}

export function keep(key, value) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Preferences still work for this tab when storage is unavailable.
  }
}

export function readingStyle(page) {
  const saved = Number(recall('garden-reader-size', '19'));
  let size = sizes.includes(saved) ? saved : 19;
  let sans = recall('garden-reader-face', 'sans') !== 'serif';
  let roomy = recall('garden-reader-spacing', '') === 'roomy';

  function apply() {
    if (!page) return;
    page.style.setProperty('--rsize', size + 'px');
    page.toggleAttribute('data-sans', sans);
    page.toggleAttribute('data-roomy', roomy);
    for (const menu of page.querySelectorAll('.rtype')) {
      menu.querySelector('output').textContent = size + ' px';
      menu.querySelector('[data-size="-1"]').disabled = size === sizes[0];
      menu.querySelector('[data-size="1"]').disabled = size === sizes.at(-1);
      for (const button of menu.querySelectorAll('[data-face]'))
        button.setAttribute('aria-pressed', String(sans === (button.dataset.face === 'sans')));
      menu.querySelector('[data-spacing]').setAttribute('aria-pressed', String(roomy));
    }
  }
  apply();

  function controls() {
    return `<details class="rtype">
      <summary title="Text appearance" aria-label="Aa · Text appearance">Aa</summary>
      <div class="type-options">
        <div class="rscale" role="group" aria-label="Text size">
          <span>Size</span>
          <button data-size="-1" aria-label="A− Smaller text" ${size === sizes[0] ? 'disabled' : ''}>A−</button>
          <output aria-label="Current text size">${size} px</output>
          <button data-size="1" aria-label="A+ Larger text" ${size === sizes.at(-1) ? 'disabled' : ''}>A+</button>
        </div>
        <div class="rface" role="group" aria-label="Typeface">
          <button data-face="serif" aria-pressed="${!sans}">Serif</button>
          <button data-face="sans" aria-pressed="${sans}">Sans serif</button>
        </div>
        <button data-spacing aria-pressed="${roomy}">Extra line spacing</button>
      </div>
    </details>`;
  }

  function change(button) {
    if (!button || button.disabled) return;
    const { size: delta, face, spacing } = button.dataset;
    if (delta) {
      size = sizes[sizes.indexOf(size) + Number(delta)] ?? size;
      keep('garden-reader-size', String(size));
    } else if (face) {
      sans = face === 'sans';
      keep('garden-reader-face', face);
    } else if (spacing !== undefined) {
      roomy = !roomy;
      keep('garden-reader-spacing', roomy ? 'roomy' : 'standard');
    } else return;
    apply();
    if (button.disabled) button.closest('.rscale').querySelector('button:enabled').focus();
  }
  return { controls, change };
}
