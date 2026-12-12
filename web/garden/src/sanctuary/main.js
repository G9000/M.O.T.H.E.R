import './style.css';
import { BATCH, PLACES, eventOn, filtered, recordedOn } from './plan.js';
import { SEASONS } from './grove.js';
import { LIGHTS } from './light.js';
import { createWorld } from './world.js';

const controls = `
  <canvas class="sg-view" tabindex="0" aria-label="Walk the Garden. Drag to look around. Move with W A S D or the arrows. E selects a flower ahead."></canvas>
  <div class="sg-nav">
    <button data-action="exit">‹ Reading room</button>
    <select aria-label="Visit landmark" data-ui="landmark"></select>
    <select aria-label="Time of day" data-ui="light"></select>
    <select aria-label="Season" data-ui="season"></select>
    <button data-action="gallery">Gallery</button>
  </div>
  <div class="sg-find" hidden>
    <div class="sg-row"><strong>Memory beds</strong><button data-action="close" aria-label="Close memory beds">×</button></div>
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
  <div class="sg-caption" aria-live="polite" hidden>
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
  <div class="sg-footer">
    <button data-action="find" aria-expanded="false">Memory beds</button>
    <div class="sg-hint" data-ui="hint" role="status">Drag to look · WASD to walk · Select a flower to read</div>
    <div class="sg-pad" role="group" aria-label="Walk controls">
      <button aria-label="Turn left" data-key="left">↶</button>
      <button aria-label="Step forward" data-key="w">↑</button>
      <button aria-label="Step back" data-key="s">↓</button>
      <button aria-label="Turn right" data-key="right">↷</button>
    </div>
  </div>
`;

function setOptions(select, items) {
  const prior = select.value;
  select.replaceChildren(...items.map(([value, label]) => new Option(label, value)));
  if (items.some(([value]) => value === prior)) select.value = prior;
}

const directions = { a: 'a', d: 'd', w: 'w', s: 's', arrowup: 'w', arrowdown: 's', arrowright: 'right', arrowleft: 'left' };

