const icon = path => `<svg viewBox="0 0 24 24" width="21" height="21" aria-hidden="true"
  fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round">
  <path d="${path}"/></svg>`;
const book = icon('M12 6Q7 3 2 4v15q5-1 10 1 5-2 10-1V4q-5-1-10 2v14 M5 8q2-.2 4 .6 M15 8.6q2-.8 4-.6');
const menu = icon('M3 6h18 M3 12h18 M3 18h18');
const close = icon('M6 6l12 12M18 6 6 18');
const left = icon('m15 5-7 7 7 7');
const right = icon('m9 5 7 7-7 7');

export const controls = `
  <canvas class="sg-view" tabindex="0" aria-label="Garden walk. Walk with W A S D, look with the arrow keys or drag. L opens memories. Escape opens the Garden menu."></canvas>
  <div class="sg-nav">
    <button data-action="find" aria-label="Memories" title="Memories · L" aria-keyshortcuts="L" aria-expanded="false" aria-controls="pond-find">${book}</button>
    <button data-action="menu" aria-label="Garden menu" title="Garden menu · Esc" aria-keyshortcuts="Escape" aria-expanded="false" aria-controls="pond-menu">${menu}</button>
  </div>
  <div class="sg-hint" aria-hidden="true">WASD to walk <span>·</span> Drag to look</div>
  <div class="sg-touch" role="group" aria-label="Walk and turn">
    <button data-key="w" aria-label="Walk forward">${icon('m5 15 7-7 7 7')}</button>
    <button data-key="left" aria-label="Turn left">${left}</button>
    <button data-key="right" aria-label="Turn right">${right}</button>
    <button data-key="s" aria-label="Walk backward">${icon('m5 9 7 7 7-7')}</button>
  </div>
  <section class="sg-panel sg-menu" id="pond-menu" aria-label="Garden menu" hidden>
    <div class="sg-row"><h2>Garden</h2><button data-action="resume" aria-label="Close menu">${close}</button></div>
    <p data-ui="warning" role="alert" hidden></p>
    <h3>Go to</h3>
    <div class="sg-places" data-ui="places"></div>
    <label class="sg-light">Time of day <select data-ui="light"></select></label>
    <div class="sg-destinations">
      <button data-action="gallery">Photos &amp; recordings</button>
      <button data-action="exit">Reading room</button>
    </div>
    <details>
      <summary>Controls</summary>
      <p>Walk with WASD. Hold Shift for a brisker pace. Drag or use the arrow keys to look around.</p>
      <p>On touchscreens, hold the arrows to walk or turn. Swipe the view to look around.</p>
      <p>Select a memory plant or press Enter to visit it. Choose Inspect and drag to rotate. L opens memories and Esc closes the current view.</p>
    </details>
  </section>
  <section class="sg-panel sg-find" id="pond-find" aria-label="Memories" hidden>
    <div class="sg-row"><h2>Memories</h2><button data-action="close" aria-label="Close memories">${close}</button></div>
    <div data-ui="scope"></div>
    <div class="sg-choices">
      <label>Location<select data-ui="place"></select></label>
      <label>Kind<select data-ui="kind"></select></label>
      <label>Order by<select data-ui="basis"><option value="recorded">Recorded date</option><option value="event">Event date</option></select></label>
      <label>Month<select data-ui="date"></select></label>
    </div>
    <label class="sg-check"><input type="checkbox" data-ui="pinned"> Pinned only</label>
    <div class="sg-row sg-pager">
      <button data-action="back" aria-label="Previous memories">${left}</button>
      <span data-ui="total" role="status"></span>
      <button data-action="more" aria-label="Next memories">${right}</button>
    </div>
    <div class="sg-list" data-ui="list" role="group" aria-label="Visit a memory"></div>
  </section>
  <section class="sg-caption sg-panel" aria-label="Selected memory" hidden>
    <div class="sg-row"><h2 data-ui="title" aria-live="polite"></h2><button data-action="deselect" aria-label="Close memory">${close}</button></div>
    <div data-ui="species"></div>
    <div class="sg-row sg-tools">
      <button data-action="prev" aria-label="Previous memory">${left}</button>
      <button data-action="read">Read</button>
      <button data-action="inspect">Inspect</button>
      <button data-action="pair" hidden>Companion</button>
      <button data-action="next" aria-label="Next memory">${right}</button>
    </div>
  </section>
`;
