import './style.css';
import './journal.css';
import { BATCH, PLACES, eventOn, filtered, recordedOn, locationName } from './navigation.js';
import { splitClue, hasTags } from '../garden/browse.js';
import { LIGHTS } from './lighting.js';
export { loadGarden } from './resources.js';
import { createWorld } from './world.js';
import { highlights, joystick } from './highlights.js';
import { controls } from './controls.js';
import { illustration } from '../garden/specimen.js';
import { areaName, kindName, recordDate, readingTitle } from '../garden/identity.js';
import { mountJournal } from './journal.js';
import { createGreeting } from './statue.js';

function setOptions(select, items) {
  const prior = select.value;
  select.replaceChildren(...items.map(([value, label]) => new Option(label, value)));
  if (items.some(([value]) => value === prior)) select.value = prior;
}

const directions = {
  w: 'w', s: 's', a: 'a', d: 'd', shift: 'shift',
  arrowleft: 'left', arrowright: 'right', arrowup: 'up', arrowdown: 'down',
};

export function createWalk(root, { garden, records, onRead, onExit, onGallery, filters }) {
  records ??= [];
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
  const here = ui('here');
  const counters = new Map();
  const previousParent = filters?.parentNode;
  const sibling = filters?.nextSibling;
  if (filters) ui('scope').append(filters);
  setOptions(ui('place'), [['', 'All locations'], ...places]);
  setOptions(ui('light'), LIGHTS.map(t => [t, t]));
  for (const [key, name] of [['start', 'Garden entrance'], ...places]) {
    const button = document.createElement('button');
    button.type = 'button';
    button.dataset.place = key;
    const count = document.createElement('span'), detail = document.createElement('small');
    detail.textContent = PLACES[key]?.holds ?? 'Featured cuttings';
    counters.set(key, count);
    button.append(count, name, detail);
    ui('places').append(button);
  }
  action('gallery').hidden = !onGallery;
  let world, active, page = 0, choices = [], stops = [], inspecting = false, partner = false;
  const toCanvas = () => canvas.focus({ preventScroll: true });
  const greeting = createGreeting(ui('greet'), canvas, signal);
  const pins=highlights(ui('markers'),{choose,highlight: stop=>world.highlight(stop),listen:listeners});
  let resetStick, named=true;
  const panels = { help: select('.sg-help'), find: drawer, menu: select('.sg-menu') };
  const walkLabel = canvas.getAttribute('aria-label');
  function scenery(enabled) {
    if (stage.hasAttribute('data-scenery')===enabled) return;
    if (enabled && active) deselect();
    stage.toggleAttribute('data-scenery',enabled);
    canvas.setAttribute('aria-label',enabled ? 'Scenery only. Tap or press Escape to return to the Garden walk.' : walkLabel);
    world.configure({scenery:enabled});
    toCanvas();
  }
  let panel = '';
  function openPanel(name = '') {
    scenery(false);
    panel = name;
    action('where').setAttribute('aria-expanded',String(name === 'menu'));
    resetStick?.();
    ui('markers').hidden=!!name;
    for (const [key, el] of Object.entries(panels)) {
      el.hidden = key !== name;
      action(key).setAttribute('aria-expanded', String(key === name));
    }
    card.hidden = !!name || !active;
    stage.toggleAttribute('data-panel', !!name);
    world.pause(!!name);
    canvas.tabIndex = name ? -1 : 0;
    if (name==='find') ui('search').focus({preventScroll:true});
    else if (name) panels[name].querySelector('button').focus({ preventScroll: true });
    else toCanvas();
  }
  const togglePanel = name => openPanel(panel === name ? '' : name);
  const hideHint = () => stage.classList.add('sg-moved');
  function deselect() {
    active = null;
    inspecting = partner = false;
    card.hidden = true;
    world.clear();
    stage.toggleAttribute('data-selected', !!active);
  }
  function showCard() {
    const { record, place, appearance, companion } = active;
    const specimen = partner ? companion.form : appearance.form;
    const placeName = active.cutting ? 'Garden entrance' : PLACES[place].name;
    here.textContent = placeName;
    ui('title').textContent = readingTitle(record);
    ui('species').textContent = specimen;
    ui('site').textContent = partner ? 'Companion to ' + appearance.form :
      (active.cutting ? 'Cutting from ' : '') + PLACES[place].name;
    ui('dateLine').textContent = inspecting ? 'Drag to rotate' : recordDate(record);
    ui('kindLine').textContent = (record.pinned ? '★ ' : '') + areaName(record) + ' · ' + kindName(record);
    ui('inspectLabel').textContent = inspecting ? 'Back' : 'Inspect';
    ui('bloom').textContent = specimen;
    ui('gardenPlace').textContent = (partner ? 'Companion · ' : active.cutting ? 'Cutting from ' : '') + PLACES[place].name;
    select('.sg-emblem').innerHTML = illustration(partner ? companion : appearance);
    action('pair').hidden = !inspecting;
    action('pair').textContent = partner ? 'Original' : 'Companion';
    action('prev').hidden = action('next').hidden = choices.length < 2;
    stage.toggleAttribute('data-selected', !!active);
  }
  function choose(stop) {
    if (!stop) return;
    scenery(false);
    hideHint();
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
    for (const [key, count] of counters) {
      count.textContent = key === 'start' ? Math.min(2, stops.length) : stops.filter(stop => stop.place === key).length;
    }
    const number = choices.length;
    const shown = number ? (start + 1) + '–' + (start + stops.length) + ' of ' + number : 'No matching memories';
    ui('total').textContent = shown;
    action('find').title = 'Memories · ' + number + ' · L';
    const back=action('back'), more=action('more'), focused=document.activeElement;
    back.disabled = page === 0;
    more.disabled = start + stops.length >= number;
    // Disabling the focused pager returns focus to the document. Keep
    // Escape and the book shortcuts working at both ends of the list.
    if (panel==='find' && ((focused===back && back.disabled) || (focused===more && more.disabled))) {
      const target = !back.disabled ? back : !more.disabled ? more : ui('search');
      target.focus({preventScroll:true});
    }
    ui('list').replaceChildren(...stops.map((stop, i) => {
      const button = document.createElement('button');
      button.type = 'button';
      button.dataset.index = String(i);
      button.innerHTML = illustration(stop.appearance);
      const title = document.createElement('span');
      title.textContent = readingTitle(stop.record);
      const meta = document.createElement('small');
      meta.textContent = [areaName(stop.record), PLACES[stop.place].name, recordDate(stop.record)].filter(Boolean).join(' · ');
      button.append(title,meta);
      return button;
    }));
    ui('list').scrollTop = 0;
  }
  function rebuild(keepId, refreshing = false) {
    const restoreLens = inspecting, restoreCompanion = partner, atEntrance = active?.cutting;
    const focused = document.activeElement;
    const list = ui('list');
    const focusedId = focused instanceof HTMLButtonElement && list.contains(focused)
      ? stops[Number(focused.dataset.index)]?.record.id : null;
    const oldScroll = list.scrollTop;
    const {clue,tags}=splitClue(ui('search').value.trim().toLowerCase());
    choices = filtered(records, {
      kind: ui('kind').value, place: ui('place').value, pinned: ui('pinned').checked,
      date: ui('date').value, basis: ui('basis').value,
    }).filter(r=>hasTags(r, tags) && (!clue || (r.title || 'Untitled record').toLowerCase().includes(clue)));
    const previous = choices.findIndex(r => r.id === keepId);
    page = previous >= 0 ? Math.floor(previous / BATCH) : Math.min(page, Math.max(0, Math.ceil(choices.length / BATCH) - 1));
    drawRecords();
    if (focusedId) {
      const restore = list.children[stops.findIndex(s => s.record.id === focusedId)] ?? action('close');
      restore.focus({ preventScroll: true });
    }
    if (panel === 'find' && refreshing) list.scrollTop = oldScroll;
    if (previous >= 0) {
      // Background refresh must not move focus away from the reader or a filter.
      active = (atEntrance && world.cutting(keepId)) || stops[previous % BATCH];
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
    rebuild(active?.record.id, true);
  }
  function selectIndex(index, inReader = false) {
    if (index < 0 || index >= choices.length) return false;
    if (page !== Math.floor(index / BATCH)) {
      page = Math.floor(index / BATCH);
      drawRecords();
    }
    if (inReader) {
      // Follow the reader across pages without taking focus from its dialog.
      active = world.cutting(choices[index].id) || stops[index % BATCH];
      inspecting = partner = false;
      world.choose(active);
      showCard();
      card.hidden = false;
    } else choose(stops[index % BATCH]);
    return true;
  }
  function reading(id) {
    const match = id != null && (active?.record.id === id ||
      selectIndex(choices.findIndex(r => r.id === id), true));
    stage.toggleAttribute('data-reading', match);
    world.read(match);
    return match;
  }
  function focus(id) {
    if (signal.aborted || !records.some(r => r.id === id)) return false;
    if (!choices.some(r => r.id === id)) {
      ui('kind').value = ui('place').value = ui('date').value = ui('search').value = '';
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
      world.release();
      onRead(active.record.id, choices.map(r => r.id), active.record.basis === 'model_inference' ? 'mother' : 'owner');
    }
  }
  function destroy() {
    if (signal.aborted) return;
    if (filters && previousParent) {
      previousParent.insertBefore(filters, sibling?.parentNode === previousParent ? sibling : null);
    }
    controller.abort();
    world?.dispose();
    stage.remove();
    active = world = null;
    records = choices = stops = [];
  }
  try {
    world = createWorld(canvas, {
      garden, signal, greeting, onPick: choose, onSight:pins.update, onHover:pins.hover,
      onLocation(point) {
        const name = locationName(point);
        if (here.textContent !== name) here.textContent = name;
      },
      onResume: () => scenery(false),
      onTravel(point) {
        const goal=ui('goal');
        goal.hidden=!point;
        if(point)goal.style.transform='translate('+Math.round(point.x)+'px,'+Math.round(point.y)+'px)';
      },
      onMove() {
        hideHint();
        if (active) deselect();
      },
    });
    update(records);
    world.firstFrame();
  } catch (error) {
    if (!world) garden.dispose();
    destroy();
    throw error;
  }

  function labelMode(enabled) {
    named=enabled;
    pins.name(enabled);
    const button=action('labels');
    const label=enabled?'Hide memory titles':'Show memory titles';
    button.setAttribute('aria-pressed',String(enabled));
    button.setAttribute('aria-label',label);
    button.title=label+' · H';
  }
  function configure(){
    const options={};
    for(const name of ['turn','pace']){
      options[name]=Number(ui(name).value)/100;
      ui(name+'Value').textContent=ui(name).value+'%';
    }
    for(const name of ['tap','marks','reverse'])options[name]=ui(name).checked;
    if(!options.marks)labelMode(false);
    if(!options.tap || !options.marks)hideHint();
    world.configure(options);
  }
  const actions = {
    labels: () => {
      if(!ui('marks').checked){ui('marks').checked=true;configure();}
      labelMode(!named);
      if(panel)openPanel();
      if(active)deselect();
      toCanvas();
    },
    help: () => togglePanel('help'),
    scenery: () => { openPanel(); scenery(true); },
    setup: () => openPanel('help'),
    done: () => openPanel(),
    home: () => { deselect();world.go('start');openPanel(); },
    court: () => { deselect();world.go('court');hideHint();openPanel(); },
    defaults: () => {
      for(const name of ['turn','pace'])ui(name).value='100';
      for(const name of ['marks','tap','reverse'])ui(name).checked=ui(name).defaultChecked;
      labelMode(true);
      configure();
    },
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
    menu: () => togglePanel('menu'),
    where: () => togglePanel('menu'),
    close: () => openPanel(), resume: () => openPanel(),
    deselect: () => { deselect(); toCanvas(); },
  };
  for (const [name, fn] of Object.entries(actions)) listeners(action(name), 'click', fn);
  listeners(ui('list'), 'click', e => {
    const button = e.target.closest('[data-index]');
    if (button) choose(stops[Number(button.dataset.index)]);
  });
  listeners(ui('places'), 'click', e => {
    const button = e.target.closest('[data-place]');
    if (!button) return;
    deselect();
    world.go(button.dataset.place);
    hideHint();
    openPanel();
  });
  function showLight(light) {
    ui('light').value = light;
    stage.toggleAttribute('data-moon', light === 'Moonrise');
    world.showLight(light);
  }
  listeners(ui('light'), 'change', () => showLight(ui('light').value));
  function journal(dialog) {
    if (!stage.hasAttribute('data-reading')) return;
    mountJournal(dialog, {
      lights: LIGHTS, light: ui('light').value, showLight, adjust: world.adjust,
    });
  }
  configure();
  resetStick=joystick(ui('stick'),world,listeners,hideHint);
  listeners(panels.help,'input',configure);
  listeners(ui('search'),'input',()=>{page=0;rebuild();});
  listeners(drawer, 'change', e => {
    if (filters?.contains(e.target)||e.target===ui('search')) return;
    if (e.target === ui('basis')) refreshDates();
    page = 0;
    rebuild();
  });
  listeners(stage, 'keydown', e => {
    if (stage.closest('[inert], [hidden], [aria-hidden="true"]') || e.altKey || e.ctrlKey || e.metaKey) return;
    const key = e.key.toLowerCase();
    if (!panel && key==='f' && !e.repeat) {
      scenery(!stage.hasAttribute('data-scenery'));
    } else if (key === 'escape' && !e.repeat) {
      if (stage.hasAttribute('data-scenery')) scenery(false);
      else if (panel) openPanel();
      else if (inspecting) inspect();
      else if (active) actions.deselect();
      else if(!world.stopWalking()) actions.menu();
    } else if (key==='?' && !e.repeat && !e.target.closest('input,select,textarea')) {
      actions.help();
    } else if (key === 'l' && !e.repeat && !e.target.closest('input, select, textarea')) {
      actions.find();
    } else if (!panel && key==='home' && !e.repeat) {
      if(stage.hasAttribute('data-scenery')) world.go('start');
      else actions.home();
    } else if (!panel && !active && key==='e' && !ui('greet').hidden) {
      if(!e.repeat)greeting.begin('e');
    } else if (!panel && (e.target === canvas || e.target.closest('[data-key]') ||
               (key!=='enter' && e.target.closest('.sg-caption')))) {
      if(key==='h'&&!e.repeat) { scenery(false); actions.labels(); }
      else if(active && !inspecting && ['arrowleft','arrowright'].includes(key))
        turn(key==='arrowleft'?-1:1);
      else if (inspecting && ['arrowleft', 'arrowright'].includes(key)) {
        world.orbit(active, partner, key === 'arrowleft' ? -.17 : .17);
      } else if (Object.hasOwn(directions, key)) {
        world.keys.add(directions[key]);
        if (key !== 'shift') hideHint();
      } else if (!e.repeat && ['enter', 'r', 'e'].includes(key)) {
        if (active) read();
        else if(!world.center())actions.find();
      } else return;
    } else return;
    e.preventDefault();
    e.stopPropagation();
  });
  listeners(stage, 'keyup', e => {
    const key=e.key.toLowerCase();
    if(key==='e')greeting.end('e');
    world.keys.delete(directions[key]);
  });
  listeners(stage, 'focusout', e => {
    world.keys.clear();
    if(!stage.contains(e.relatedTarget) || e.target===canvas)greeting.cancel();
  });
  listeners(stage, 'click', e => {
    if (panel && e.target === stage) openPanel();
  });
  listeners(canvas, 'pointermove', e => {
    if ((e.buttons & 1) && (e.movementX || e.movementY)) hideHint();
  });
  listeners(canvas, 'webglcontextlost', () => {
    ui('warning').textContent = 'The graphics connection was lost. You can still use the reading room.';
    ui('warning').hidden = false;
    openPanel('menu');
  });
  listeners(canvas, 'webglcontextrestored', () => { ui('warning').hidden = true; });
  toCanvas();
  return { destroy, update, focus, reading, journal };
}