export function createSanctuary(root, { records = [], onRead, onExit, onGallery }) {
  const stage = document.createElement('div');
  stage.className = 'sg-walk';
  stage.innerHTML = controls;
  root.replaceChildren(stage);
  const select = s => stage.querySelector(s);
  const ui = name => select('[data-ui="' + name + '"]');
  const action = name => select('[data-action="' + name + '"]');
  const canvas = select('canvas'), drawer = select('.sg-find'), card = select('.sg-caption');
  const controller = new AbortController(), { signal } = controller;
  const listeners = (target, type, cb) => target.addEventListener(type, cb, { signal });
  const places = Object.entries(PLACES).map(([key, value]) => [key, value.name]);
  setOptions(ui('landmark'), [['', 'Visit landmark'], ...places]);
  ui('landmark').options[0].disabled = true;
  ui('landmark').value = 'lake';
  setOptions(ui('place'), [['', 'All locations'], ...places]);
  setOptions(ui('light'), LIGHTS.map(t => [t, t]));
  setOptions(ui('season'), SEASONS.map(s => [s, s]));
  ui('light').value = 'Dusk';
  ui('season').value = 'Summer';
  action('gallery').hidden = !onGallery;
  let world, active, page = 0, choices = [], stops = [], inspecting = false, partner = false;
  const toCanvas = () => canvas.focus({ preventScroll: true });
  const hint = () => {
    ui('hint').textContent = inspecting ? 'Drag to rotate the specimen' :
      active ? 'Enter to read · Esc to close' : 'Drag to look · WASD to walk · Select a flower to read';
  };
  const toggleDrawer = open => {
    drawer.hidden = !open;
    action('find').setAttribute('aria-expanded', String(open));
    card.hidden = open || !active;
    if (open) action('close').focus({ preventScroll: true });
    else toCanvas();
  };
  function deselect() {
    active = null;
    inspecting = partner = false;
    card.hidden = true;
    world.clear();
    hint();
  }
  function showCard() {
    const { record, place, appearance, companion } = active;
    const specimen = partner ? companion.form : appearance.form;
    const date = eventOn(record);
    ui('title').textContent = record.title || 'Untitled record';
    ui('species').textContent = PLACES[place].name + ' · ' + specimen + (date ? ' · Event ' + date : ' · Saved ' + (recordedOn(record) || 'date unknown'));
    action('inspect').textContent = inspecting ? 'Back' : 'Inspect';
    action('pair').hidden = !inspecting;
    action('pair').textContent = partner ? 'Original' : 'Companion';
    action('prev').hidden = action('next').hidden = choices.length < 2;
    hint();
  }
  function choose(stop) {
    if (!stop) return;
    active = stop;
    inspecting = partner = false;
    ui('landmark').value = '';
    world.choose(stop);
    showCard();
    toggleDrawer(false);
  }
  function drawRecords() {
    deselect();
    const start = page * BATCH;
    stops = world.plant(choices.slice(start, start + BATCH));
    const number = choices.length;
    const shown = number ? (start + 1) + '–' + (start + stops.length) + ' of ' + number : 'No matching memories';
    ui('total').textContent = shown;
    action('find').textContent = 'Memory beds · ' + number;
    action('back').disabled = page === 0;
    action('more').disabled = start + stops.length >= number;
    ui('list').replaceChildren(...stops.map((stop, i) => {
      const button = document.createElement('button');
      button.type = 'button';
      button.dataset.index = i;
      button.textContent = stop.record.title || 'Untitled record';
      const meta = document.createElement('small');
      meta.textContent = PLACES[stop.place].name + ' · ' + stop.appearance.form;
      button.append(meta);
      return button;
    }));
    ui('list').scrollTop = 0;
  }
  function rebuild(keepId) {
    const restoreLens = inspecting, restoreCompanion = partner;
    choices = filtered(records, {
      kind: ui('kind').value, place: ui('place').value, pinned: ui('pinned').checked,
      date: ui('date').value, basis: ui('basis').value,
    });
    const previous = choices.findIndex(r => r.id === keepId);
    page = previous >= 0 ? Math.floor(previous / BATCH) : Math.min(page, Math.max(0, Math.ceil(choices.length / BATCH) - 1));
    drawRecords();
    if (previous >= 0) {
      // Background refresh must not move focus away from the reader or a filter.
      active = stops[previous % BATCH];
      world.choose(active);
      if (restoreLens) {
        inspecting = true;
        partner = restoreCompanion;
        world.orbit(active, partner);
      }
      showCard();
      card.hidden = !drawer.hidden;
    }
  }
  function refreshDates() {
    const date = ui('basis').value === 'event' ? eventOn : recordedOn;
    const months = [...new Set(records.map(r => date(r).slice(0, 7)))].filter(Boolean).sort().reverse();
    setOptions(ui('date'), [['', 'All months'], ...months.map(m => [m, m]), ['undated', 'Undated']]);
  }
  function update(next) {
    if (signal.aborted) return;
    records = next;
    const kinds = [...new Set(records.map(r => r.kind).filter(Boolean))].sort();
    setOptions(ui('kind'), [['', 'All kinds'], ...kinds.map(k => [k, k])]);
    refreshDates();
    rebuild(active?.record.id);
  }
  function selectIndex(index) {
    if (index < 0 || index >= choices.length) return false;
    if (page !== Math.floor(index / BATCH)) {
      page = Math.floor(index / BATCH);
      drawRecords();
    }
    choose(stops[index % BATCH]);
    return true;
  }
  function focus(id) {
    if (signal.aborted || !records.some(r => r.id === id)) return false;
    if (!choices.some(r => r.id === id)) {
      ui('kind').value = ui('place').value = ui('date').value = '';
      ui('pinned').checked = false;
      rebuild();
    }
    return selectIndex(choices.findIndex(r => r.id === id));
  }
  function turn(step) {
    if (!active) return;
    const index = choices.findIndex(r => r.id === active.record.id);
    selectIndex((index + choices.length + step) % choices.length);
  }
  function inspect() {
    if (!active) return;
    inspecting = !inspecting;
    partner = false;
    if (inspecting) world.orbit(active, false);
    else world.choose(active);
    showCard();
    toCanvas();
  }
  function read() {
    if (active) {
      world.keys.clear();
      onRead(active.record.id);
    }
  }
  function destroy() {
    if (signal.aborted) return;
    controller.abort();
    world?.dispose();
    stage.remove();
    active = world = null;
    records = choices = stops = [];
  }

  try {
    world = createWorld(canvas, {
      signal, onPick: choose,
      onMove() {
        if (ui('landmark').value) ui('landmark').value = '';
        if (active) deselect();
      },
      onEmpty() {
        if (!drawer.hidden) toggleDrawer(false);
        else if (!active) ui('hint').textContent = 'Choose Memory beds to visit a flower.';
      },
    });
    update(records);
  } catch (error) {
    destroy();
    throw error;
  }

  const actions = {
    exit: () => { world.keys.clear(); onExit(); },
    gallery: () => { world.keys.clear(); onGallery?.(); },
    read, inspect,
    pair: () => {
      partner = !partner;
      world.orbit(active, partner);
      showCard();
      toCanvas();
    },
    prev: () => turn(-1), next: () => turn(1),
    back: () => { page--; drawRecords(); },
    more: () => { page++; drawRecords(); },
    find: () => toggleDrawer(drawer.hidden),
    close: () => toggleDrawer(false),
    deselect: () => { deselect(); toCanvas(); },
  };
  for (const [name, fn] of Object.entries(actions)) listeners(action(name), 'click', fn);
  listeners(ui('list'), 'click', e => {
    const button = e.target.closest('[data-index]');
    if (button) choose(stops[Number(button.dataset.index)]);
  });
  listeners(ui('landmark'), 'change', () => {
    if (!ui('landmark').value) return;
    deselect();
    world.go(ui('landmark').value);
    toggleDrawer(false);
  });
  listeners(ui('light'), 'change', () => world.showLight(ui('light').value));
  listeners(ui('season'), 'change', () => world.showSeason(ui('season').value));
  listeners(drawer, 'change', e => {
    if (e.target === ui('basis')) refreshDates();
    page = 0;
    rebuild();
  });
  listeners(stage, 'keydown', e => {
    if (stage.closest('[inert], [hidden], [aria-hidden="true"]') || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key === 'Escape') {
      if (!drawer.hidden) toggleDrawer(false);
      else if (inspecting) inspect();
      else if (active) actions.deselect();
      else actions.exit();
    } else if (e.target === canvas) {
      const key = e.key.toLowerCase();
      if (inspecting && ['arrowleft', 'arrowright'].includes(key))
        world.orbit(active, partner, key === 'arrowleft' ? -.17 : .17);
      else if (Object.hasOwn(directions, key)) world.keys.add(directions[key]);
      else if (!e.repeat && (key === 'enter' || key === 'r' || key === 'e')) active ? read() : world.center();
      else if (!e.repeat && key === 'l') actions.find();
      else return;
    } else return;
    e.preventDefault();
    e.stopPropagation();
  });
  listeners(stage, 'keyup', e => world.keys.delete(directions[e.key.toLowerCase()]));
  listeners(stage, 'focusout', () => world.keys.clear());
  for (const button of stage.querySelectorAll('[data-key]')) {
    const key = button.dataset.key;
    listeners(button, 'pointerdown', e => {
      if (e.button !== 0) return;
      button.focus({ preventScroll: true });
      button.setPointerCapture(e.pointerId);
      world.nudge(key);
      world.keys.add(key);
    });
    for (const event of ['pointerup', 'pointercancel', 'lostpointercapture']) listeners(button, event, () => world.keys.delete(key));
    listeners(button, 'click', e => { if (!e.detail) world.nudge(key); });
  }
  listeners(canvas, 'webglcontextlost', () => {
    ui('hint').textContent = 'The graphics connection was lost. Return to the reading room.';
  });
  listeners(canvas, 'webglcontextrestored', hint);
  toCanvas();
  return { destroy, update, focus };
}
