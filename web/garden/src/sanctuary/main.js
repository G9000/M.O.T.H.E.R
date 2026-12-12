import './style.css';
import { BATCH, PLACES, eventOn, filtered, recordedOn } from './plan.js';
import { SEASONS } from './grove.js';
import { LIGHTS } from './light.js';
import { createWorld } from './world.js';

import { controls } from './hud.js';
import { bearing, closest, landmarks } from './journey.js';

function setOptions(select, items) {
  const prior = select.value;
  select.replaceChildren(...items.map(([value, label]) => new Option(label, value)));
  if (items.some(([value]) => value === prior)) select.value = prior;
}

const directions = { shift: 'shift', a: 'a', d: 'd', w: 'w', s: 's', arrowup: 'w', arrowdown: 's', arrowright: 'right', arrowleft: 'left' };

export function createSanctuary(root, { records = [], onRead, onExit, onGallery, filters }) {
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
  const previousParent = filters?.parentNode;
  const sibling = filters?.nextSibling;
  if (filters) ui('scope').append(filters);
  setOptions(ui('place'), [['', 'All locations'], ...places]);
  setOptions(ui('light'), LIGHTS.map(t => [t, t]));
  setOptions(ui('season'), SEASONS.map(s => [s, s]));
  ui('light').value = 'Night';
  ui('season').value = 'Summer';
  action('gallery').hidden = !onGallery;
  let world, active, page = 0, choices = [], stops = [], inspecting = false, partner = false;
  const toCanvas = () => canvas.focus({ preventScroll: true });
  const panels = { find: drawer, menu: select('.sg-menu'), map: select('.sg-travel') };
  let panel = '', timeout, audio;
  const hint = () => {
    clearTimeout(timeout);
    ui('hint').textContent = '';
    select('.sg-quest').hidden = inspecting && !panel;
    select('.sg-footer').hidden = !!panel || !!active;
  };
  const notify = text => {
    clearTimeout(timeout);
    ui('hint').textContent = text;
    timeout = setTimeout(hint, 3200);
  };
  function chime(n) {
    if (!ui('sound').checked) return;
    try {
      audio ??= new AudioContext();
      if (audio.state === 'suspended') void audio.resume();
      const scale = [523.25, 659.25, 783.99, 987.77, 1046.5];
      const notes = n === landmarks.length ? scale : [scale[n-1], scale[n-1]*1.5];
      notes.forEach((frequency, i) => {
        const t = audio.currentTime + i * .13;
        const bell = audio.createOscillator(), envelope = audio.createGain();
        bell.frequency.value = frequency;
        envelope.gain.setValueAtTime(.001, t);
        envelope.gain.exponentialRampToValueAtTime(.064, t + .025);
        envelope.gain.exponentialRampToValueAtTime(.0001, t + 1.67);
        bell.connect(envelope).connect(audio.destination);
        bell.start(t);
        bell.stop(t + 1.7);
      });
    } catch {
      ui('sound').checked = false;
      notify('Chimes are unavailable on this device.');
    }
  }
  function guide(quest, flower) {
    const { player, lit, posts } = quest;
    const next = quest.next();
    const region = PLACES[closest(player, posts, Infinity).key].name;
    if (ui('region').textContent !== region) ui('region').textContent = region;
    const goal = next ? 'Light the lanterns  ·  ' + lit.size + ' / ' + posts.length : 'Northern lights awakened';
    if (ui('goal').textContent !== goal) {
      ui('goal').textContent = goal;
      select('.sg-gems').querySelectorAll('i').forEach((gem,i) => gem.classList.toggle('lit',i < lit.size));
      action('restart').hidden = action('aurora').hidden = !!next;
    }
    const azimuth = bearing(player, next);
    ui('needle').setAttribute('transform', 'rotate(' + (azimuth + player.yaw) * 180 / Math.PI + ' 40 40)');
    const label = quest.nearby() ? 'Light lantern' : flower ? 'Visit memory' : '';
    action('interact').hidden = !label;
    if (ui('use').textContent !== label) ui('use').textContent = label;
  }
  function openPanel(name = '') {
    panel = name;
    for (const [key, el] of Object.entries(panels)) {
      el.hidden = key !== name;
      action(key).setAttribute('aria-expanded', String(key === name));
    }
    card.hidden = !!name || !active;
    hint();
    world.pause(!!name);
    if (name === 'map') {
      const { player, lit } = world.quest;
      const next = world.quest.next();
      ui('route').textContent = next ? 'Nearest unlit lantern · ' + PLACES[next.key].name + ' · ' +
        Math.ceil(Math.hypot(next.x - player.x, next.z - player.z)) + ' m' : 'All five lanterns are lit.';
      ui('here').setAttribute('transform', 'translate(' + player.x + ' ' + player.z + ') rotate(' + -player.yaw * 180 / Math.PI + ')');
      for (const b of panels.map.querySelectorAll('[data-place]')) {
        b.classList.toggle('lit', lit.has(b.dataset.place));
        b.setAttribute('aria-label', PLACES[b.dataset.place].name + (lit.has(b.dataset.place) ? ', lit' : ', unlit'));
      }
    }
    canvas.tabIndex = name ? -1 : 0;
    if (name) panels[name].querySelector('button').focus({ preventScroll: true });
    else toCanvas();
  }
  const togglePanel = name => openPanel(panel === name ? '' : name);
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
    ui('region').textContent = PLACES[place].name;
    ui('title').textContent = record.title || 'Untitled record';
    ui('species').textContent = (inspecting ? 'Drag to rotate · ' : '') + PLACES[place].name + ' · ' + specimen + (date ? ' · Event ' + date : ' · Saved ' + (recordedOn(record) || 'date unknown'));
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
    world.choose(stop);
    showCard();
    openPanel();
  }
  function drawRecords() {
    deselect();
    const start = page * BATCH;
    stops = world.plant(choices.slice(start, start + BATCH));
    const number = choices.length;
    const shown = number ? (start + 1) + '–' + (start + stops.length) + ' of ' + number : 'No matching memories';
    ui('total').textContent = shown;
    action('find').title = 'Memory beds · ' + number + ' · L';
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
      card.hidden = !!panel;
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
    clearTimeout(timeout);
    if (filters) previousParent.insertBefore(filters, sibling);
    void audio?.close();
    controller.abort();
    world?.dispose();
    stage.remove();
    active = world = null;
    records = choices = stops = [];
  }

  try {
    world = createWorld(canvas, {
      signal, onPick: choose,
      onMove() { if (active) deselect(); },
      onGuide: guide,
      onLight(post, quest) {
        const complete = quest.lit.size === landmarks.length;
        if (complete) {
          ui('light').value = 'Night';
          world.showLight('Night');
        }
        notify(complete ? 'All five alight. See the northern lights at Reflection Lake!' : PLACES[post.key].name + '  ·  Lantern lit');
        chime(quest.lit.size);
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
    find: () => togglePanel('find'),
    map: () => togglePanel('map'),
    guide: () => togglePanel('map'),
    menu: () => togglePanel('menu'),
    close: () => openPanel(), fold: () => openPanel(), resume: () => openPanel(),
    interact: () => { world.center(); toCanvas(); },
    jump: () => { world.jump(); toCanvas(); },
    aurora: () => {
      ui('light').value = 'Night';
      world.showLight('Night');
      deselect();
      world.go('lake');
      openPanel();
    },
    restart: () => {
      world.quest.lit.clear();
      deselect();
      world.go('lake');
      openPanel();
    },
    deselect: () => { deselect(); toCanvas(); },
  };
  for (const [name, fn] of Object.entries(actions)) listeners(action(name), 'click', fn);
  listeners(ui('list'), 'click', e => {
    const button = e.target.closest('[data-index]');
    if (button) choose(stops[Number(button.dataset.index)]);
  });
  listeners(panels.map, 'click', e => {
    const button = e.target.closest('[data-place]');
    if (!button) return;
    deselect();
    world.go(button.dataset.place);
    openPanel();
    if (!world.quest.lit.has(button.dataset.place) && !world.quest.nearby())
      notify('Walk toward the blue light');
  });
  listeners(ui('sound'), 'change', () => chime(1));
  listeners(ui('light'), 'change', () => world.showLight(ui('light').value));
  listeners(ui('season'), 'change', () => world.showSeason(ui('season').value));
  listeners(drawer, 'change', e => {
    if (filters?.contains(e.target)) return;
    if (e.target === ui('basis')) refreshDates();
    page = 0;
    rebuild();
  });
  listeners(stage, 'keydown', e => {
    if (stage.closest('[inert], [hidden], [aria-hidden="true"]') || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key === 'Escape') {
      if (panel) openPanel();
      else if (inspecting) inspect();
      else if (active) actions.deselect();
      else actions.menu();
    } else if (panel && !e.repeat && ((panel === 'map' && e.key.toLowerCase() === 'm') ||
        (panel === 'find' && e.key.toLowerCase() === 'l' && e.target.tagName === 'BUTTON'))) {
      openPanel();
    } else if (e.target === canvas && !panel) {
      const key = e.key.toLowerCase();
      if (inspecting && ['arrowleft', 'arrowright'].includes(key))
        world.orbit(active, partner, key === 'arrowleft' ? -.17 : .17);
      else if (Object.hasOwn(directions, key)) world.keys.add(directions[key]);
      else if (!e.repeat && (key === 'enter' || key === 'r' || key === 'e')) active ? read() : world.center();
      else if (!e.repeat && key === 'm') actions.map();
      else if (!e.repeat && key === ' ') world.jump();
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
