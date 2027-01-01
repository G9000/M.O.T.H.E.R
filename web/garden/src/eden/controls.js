const icon = path => `<svg viewBox="0 0 24 24" width="21" height="21" aria-hidden="true"
  fill="none" stroke="currentColor" stroke-width="1.55" stroke-linecap="round" stroke-linejoin="round">
  <path d="${path}"/></svg>`;
const book = icon('M12 6Q7 3 2 4v15q5-1 10 1 5-2 10-1V4q-5-1-10 2v14 M5 8q2-.2 4 .6 M15 8.6q2-.8 4-.6');
const menu = icon('M3 6h18 M3 12h18 M3 18h18');
const close = icon('M6 6l12 12M18 6 6 18');
const left = icon('m15 5-7 7 7 7');
const right = icon('m9 5 7 7-7 7');
const glass = icon('M18 10a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0Zm-2 5.5 5 5M7 10h7m-3.5-3.5v7');
const search = icon('M20 20l-5.2-5.2M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0');
const link = icon('m9 15 6-6M7 11l-2 2a4.25 4.25 0 1 0 6 6l2-2M11 7l2-2a4.25 4.25 0 1 1 6 6l-2 2');
const tag = icon('M3 4a1 1 0 0 1 1-1h8l9 9-9 9-9-9ZM9 8a1 1 0 1 1-2 0 1 1 0 0 1 2 0Z');
const butterfly=icon('M12 11C9 6 4 3 2 4c-1 2 1 7 4 9-3 2-1 5 1 6l-.5 2.5C9 20 11 17 12 14c1 3 3 6 5.5 7.5L17 19c2-1 4-4 1-6 3-2 5-7 4-9-2-1-7 2-10 7Zm0 0v5m-2-12 2 5 2-5');
const keyboard=icon('M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2M6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M8 15.5h8');
export const controls = `
  <canvas class="sg-view" tabindex="0" aria-label="Garden walk. Walk with W A S D, look with the arrow keys or drag. P explores the endless paths. G follows the butterfly. Q asks about memories. L opens memories. C explores connections. E visits a nearby memory. Hold E near the statue to greet M.O.T.H.E.R. H toggles titles. F toggles scenery only. Home returns to the entrance. Escape opens the garden menu."></canvas>
  <div class="sg-markers" data-ui="markers" role="group" aria-label="Nearby memories"></div>
  <div class="sg-goal" data-ui="goal" hidden></div>
  <button type="button" class="sg-greet" data-ui="greet" aria-label="Hold to greet M.O.T.H.E.R" aria-live="polite" aria-keyshortcuts="E" hidden>
    <span class="sg-ask">Hold <kbd>E</kbd> to greet</span><span class="sg-lit">The pearl glows</span>
    <strong>M.O.T.H.E.R</strong>
  </button>
  <div class="sg-bar">
  <button class="sg-where" data-action="where" aria-controls="eden-menu" aria-expanded="false" title="Garden locations">
    <span data-ui="here">Garden entrance</span>${icon('m6 9 6 6 6-6')}
  </button>
  <div class="sg-nav">
    <button data-action="today" aria-label="Today" title="Today">${icon('M4 5h16v15H4zM8 3v4m8-4v4M4 10h16m-12 5h3')}<span>Today</span></button>
    <button data-action="ask" aria-label="Ask the Garden" aria-keyshortcuts="Q /" title="Ask the Garden · Q" aria-haspopup="dialog" aria-controls="ask">${search}<span>Ask <kbd>Q</kbd></span></button>
    <button data-action="find" aria-label="Memories" title="Memories · L" aria-keyshortcuts="L" aria-expanded="false" aria-controls="eden-find">${icon('M8 6h13M8 12h13M8 18h13M3 6h.5M3 12h.5M3 18h.5')}<span>Memories</span></button>
    <button data-action="room" aria-label="Reading room" title="Open the Reading room">${book}<span>Reading room</span></button>
    <button data-action="menu" aria-label="Garden menu" title="Garden menu · Esc" aria-keyshortcuts="Escape" aria-expanded="false" aria-controls="eden-menu">${menu}</button>
  </div>
  </div>
  <div class="sg-hints">
    <button data-action="help" aria-controls="eden-help" aria-expanded="false" aria-keyshortcuts="?" title="Controls · ?">${keyboard} Controls</button>
    <span class="sg-hint">Click to walk <i></i> Drag to look <i></i> Select a memory to read</span>
  </div>
  <button type="button" class="sg-invitation" data-action="wander" title="Visit up to three memories · G" aria-keyshortcuts="G" hidden>
    ${butterfly}<span>Follow the butterfly</span><kbd>G</kbd>
  </button>
  <div class="sg-trail" data-ui="trail" hidden>
    <button data-action="trail" aria-keyshortcuts="P">
      ${icon('M4 21c15-5 19-8 10-10S3 7 13 3m-2 18c14-7 12-10 4-12S10 6 16 3')}
      <span data-ui="trailLabel">Endless paths</span><kbd>P</kbd>
    </button>
    <button data-action="return" hidden title="Return to entrance · Home" aria-label="Return to entrance" aria-keyshortcuts="Home">
      ${icon('m3 11 9-8 9 8M5 10v11h5v-7h4v7h5V10')}
    </button>
  </div>
  <div class="sg-flight" hidden data-ui="flight">
    ${butterfly}<span data-ui="destinationBed" role="status"></span>
    <button data-action="skip" title="Skip ahead · Space" aria-keyshortcuts="Space">Skip ahead ${right}</button>
    <button data-action="stop" aria-label="End butterfly walk" title="End walk · Esc">${close}</button>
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
      <div>Ask the Garden <kbd>Q</kbd></div>
      <div data-ui="guideHelp">Follow the butterfly <kbd>G</kbd></div>
      <div>Explore the endless paths <kbd>P</kbd></div>
      <div data-ui="flightHelp">Skip to the next stop <kbd>Space</kbd></div>
      <div>Explore connections <kbd>C</kbd></div>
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
    <section class="sg-sound" aria-label="Garden sound">
      <audio preload="none" loop data-ui="score" hidden></audio>
      <button type="button" data-ui="piano">
        <svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
          <path d="M6 4v16l13-8Z"/><path d="M6 4h4v16H6zM14 4h4v16h-4z"/>
        </svg>
        <span><span data-ui="pianoLabel">Play piano</span><small>The Long Way Home</small></span>
      </button>
      <input type="range" min="0" max="100" value="65" data-ui="pianoLevel" aria-label="Piano volume">
      <label><input type="checkbox" data-ui="nature" autocomplete="off">Garden sounds</label>
      <input type="range" min="0" max="100" value="25" data-ui="natureLevel" aria-label="Garden sounds volume">
      <p data-ui="soundError" role="status" hidden></p>
    </section>
    <h3>Garden locations · this page</h3>
    <div class="sg-places" data-ui="places"></div>
    <button type="button" class="sg-court" data-action="court">Statue court <small>M.O.T.H.E.R</small>${right}</button>
    <details class="sg-views">
      <summary class="sg-court">Beyond the gates <small>Explore</small>${right}</summary>
      <div class="sg-places" data-ui="vistas">
        <button type="button" data-action="trailMenu">Endless paths <small>Stroll · P</small></button>
      </div>
    </details>
    <label class="sg-light">Time of day <select data-ui="light"></select></label>
    <button class="sg-wander-menu" data-action="guide" aria-keyshortcuts="G" title="Visit up to three memories · G" hidden>${butterfly} Follow the butterfly <kbd>G</kbd></button>
    <button class="sg-scenery" data-action="scenery" aria-keyshortcuts="F">Scenery only <kbd>F</kbd><small>Tap or press Esc to return</small></button>
    <div class="sg-destinations">
      <button data-action="gallery">Photos &amp; recordings</button>
      <button data-action="exit">Reading room</button>
    </div>
    <div class="sg-row sg-settings">
      <button data-action="labels" aria-keyshortcuts="H" aria-pressed="true">${tag}<span>Hide titles</span></button>
      <button data-action="setup" class="sg-setup">${keyboard} Controls</button>
    </div>
  </section>
  <section class="sg-panel sg-find" id="eden-find" aria-label="Memories" hidden>
    <div class="sg-row"><h2>Memories</h2><button data-action="close" aria-label="Close memories">${close}</button></div>
    <input data-ui="search" class="sg-search" type="search" placeholder="Search titles or #tags" aria-label="Search memories by title or tag" autocomplete="off">
    <div data-ui="scope"></div>
    <details class="sg-filters"><summary>Filters and dates</summary><div class="sg-choices">
      <label>Location<select data-ui="place"></select></label>
      <label>Order by<select data-ui="basis"><option value="recorded">Recorded date</option><option value="event">Event date</option></select></label>
      <label>Month<select data-ui="date"></select></label>
    </div>
    <label class="sg-check"><input type="checkbox" data-ui="pinned"> Pinned only</label></details>
    <div class="sg-row sg-pager" data-ui="pager">
      <button data-action="back" aria-label="Previous memories">${left}</button>
      <span data-ui="total" role="status"></span>
      <button data-action="more" aria-label="Next memories">${right}</button>
    </div>
    <div class="sg-list memory-list" data-ui="list" role="group" aria-label="Visit a memory"></div>
  </section>
  <section class="sg-caption sg-panel" aria-label="Selected memory" hidden>
    <div class="sg-walk-step" data-ui="step" hidden>
      <button data-action="previousStop" aria-label="Previous stop" title="Previous stop" aria-keyshortcuts="ArrowLeft" hidden>${left}</button>
      ${butterfly}<span data-ui="progress"></span><span data-ui="clue" role="status"></span>
    </div>
    <button data-action="retrace" class="sg-return" hidden>${left}<span></span></button>
    <div class="sg-summary">
      <div class="sg-identity">
        <div class="sg-kind"><span data-ui="kindLine"></span><span data-ui="dateLine"></span></div>
        <h2 data-ui="title" aria-live="polite"></h2>
        <p class="sg-opening" data-ui="opening"></p>
        <div class="sg-botany"><span data-ui="species"></span> · <span data-ui="site"></span></div>
      </div>
      <button data-action="deselect" aria-label="Close memory">${close}</button>
    </div>
    <div class="sg-row sg-tools">
      <button data-action="prev" aria-label="Previous memory">${left}</button>
      <button data-action="read">${book} Read</button>
      <button data-action="paths" aria-keyshortcuts="C" aria-controls="eden-paths" aria-expanded="false" title="Explore connections · C" hidden>${link}<span data-ui="pathCount"></span></button>
      <button data-action="inspect">${glass} <span data-ui="inspectLabel">Inspect</span></button>
      <button data-action="pair" hidden>Companion</button>
      <button data-action="next" aria-label="Next memory">${right}</button>
      <button data-action="continue" aria-keyshortcuts="G ArrowRight" hidden>Next stop ${right}</button>
      <button data-action="album" aria-controls="eden-album" aria-expanded="false" aria-keyshortcuts="G ArrowRight" hidden>Finish walk ${right}</button>
    </div>
  </section>
  <section class="sg-panel sg-album" id="eden-album" aria-labelledby="eden-souvenir" hidden>
    <header class="sg-row">
      ${butterfly}<h2 id="eden-souvenir">Your walk</h2>
      <button data-action="doneWalking" aria-label="Back to the entrance" title="Back to entrance · Esc">${close}</button>
    </header>
    <div class="sg-studies" data-ui="studies" role="group" aria-label="Revisit a memory"></div>
    <div class="sg-row sg-tools">
      <button data-action="again" aria-keyshortcuts="G">Another walk ${right}</button>
      <button data-action="returnHome">Return to entrance</button>
    </div>
  </section>
  <section class="sg-panel sg-paths" id="eden-paths" aria-labelledby="eden-links" hidden>
    <header class="sg-row">
      <h2 id="eden-links">Connections</h2>
      <span data-ui="pathPosition"></span>
      <button data-action="unpair" aria-label="Close connections">${close}</button>
    </header>
    <div class="sg-path-detail" aria-live="polite" aria-atomic="true">
      <div class="sg-pair">
        <div><small>This memory</small><strong data-ui="origin"></strong><small class="sg-path-meta" data-ui="originDetail"></small></div>
        ${link}
        <div><small data-ui="relation"></small><strong data-ui="destination"></strong><small class="sg-path-meta" data-ui="destinationDetail"></small></div>
      </div>
      <div class="sg-reason"><span data-ui="reason"></span></div>
    </div>
    <div class="sg-row sg-tools">
      <button data-action="previousPath" aria-label="Previous connection">${left}</button>
      <button data-action="follow">Visit memory ${right}</button>
      <button data-action="nextPath" aria-label="Next connection">${right}</button>
    </div>
  </section>
`;
