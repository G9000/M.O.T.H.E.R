import './style.css';
import './journal.css';
import './wander.css';
import { walkPool, makeWalk } from './wander.js';
import { nearGate, vistas } from './trails.js';
import { BATCH, PLACES, eventOn, filtered, recordedOn, locationName, outside } from './navigation.js';
import { splitClue, hasTags, resultCount } from '../garden/browse.js';
import { LIGHTS } from './lighting.js';
export { loadGarden } from './resources.js';
import { createWorld } from './world.js';
import { highlights, joystick } from './highlights.js';
import { controls } from './controls.js';
import { readingLabel, recordDate, readingTitle, markerDetail } from '../garden/identity.js';
import { memoryLabel, revealCurrent } from '../garden/reading-nav.js';
import { openingLine } from '../garden/prose.js';
import { keep, recall } from '../garden/reading-style.js';
import { walkSettings } from './settings.js';
import { mountJournal } from './journal.js';
import { journey, pathIndex } from './paths.js';
import { createGreeting } from './statue.js';
import { walkSound } from './sound.js';
import pianoTrack from './the-long-way-home.mp3';

const footsteps = Object.values(import.meta.glob('../../public/audio/footstepOnGrass*Medium.ogg', {
  query: '?inline', eager: true, import: 'default',
}));

function setOptions(select, items) {
  const prior = select.value;
  select.replaceChildren(...items.map(([value, label]) => new Option(label, value)));
  if (items.some(([value]) => value === prior)) select.value = prior;
}

const directions = {
  w: 'w', s: 's', a: 'a', d: 'd', shift: 'shift',
  arrowleft: 'left', arrowright: 'right', arrowup: 'up', arrowdown: 'down',
};

