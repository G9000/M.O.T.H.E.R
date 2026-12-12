import { PLACES } from './plan.js';
import { landmarks } from './journey.js';

const icon = d => `<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round"><path d="${d}"/></svg>`;
const icons = {
  atlas: 'M2 5l6-2 8 3 6-2v15l-6 2-8-3-6 2z M8 3v15 M16 6v15',
  book: 'M12 6Q7 2 2 4v15q6-2 10 1 4-3 10-1V4q-5-2-10 2v14 M5 8q2-1 4 0 M15 8q2-1 4 0',
  menu: 'M3 6h18 M3 12h18 M3 18h18',
  lantern: 'M9 5C6 0 18 0 15 5 M5 9L9 5h6l4 4-2 10H7z M5 9h14 M12 11l2 3-2 3-2-3z M9 22h6',
  mouse: 'M5 9a7 7 0 0 1 14 0v6a7 7 0 0 1-14 0z M12 2v7',
};
export const controls = `
  <canvas class="sg-view" tabindex="0" aria-label="The Lantern Keeper. Move with W A S D or the arrows. Drag to look. E lights a lantern or visits a memory. M opens the map. Escape opens the menu."></canvas>
  <div class="sg-vignette"></div>
  <div class="sg-quest">
    <button data-action="guide" title="Map · M" aria-label="Locate the next lantern">
      <svg viewBox="0 0 80 80" fill="none" stroke="currentColor" aria-hidden="true">
        <circle cx="40" cy="40" r="32" fill="#101835" fill-opacity=".62"/>
        <circle cx="40" cy="40" r="29" stroke-dasharray="1 4.06" stroke-width="3"/>
        <path d="M40 1l4 8-4 4-4-4zM40 79l-4-8 4-4 4 4zM1 40l8-4 4 4-4 4zM79 40l-8 4-4-4 4-4z" fill="currentColor"/>
        <g data-ui="needle"><path d="M40 14L48 40 40 64 32 40Z" fill="#121c39"/><path d="M40 14L48 40 40 36 32 40Z" fill="#9cfff0" stroke="#9cfff0"/><circle cx="40" cy="41" r="2" fill="currentColor"/></g>
      </svg>
    </button>
    <div><strong data-ui="region"></strong>
      <span data-ui="goal" role="status"></span>
      <div class="sg-gems" aria-hidden="true">${landmarks.map(()=>'<i></i>').join('')}</div>
    </div>
  </div>
  <div class="sg-nav">
    <button data-action="find" title="Memory beds · L" aria-label="Memory beds" aria-expanded="false">${icon(icons.book)}</button>
    <button data-action="map" title="Garden map · M" aria-label="Garden map" aria-expanded="false">${icon(icons.atlas)}</button>
    <button data-action="menu" title="Menu · Escape" aria-label="Game menu" aria-expanded="false">${icon(icons.menu)}</button>
  </div>
  <div class="sg-travel sg-panel" hidden>
    <div class="sg-row"><strong>Garden map</strong><button data-action="fold" aria-label="Close map">×</button></div>
    <div class="sg-chart">
      <svg viewBox="-38 -38 76 76" aria-hidden="true">
        <circle r="28" fill="none" stroke="#eac491" stroke-width=".18" stroke-dasharray=".18 1.25"/>
        <circle r="20" fill="#567e701f" stroke="#bdac90" stroke-width=".2" stroke-dasharray="1.4 1.2"/>
        <circle r="12" fill="#247288" stroke="#a6e9e6" stroke-width=".22"/>
        <path d="M-5 -1q1 -1 2 0t2 0t2 0t2 0t2 0M-4 1q1 -1 2 0t2 0t2 0t2 0" fill="none" stroke="#79bcca" stroke-width=".4"/>
      </svg>
      <svg viewBox="-38 -38 76 76" class="sg-marker" aria-hidden="true">
        <path data-ui="here" fill="#fdf8d7" stroke="#20183a" stroke-width=".25" d="M0 -2.4L1.65 1.6 0 .76 -1.65 1.6Z"/>
      </svg>
      ${landmarks.map(key=>`<button data-place="${key}">${PLACES[key].name}</button>`).join('')}
    </div>
    <small data-ui="route"></small>
    <small>Select a landmark to travel there. Gold marks a lit lantern.</small>
  </div>
  <div class="sg-menu sg-panel" hidden>
    <div class="sg-row"><strong>The Lantern Keeper</strong><button data-action="resume" aria-label="Resume game">×</button></div>
    <p>Follow the blue compass needle to each floating lantern. Light all five to bring the northern lights to the Garden.</p>
    <p>Walk with WASD or the arrows. Drag to turn, scroll to zoom, hold Shift to sprint, and press Space to jump. Use E by a lantern or a flower. Press M for the map or L for memories.</p>
    <label>Time of day <select aria-label="Time of day" data-ui="light"></select></label>
    <label>Season <select aria-label="Season" data-ui="season"></select></label>
    <label><input type="checkbox" data-ui="sound"> Lantern chimes</label>
    <button data-action="aurora" hidden>View the northern lights</button>
    <button data-action="restart" hidden>Play again</button>
    <button data-action="gallery">Photos &amp; recordings</button>
    <button data-action="exit">Return to reading room</button>
  </div>
  <div class="sg-find sg-panel" hidden>
    <div class="sg-row"><strong>Memory beds</strong><button data-action="close" aria-label="Close memory beds">×</button></div>
    <div data-ui="scope"></div>
    <label>Location <select data-ui="place"></select></label>
    <label>Kind <select data-ui="kind"></select></label>
    <label>Order by <select data-ui="basis"><option value="recorded">Recorded date</option><option value="event">Event date</option></select></label>
    <label>Month <select data-ui="date"></select></label>
    <label><input type="checkbox" data-ui="pinned"> Pinned only</label>
    <div class="sg-row">
      <button data-action="back" aria-label="Previous flower bed">‹</button>
      <span data-ui="total" role="status"></span>
      <button data-action="more" aria-label="Next flower bed">›</button>
    </div>
    <div class="sg-list" data-ui="list" aria-label="Visit a record"></div>
  </div>
  <div class="sg-caption sg-panel" aria-live="polite" hidden>
    <div class="sg-row"><strong data-ui="title"></strong><button data-action="deselect" aria-label="Close flower">×</button></div>
    <div data-ui="species"></div>
    <div class="sg-row">
      <button data-action="prev" aria-label="Previous memory">‹</button>
      <button data-action="read">Read</button>
      <button data-action="inspect">Inspect</button>
      <button data-action="pair" hidden>Companion</button>
      <button data-action="next" aria-label="Next memory">›</button>
    </div>
  </div>
  <div class="sg-feedback" data-ui="hint" role="status"></div>
  <div class="sg-footer">
    <div class="sg-keys">
      <span><kbd>WASD</kbd> Move</span><span><kbd>Shift</kbd> Sprint</span>
      <span><kbd>Space</kbd> Jump</span><span>${icon(icons.mouse)} Drag to look</span>
    </div>
    <div class="sg-pad" role="group" aria-label="Walk controls">
      <button aria-label="Step left" data-key="a">←</button>
      <button aria-label="Step forward" data-key="w">↑</button>
      <button aria-label="Step back" data-key="s">↓</button>
      <button aria-label="Step right" data-key="d">→</button>
    </div>
    <div class="sg-acts">
      <button data-action="jump">Jump</button>
      <button data-action="interact"><kbd>E</kbd><span data-ui="use"></span>${icon(icons.lantern)}</button>
    </div>
  </div>
`;
