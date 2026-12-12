const icon = path => `<svg viewBox="0 0 24 24" width="21" height="21" aria-hidden="true"
  fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round">
  <path d="${path}"/></svg>`;
const book = icon('M12 6Q7 3 2 4v15q5-1 10 1 5-2 10-1V4q-5-1-10 2v14 M5 8q2-.2 4 .6 M15 8.6q2-.8 4-.6');
const menu = icon('M3 6h18 M3 12h18 M3 18h18');
const close = icon('M6 6l12 12M18 6 6 18');
const left = icon('m15 5-7 7 7 7');
const right = icon('m9 5 7 7-7 7');
const glass = icon('M18 10a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0Zm-2 5.5 5 5M7 10h7m-3.5-3.5v7');
const pin = icon('M20 10c0 5-8 12-8 12S4 15 4 10a8 8 0 1 1 16 0ZM15 10a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z');
const tag = icon('M3 4a1 1 0 0 1 1-1h8l9 9-9 9-9-9ZM9 8a1 1 0 1 1-2 0 1 1 0 0 1 2 0Z');
const flower = `<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d="M12 18C5 17 3 13 2 7c4 1 7 3 10 8 3-5 6-7 10-8-1 6-3 10-10 11Z"/>
  <path d="M7.5 10c.8-3.1 2.1-5.7 4.5-8 2.3 2.3 3.6 4.9 4.5 8M4 19c4 2 12 2 16 0"/>
</svg>`;
const keyboard=icon('M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2M6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M8 15.5h8');
export const controls = `
  <canvas class="sg-view" tabindex="0" aria-label="Garden walk. Walk with W A S D, look with the arrow keys or drag. L opens memories. E visits a nearby memory. Hold E near the statue to greet M.O.T.H.E.R. H toggles titles. F toggles scenery only. Home returns to the entrance. Escape opens the garden menu."></canvas>
  <div class="sg-markers" data-ui="markers" role="group" aria-label="Nearby memories"></div>
  <div class="sg-goal" data-ui="goal" hidden></div>
  <button type="button" class="sg-greet" data-ui="greet" aria-label="Hold to greet M.O.T.H.E.R" aria-live="polite" aria-keyshortcuts="E" hidden>
    <span class="sg-ask">Hold <kbd>E</kbd> to greet</span><span class="sg-lit">The pearl glows</span>
    <strong>M.O.T.H.E.R</strong>
  </button>
  <div class="sg-bar">
  <button class="sg-where" data-action="where" aria-controls="eden-menu" aria-expanded="false" title="Garden locations">
    ${pin}<span data-ui="here">Garden entrance</span>${icon('m6 9 6 6 6-6')}
  </button>
  <div class="sg-nav">
    <button data-action="labels" aria-label="Hide memory titles" aria-keyshortcuts="H" title="Hide memory titles · H" aria-pressed="true">${tag}<span>Labels</span></button>
    <button data-action="find" aria-label="Memories" title="Memories · L" aria-keyshortcuts="L" aria-expanded="false" aria-controls="eden-find">${book}<span>Memories</span></button>
    <button data-action="menu" aria-label="Garden menu" title="Garden menu · Esc" aria-keyshortcuts="Escape" aria-expanded="false" aria-controls="eden-menu">${menu}</button>
  </div>
  </div>
  <div class="sg-hints">
    <button data-action="help" aria-controls="eden-help" aria-expanded="false" aria-keyshortcuts="?" title="Controls · ?">${keyboard} Controls</button>
    <span class="sg-hint">Click to walk <i></i> Drag to look <i></i> Select a memory to read</span>
  </div>
  <div class="sg-stick" data-ui="stick" role="group" aria-label="Move">
    <span aria-hidden="true"></span>
    <button data-key="w" aria-label="Walk forward">${icon('m5 15 7-7 7 7')}</button>
    <button data-key="a" aria-label="Step left">${left}</button>
    <button data-key="d" aria-label="Step right">${right}</button>
    <button data-key="s" aria-label="Walk backward">${icon('m5 9 7 7 7-7')}</button>
  </div>
  <section class="sg-panel sg-help" id="eden-help" aria-label="Controls" hidden>
    <div class="sg-row"><h2>Controls</h2><button data-action="done" aria-label="Close controls">${close}</button></div>
    <p>Click a path to walk. Drag to look. On touchscreens, slide the thumbstick and swipe to look.</p>
    <div class="sg-shortcuts">
      <div>Walk <span><kbd>W</kbd><kbd>A</kbd><kbd>S</kbd><kbd>D</kbd></span></div>
      <div>Look around <span><kbd>←</kbd><kbd>↑</kbd><kbd>↓</kbd><kbd>→</kbd></span></div>
      <div>Walk faster <kbd>Shift</kbd></div>
      <div>Zoom <kbd>Scroll</kbd></div>
      <div>Visit or read memory <kbd>E</kbd></div>
      <div>Greet M.O.T.H.E.R at the statue <span>Hold <kbd>E</kbd></span></div>
      <div>Toggle memory titles <kbd>H</kbd></div>
      <div>Scenery only <kbd>F</kbd></div>
      <div>Open memories <kbd>L</kbd></div>
      <div>Return to entrance <kbd>Home</kbd></div>
      <div>Stop or close <kbd>Esc</kbd></div>
    </div>
    <label>Walking speed <output data-ui="paceValue"></output>
      <input type="range" min="50" max="175" step="5" value="100" data-ui="pace"></label>
    <label>Look sensitivity <output data-ui="turnValue"></output>
      <input type="range" min="25" max="200" step="5" value="100" data-ui="turn"></label>
    <label class="sg-check"><input type="checkbox" data-ui="reverse"> Invert vertical drag</label>
    <label class="sg-check"><input type="checkbox" data-ui="tap" checked> Click or tap to walk</label>
    <label class="sg-check"><input type="checkbox" data-ui="marks" checked> Show memory markers</label>
    <div class="sg-row"><button data-action="defaults">Reset controls</button><button data-action="home">Back to entrance</button></div>
  </section>
  <section class="sg-panel sg-menu" id="eden-menu" aria-label="Garden menu" hidden>
    <div class="sg-row"><h2>Garden</h2><button data-action="resume" aria-label="Close menu">${close}</button></div>
    <p data-ui="warning" role="alert" hidden></p>
    <h3>Garden locations · this page</h3>
    <div class="sg-places" data-ui="places"></div>
    <button type="button" class="sg-court" data-action="court">Statue court <small>M.O.T.H.E.R</small>${right}</button>
    <label class="sg-light">Time of day <select data-ui="light"></select></label>
    <button class="sg-scenery" data-action="scenery" aria-keyshortcuts="F">Scenery only <kbd>F</kbd><small>Tap or press Esc to return</small></button>
    <div class="sg-destinations">
      <button data-action="gallery">Photos &amp; recordings</button>
      <button data-action="exit">Reading room</button>
    </div>
    <button data-action="setup" class="sg-setup">${keyboard} Controls</button>
  </section>
  <section class="sg-panel sg-find" id="eden-find" aria-label="Memories" hidden>
    <div class="sg-row"><h2>Memories</h2><button data-action="close" aria-label="Close memories">${close}</button></div>
    <input data-ui="search" class="sg-search" type="search" placeholder="Search titles or #tags" aria-label="Search memories by title or tag" autocomplete="off">
    <div data-ui="scope"></div>
    <details class="sg-filters"><summary>Filters and dates</summary><div class="sg-choices">
      <label>Location<select data-ui="place"></select></label>
      <label>Kind<select data-ui="kind"></select></label>
      <label>Order by<select data-ui="basis"><option value="recorded">Recorded date</option><option value="event">Event date</option></select></label>
      <label>Month<select data-ui="date"></select></label>
    </div>
    <label class="sg-check"><input type="checkbox" data-ui="pinned"> Pinned only</label></details>
    <div class="sg-row sg-pager">
      <button data-action="back" aria-label="Previous memories">${left}</button>
      <span data-ui="total" role="status"></span>
      <button data-action="more" aria-label="Next memories">${right}</button>
    </div>
    <div class="sg-list" data-ui="list" role="group" aria-label="Visit a memory"></div>
  </section>
  <section class="sg-caption sg-panel" aria-label="Selected memory" hidden>
    <div class="sg-summary">
      <div class="sg-emblem">${flower}</div>
      <div class="sg-identity">
        <div class="sg-kind"><span data-ui="kindLine"></span><span data-ui="dateLine"></span></div>
        <h2 data-ui="title" aria-live="polite"></h2>
        <div class="sg-botany"><span data-ui="species"></span> · <span data-ui="site"></span></div>
      </div>
      <button data-action="deselect" aria-label="Close memory">${close}</button>
    </div>
    <div class="sg-row sg-tools">
      <button data-action="prev" aria-label="Previous memory">${left}</button>
      <button data-action="read">${book} Read</button>
      <button data-action="inspect">${glass} <span data-ui="inspectLabel">Inspect</span></button>
      <button data-action="pair" hidden>Companion</button>
      <button data-action="next" aria-label="Next memory">${right}</button>
    </div>
  </section>
  <div class="sg-specimen" aria-hidden="true">
    <span data-ui="bloom"></span><span data-ui="gardenPlace"></span>
  </div>
`;