export function createWalk(root, { garden, records, onRead, onExit, onToday, onGallery, onAsk, filters }) {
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
  const paths=ui('trail'),pathLabel=ui('trailLabel'),home=action('return'),wander=action('wander');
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
  for(const [index,name] of vistas.entries()){
    const button=document.createElement('button');
    button.type='button';
    button.textContent=name;
    listeners(button,'click',()=>{
      deselect();
      openPanel();
      hideHint();
      world.visit(index);
    });
    ui('vistas').append(button);
  }
  action('today').hidden = !onToday;
  let world, opened, active, page = 0, choices = [], stops = [], inspecting = false, partner = false;
  const toCanvas = () => canvas.focus({ preventScroll: true });
  const greeting = createGreeting(ui('greet'), canvas, signal);
  const sound = walkSound(ui, signal, pianoTrack, footsteps);
  const trail = journey();
  let links = pathIndex([]), related = [], linkAt = 0;
  const pins = highlights(ui('markers'), {
    choose, highlight: stop => world.highlight(stop), listen:listeners, connections: id => links.count(id),
  });
  let resetStick, named=true;
  const panels = { help: select('.sg-help'), find: drawer, menu: select('.sg-menu'), paths: select('.sg-paths'), album: select('.sg-album') };
  const walkLabel = canvas.getAttribute('aria-label');
  function scenery(enabled) {
    if (stage.hasAttribute('data-scenery')===enabled) return;
    if (enabled && active) deselect();
    stage.toggleAttribute('data-scenery',enabled);
    canvas.setAttribute('aria-label',enabled ? 'Scenery only. Tap or press Escape to return to the Garden walk.' : walkLabel);
    world.configure({scenery:enabled});
    toCanvas();
  }
  let panel = '', asking = false;
  let pool = [], walk = [], stopAt = 0;
  const allowed = new Set();
  const seen = new Set();

  function endWalk() {
    if (!walk.length) return;
    walk = [];
    world.endGuide();
    delete stage.dataset.wander;
    stage.classList.remove('sg-over-cutting');
    ui('step').hidden = ui('flight').hidden = true;
    action('continue').hidden = action('album').hidden = true;
    ui('studies').replaceChildren();
    ui('clue').title = ui('clue').textContent = '';
  }
  function startWalk() {
    if (!pool.length) return;
    const previous = walk[0]?.record.id;
    const seed = !previous && active?.record.id;
    openPanel();
    endWalk();
    trail.clear();
    if (pool.every(row => seen.has(row.id))) {
      seen.clear();
      if (previous && pool.length > 1) seen.add(previous);
    }
    walk = makeWalk(pool,links,seen,seed);
    stopAt = 0;
    travel(walk[0].record.id === seed);
  }
  function travel(alreadyHere = false) {
    const index = choices.findIndex(r => r.id === walk[stopAt].record.id);
    if (index < 0) { endWalk(); return; }
    if (page !== Math.floor(index / BATCH)) {
      page = Math.floor(index / BATCH);
      drawRecords(true);
    } else deselect(true);
    const stop = stops[index % BATCH];
    stage.dataset.wander = 'flying';
    ui('flight').hidden = false;
    ui('destinationBed').textContent = (stopAt+1)+' / '+walk.length+' · '+PLACES[stop.place].name;
    toCanvas();
    world.fly(stop,alreadyHere);
  }
  function arrive(stop) {
    stage.dataset.wander = 'visiting';
    ui('flight').hidden = true;
    const { record, reason } = walk[stopAt];
    seen.add(record.id);
    ui('step').hidden = false;
    ui('progress').textContent = (stopAt+1)+' / '+walk.length;
    ui('clue').title = ui('clue').textContent = reason;
    action('previousStop').hidden = stopAt === 0;
    action('continue').hidden = stopAt+1 === walk.length;
    action('album').hidden = !action('continue').hidden;
    choose(stop,false,true);
  }
  function previewCutting(index) {
    const items = ui('studies').children;
    if (index < 0 || !items[index] || items[index].hasAttribute('data-lit')) return;
    for (let i=0;i<items.length;i++) items[i].toggleAttribute('data-lit', i===index);
    world.highlightCutting(index);
  }
  function finishWalk() {
    stage.dataset.wander = 'album';
    action('again').hidden = pool.length < 2;
    ui('studies').replaceChildren(...walk.map(({record},index)=>{
      const button=document.createElement('button');
      button.type='button';
      const title=document.createElement('strong');
      title.textContent=readingTitle(record);
      const detail=document.createElement('small');
      detail.textContent=recordDate(record);
      button.append(title,detail);
      button.title='Revisit '+title.textContent;
      button.onfocus=button.onpointerenter=()=>previewCutting(index);
      button.onclick=()=>{
        openPanel();
        selectIndex(choices.findIndex(r=>r.id===record.id));
      };
      return button;
    }));
    openPanel('album');
    world.gather(walk.map(step=>step.record));
  }
  function nextStop(){
    if (stopAt+1 >= walk.length) finishWalk();
    else { stopAt++; travel(); }
  }
  function askVisible(value) {
    asking = value;
    world.pause(asking || !!panel);
  }
  function openPanel(name = '') {
    scenery(false);
    if (panel === 'paths' && name !== panel) world.compare(null);
    if (panel === 'album' && name !== panel) {
      deselect();
      world.go('start');
    }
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
    world.pause(asking || !!name);
    canvas.tabIndex = name ? -1 : 0;
    if (name === 'find') {
      panels.find.scrollTop = 0;
      ui('search').focus({preventScroll:true});
      revealCurrent(ui('list'));
    } else if (name === 'paths') action('follow').focus({preventScroll:true});
    else if (name) panels[name].querySelector('button').focus({ preventScroll: true });
    else toCanvas();
  }
  const togglePanel = name => openPanel(panel === name ? '' : name);
  const hideHint = () => stage.classList.add('sg-moved');
  function deselect(keepWalk = false) {
    if (!keepWalk) endWalk();
    active = null;
    ui('list').querySelector('[aria-current]')?.removeAttribute('aria-current');
    inspecting = partner = false;
    card.hidden = true;
    world.clear();
    stage.toggleAttribute('data-selected', !!active);
  }
  function showCard() {
    const { record, place, appearance, companion } = active;
    const list = ui('list');
    list.querySelector('[aria-current]')?.removeAttribute('aria-current');
    list.children[stops.findIndex(stop => stop.record.id === record.id)]?.setAttribute('aria-current', 'true');
    const specimen = partner ? companion.form : appearance.form;
    const placeName = active.cutting ? 'Garden entrance' : PLACES[place].name;
    here.textContent = placeName;
    ui('title').title = ui('title').textContent = readingTitle(record);
    const opening = inspecting ? '' : openingLine(record);
    ui('opening').hidden = !opening;
    ui('opening').textContent = opening;
    ui('species').textContent = specimen;
    ui('site').textContent = partner ? 'Companion to ' + appearance.form :
      (active.cutting ? 'Cutting from ' : '') + PLACES[place].name;
    ui('dateLine').textContent = inspecting ? 'Drag to rotate' : recordDate(record);
    ui('kindLine').textContent = (record.pinned ? '★ ' : '') + readingLabel(record);
    ui('inspectLabel').textContent = inspecting ? 'Back' : 'Inspect';
    related = links.from(record.id);
    action('paths').hidden = inspecting || !related.length;
    ui('pathCount').textContent = related.length + (related.length === 1 ? ' path' : ' paths');
    const back = trail.previous && choices.find(r => r.id === trail.previous);
    action('retrace').hidden = !back || inspecting;
    if (back) action('retrace').querySelector('span').textContent = 'Back to ' + readingTitle(back);
    action('pair').hidden = !inspecting;
    action('pair').textContent = partner ? 'Original' : 'Companion';
    action('prev').hidden = action('next').hidden = choices.length < 2;
    stage.toggleAttribute('data-selected', !!active);
  }
  function showPath(position) {
    if (!active || inspecting || !related.length) return;
    linkAt = (position + related.length) % related.length;
    const link = related[linkAt];
    ui('pathPosition').textContent = (linkAt + 1) + ' of ' + related.length;
    ui('origin').title = ui('origin').textContent = readingTitle(active.record);
    ui('destination').title = ui('destination').textContent = readingTitle(link.record);
    ui('originDetail').textContent = markerDetail(active.record);
    ui('destinationDetail').textContent = markerDetail(link.record);
    ui('relation').textContent = link.direct ? 'Saved link' : 'In common';
    ui('reason').textContent = link.reason;
    panels.paths.toggleAttribute('data-direct', link.direct);
    action('previousPath').hidden = action('nextPath').hidden = related.length < 2;
    if (panel !== 'paths') openPanel('paths');
    world.compare(link);
  }
  function followPath(back) {
    const to = back ? trail.back() : related[linkAt]?.record.id;
    const index = choices.findIndex(r => r.id === to);
    if (!active || index < 0) return;
    if (!back) trail.follow(active.record.id, to);
    openPanel();
    selectIndex(index, false, true);
  }
  function choose(stop, linked = false, guided = false) {
    if (!stop) return;
    if (!guided) endWalk();
    if (!linked) trail.clear();
    scenery(false);
    hideHint();
    active = stop;
    inspecting = partner = false;
    world.choose(stop,guided);
    showCard();
    openPanel();
  }
  function drawRecords(keepWalk = false) {
    deselect(keepWalk);
    const start = page * BATCH;
    stops = world.plant(choices.slice(start, start + BATCH));
    for (const [key, count] of counters) {
      count.textContent = key === 'start' ? Math.min(2, stops.length) : stops.filter(stop => stop.place === key).length;
    }
    const number = choices.length;
    const paged = number > BATCH;
    ui('pager').hidden = !paged && number > 0 && number === records.length;
    ui('total').textContent = paged ? (start + 1) + '–' + (start + stops.length) + ' of ' + number
      : number ? resultCount(number, number, true) : 'No matching memories';
    action('find').title = 'Memories · ' + number + ' · L';
    const back=action('back'), more=action('more'), focused=document.activeElement;
    back.hidden = more.hidden = !paged;
    back.disabled = page === 0;
    more.disabled = start + stops.length >= number;
    if (panel==='find' && ((focused===back && back.disabled) || (focused===more && more.disabled))) {
      const target = !back.disabled ? back : !more.disabled ? more : ui('search');
      target.focus({preventScroll:true});
    }
    ui('list').replaceChildren(...stops.map((stop, i) => {
      const button = document.createElement('button');
      button.type = 'button';
      button.dataset.index = String(i);
      const meta = [readingLabel(stop.record), PLACES[stop.place].name, recordDate(stop.record)];
      const count = links.count(stop.record.id);
      if (count) meta.push(count + (count === 1 ? '\u00a0path' : '\u00a0paths'));
      button.innerHTML = memoryLabel(stop.record, meta.filter(Boolean).join(' · '));
      return button;
    }));
    ui('list').scrollTop = 0;
  }
  function rebuild(keepId, refreshing = false) {
    if (panel === 'album') openPanel();
    endWalk();
    const restoreLens = inspecting, restoreCompanion = partner, atEntrance = active?.cutting;
    const focused = document.activeElement;
    const list = ui('list');
    const focusedId = focused instanceof HTMLButtonElement && list.contains(focused)
      ? stops[Number(focused.dataset.index)]?.record.id : null;
    const oldScroll = list.scrollTop;
    const {clue,tags}=splitClue(ui('search').value.trim().toLowerCase());
    choices = filtered(records, {
      place: ui('place').value, pinned: ui('pinned').checked,
      date: ui('date').value, basis: ui('basis').value,
    }).filter(r=>hasTags(r, tags) && (!clue || (r.title || 'Untitled record').toLowerCase().includes(clue)));
    const previous = choices.findIndex(r => r.id === keepId);
    const previousLink = panel === 'paths' ? related[linkAt]?.record.id : null;
    links = pathIndex(choices);
    pool = choices.filter(r=>allowed.has(r.id));
    action('guide').hidden = ui('guideHelp').hidden = ui('flightHelp').hidden = !pool.length;
    if (!pool.length) action('wander').hidden = true;
    world.configure({guide:!!pool.length});
    if (previous < 0) trail.clear();
    else trail.prune(new Set(choices.map(r => r.id)));
    page = previous >= 0 ? Math.floor(previous / BATCH) : Math.min(page, Math.max(0, Math.ceil(choices.length / BATCH) - 1));
    drawRecords();
    if (focusedId) {
      const restore = list.children[stops.findIndex(s => s.record.id === focusedId)] ?? action('close');
      restore.focus({ preventScroll: true });
    }
    if (panel === 'find' && refreshing) list.scrollTop = oldScroll;
    if (previous >= 0) {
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
    if (panel === 'paths') {
      const index = related.findIndex(link => link.record.id === previousLink);
      if (previous < 0 || index < 0) openPanel();
      else showPath(index);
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
    allowed.clear();
    for (const row of walkPool(next)) allowed.add(row.id);
    for (const id of seen) if (!allowed.has(id)) seen.delete(id);
    refreshDates();
    rebuild(active?.record.id, true);
  }
  function selectIndex(index, inReader = false, linked = false) {
    if (index < 0 || index >= choices.length) return false;
    if (page !== Math.floor(index / BATCH)) {
      page = Math.floor(index / BATCH);
      drawRecords();
    }
    if (inReader) {
      endWalk();
      trail.clear();
      active = world.cutting(choices[index].id) || stops[index % BATCH];
      inspecting = partner = false;
      world.choose(active);
      showCard();
      card.hidden = false;
    } else choose((linked && world.cutting(choices[index].id)) || stops[index % BATCH], linked);
    return true;
  }
  let motionPaused = false;
  function reading(id) {
    sound.reading(id != null);
    const match = id != null && (active?.record.id === id ||
      selectIndex(choices.findIndex(r => r.id === id), true));
    stage.toggleAttribute('data-reading', match);
    if (!match) {
      motionPaused = false;
      if (canvas.parentNode !== stage) stage.prepend(canvas);
      canvas.inert = false;
    }
    world.pause(match ? motionPaused : asking || !!panel);
    world.read(match);
    return match;
  }
  function focus(id) {
    if (signal.aborted || !records.some(r => r.id === id)) return false;
    if (!choices.some(r => r.id === id)) {
      ui('place').value = ui('date').value = ui('search').value = '';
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
    records = choices = stops = pool = walk = [];
    seen.clear();
    allowed.clear();
  }
  try {
    world = createWorld(canvas, {
      comparisonTop: () => panel === 'album' ? panels.album.offsetTop : panels.paths.offsetTop,
      onGuide:startWalk, onLand:arrive, onInterrupt:endWalk,
      garden, signal, greeting, onPick: choose, onSight:pins.update, onHover:pins.hover,
      onLocation(point,entrance,strolling,still) {
        sound.location(point, stage.dataset.wander !== 'flying');
        const invite=entrance && !!pool.length;
        if(wander.hidden===invite)wander.hidden=!invite;
        const away=outside(point.x,point.z) || strolling || nearGate(point);
        if(paths.hidden===(entrance || away))paths.hidden=!entrance && !away;
        if(home.hidden===away)home.hidden=!away;
        const label=strolling?'Stop stroll':!away?'Endless paths':still?'Next bend':'Stroll';
        if(pathLabel.textContent!==label)pathLabel.textContent=label;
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
    stage.dataset.opening = '';
    opened = world.firstFrame().then(() => { delete stage.dataset.opening; });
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
    button.querySelector('span').textContent = enabled ? 'Hide titles' : 'Show titles';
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
  function saveSettings() {
    const saved = { light:ui('light').value, named };
    for (const name of ['turn','pace']) saved[name] = Number(ui(name).value);
    for (const name of ['tap','marks','reverse']) saved[name] = ui(name).checked;
    keep('garden-walk', JSON.stringify(saved));
  }
  function restoreSettings() {
    const saved = walkSettings(recall('garden-walk', ''), LIGHTS);
    for (const name of ['turn','pace']) if (saved[name]) ui(name).value = String(saved[name]);
    for (const name of ['tap','marks','reverse']) if (name in saved) ui(name).checked = saved[name];
    if (saved.named === false) labelMode(false);
    configure();
    if (saved.light) showLight(saved.light);
  }
  function explore(){
    if(panel)openPanel();
    if(active || walk.length)deselect();
    hideHint();
    world.walkTrail();
    toCanvas();
  }
  const leaveForRoom = () => { world.keys.clear(); onExit(); };
  const actions = {
    trail:explore,trailMenu:explore,return:()=>actions.home(),
    wander:startWalk, guide:startWalk, again:startWalk, continue:nextStop, album:finishWalk,
    previousStop:()=>{ if (stopAt>0) { stopAt--; travel(); } },
    doneWalking:()=>openPanel(), returnHome:()=>openPanel(),
    skip:()=>world.skipFlight(), stop:()=>{ endWalk(); toCanvas(); },
    labels: () => {
      if(!ui('marks').checked){ui('marks').checked=true;configure();}
      labelMode(!named);
      if(panel)openPanel();
      if(active)deselect();
      saveSettings();
      toCanvas();
    },
    ask: () => { openPanel(); onAsk(); },
    paths: () => showPath(0),
    previousPath: () => showPath(linkAt - 1),
    nextPath: () => showPath(linkAt + 1),
    follow: () => followPath(false),
    retrace: () => followPath(true),
    unpair: () => openPanel(),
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
      saveSettings();
    },
    exit: leaveForRoom, room: leaveForRoom,
    today: () => { world.keys.clear(); onToday?.(); },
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
    sound.light();
  }
  const pickLight = light => { showLight(light); saveSettings(); };
  listeners(ui('light'), 'change', () => pickLight(ui('light').value));
  function journal(dialog) {
    if (!stage.hasAttribute('data-reading')) return;
    mountJournal(dialog, {
      canvas, specimen: ui('species').textContent, place: ui('site').textContent,
      paused: motionPaused, pause(value) {
        motionPaused = value;
        world.pause(value);
      },
      lights: LIGHTS, light: ui('light').value, showLight: pickLight, adjust: world.adjust,
    });
  }
  restoreSettings();
  resetStick=joystick(ui('stick'),world,listeners,hideHint);
  listeners(panels.help,'input',() => { configure(); saveSettings(); });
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
    if (key==='p' && !e.repeat && (!panel || panel==='menu') && !e.target.closest('input,select,textarea')) {
      explore();
    } else if (key==='g' && !e.repeat && pool.length && !e.target.closest('input,select,textarea')) {
      if (panel === 'album' && pool.length > 1) startWalk();
      else if (!panel && stage.dataset.wander === 'visiting') nextStop();
      else if (panel === 'menu' || (!walk.length && !panel)) startWalk();
    } else if (key===' ' && stage.dataset.wander==='flying' && e.target===canvas) {
      if(!e.repeat)world.skipFlight();
    } else if ((key==='q' || key==='/') && !e.repeat && !e.target.closest('input,select,textarea')) {
      actions.ask();
    } else if (panel === 'paths' && (key === 'arrowleft' || key === 'arrowright')) {
      if (!e.repeat && related.length > 1) showPath(linkAt + (key === 'arrowright' ? 1 : -1));
    } else if (key === 'c' && active && !inspecting && !e.repeat && (!panel || panel === 'paths')) {
      if (panel) openPanel();
      else actions.paths();
    } else if (!panel && key==='f' && !e.repeat) {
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
    } else if (!panel && stage.dataset.wander === 'flying' && ['enter','e','r'].includes(key) && e.target===canvas) {
      if(!e.repeat)world.skipFlight();
    } else if (!panel && (e.target === canvas || e.target.closest('[data-key]') ||
               (key!=='enter' && e.target.closest('.sg-caption')))) {
      if(key==='h'&&!e.repeat) { scenery(false); actions.labels(); }
      else if (stage.dataset.wander==='visiting' && ['arrowleft','arrowright'].includes(key)) {
        if (!e.repeat) (key==='arrowleft' ? actions.previousStop : nextStop)();
      } else if(active && !inspecting && ['arrowleft','arrowright'].includes(key))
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
  listeners(stage, 'pointermove', e => {
    if (panel !== 'album') return;
    const hit = e.target===stage ? world.cuttingAt(e.offsetX,e.offsetY) : -1;
    stage.classList.toggle('sg-over-cutting',hit>=0);
    if (hit>=0) previewCutting(hit);
  });
  listeners(stage, 'click', e => {
    if (!panel || e.target !== stage) return;
    const hit = panel==='album' ? world.cuttingAt(e.offsetX,e.offsetY) : -1;
    if (hit>=0) ui('studies').children[hit].click();
    else openPanel();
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
  return { destroy, update, focus, reading, journal, askVisible, opened };
}
