import './panels.css';
import './home.css';
import './ask.css';
import './reader.css';
import './today.css';
import { createAsk } from './ask.js';
import { createToday } from './today.js';
import { loadSnapshot, fetchSnapshot, fetchReading, attachmentListing, attachmentBlob } from './session.js';
import { createReader, fromSnapshot } from './reader.js';
import { createChapters } from './chapters.js';
import { createJournal } from './journal-editor.js';
import { createWalks } from './walks.js';
import { describe, createViewer } from './media.js';
import { eligible, inArea, readingInArea, scopedMedia } from './browse.js';
import { readingRoom } from './room.js';
import { mountCollection } from './collection.js';

const $ = (selector) => document.querySelector(selector);
const params = new URLSearchParams(location.search);
function lighting(morning) {
  document.documentElement.dataset.light = morning ? 'morning' : 'dusk';
  const label = morning ? 'Switch to dark mode' : 'Switch to light mode';
  $('#theme').textContent = $('#light').title = label;
  $('#light').setAttribute('aria-label', label);
}
lighting(false);
$('#light').onclick = $('#theme').onclick = () => {
  lighting(document.documentElement.dataset.light !== 'morning');
  $('.tools').open = false;
};

async function launch() {
  const sample = import.meta.env.MODE === 'sample';
  const viewChoice = $('#memory-view');
  let memoryView = viewChoice.value = 'memories';
  let switching = false;
  let snapshot = sample ? null : await loadSnapshot(memoryView);
  let listing = {};
  if ((import.meta.env.DEV || sample) && !snapshot) {
    const { demoSnapshot, demoMedia } = await import('./demo.js');
    snapshot = { ...demoSnapshot(), demo: true };
    const media = await demoMedia(4);
    listing.images = media
      .slice(0, snapshot.records.length)
      .map(({ item, blob }, i) => ({ ...item, blob, memoryLinks: [{ memoryId: snapshot.records[i].id }] }));
  }
  if (!snapshot) {
    $('#loading').textContent = 'This link expired or the Garden closed. Open a fresh Garden link on this computer.';
    return;
  }
  if (!snapshot.demo) listing = await attachmentListing();
  const home = $('#home'),
    scope = () => {
      const visibility = $('#visibility').value || undefined, sensitivity = $('#sensitivity').value || undefined;
      const privacy = visibility || sensitivity ? {visibility, sensitivity} : undefined;
      return { area: $('#area').value, memoryView, includeKeepsakes: $('#keepsakes').checked, privacy };
    };
  const questions = $('#ask'), choices = [viewChoice, $('#area'), $('#visibility'), $('#sensitivity')].map(el => el.closest('label'));
  const questionScope = () => ({ ...scope(), includeKeepsakes: false });
  let returnTo, extra, askRows = new Map();
  const viewer = createViewer($('#viewer'));
  const state = {},
    editorSets = new Map();
  let view,
    scoped,
    media,
    collection,
    editors,
    scene,
    page = 0,
    mustRefresh = false,
    refreshing = false;
  let walked = [],
    galleryRequest = 0;
  function rescope() {
    extra = null;
    scoped = inArea(snapshot.records, scope());
    askRows = new Map((scope().includeKeepsakes ? inArea(snapshot.records, questionScope()) : scoped).map(r => [r.id,r]));
    media = scopedMedia(listing, scoped.filter(eligible), scope());
  }
  rescope();
  function all() {
    if (!questions.hidden) return [...askRows.values()];
    if (view === 'today') return scoped.filter(eligible);
    return [...new Map([...scoped, ...room.rows, ...(extra ? [extra] : [])].map(r => [r.id, r])).values()];
  }
  function get(id) {
    if (questions.hidden && view === 'today') return scoped.find(r => r.id === id && eligible(r));
    if (questions.hidden) return extra?.id === id ? extra : room.byId(id) ?? scoped.find(r => r.id === id);
    const stored = askRows.get(id), hit = ask.byId(id);
    // Prefer the full snapshot over a clipped passage from the same revision.
    return stored && !(hit?.revision > stored.revision) ? stored : hit;
  }
  async function getFull(id) {
    if (snapshot.demo) {
      const row = get(id);
      if (!row) return null;
      const attachments = media.images
        .filter((i) => i.memoryLinks.some((l) => l.memoryId === id))
        .map((i) => ({
          ...i,
          acquisition: i.acquisitions[0],
          link: i.memoryLinks.find(link => link.memoryId === id),
          sample: true,
        }));
      return { ...fromSnapshot(row, all()), partial: false, attachments, length: row.content.length };
    }
    const info = await fetchReading(id, listing, memoryView, !!snapshot.liveRevision);
    if (!info || info.filtered) return info;
    if (document.documentElement.hasAttribute('data-readonly')) delete info.curation;
    const current = readingInArea(info, questions.hidden ? scope() : questionScope(), new Set(all().map(r => r.id)));
    return current || { filtered: true };
  }
  const reader = createReader($('#reader'), {
    fetchReading: getFull,
    snapshotOf: get,
    all,
    order: () => scoped.map((r) => r.id),
    onTag(tag) {
      room.reset();
      $('#clue').value = '#' + tag;
      void show('read');
      $('#clue').focus();
    },
    walk,
    onDisplay(id) {
      today.remember(id);
      if (scene) $('#reader').toggleAttribute('data-flower', scene.reading(id));
    },
    onRender: root => scene?.journal(root),
    onClose() {
      scene?.reading(null);
      $('#reader').removeAttribute('data-flower');
      home.inert = false;
      if (mustRefresh) void refresh();
    },
    onCurate() {
      mustRefresh = true;
      if (!reader.isOpen) void refresh();
    },
  });
  function read(id, from = document.activeElement, order = null, lens) {
    if (!get(id)) return;
    home.inert = true;
    reader.open(id, from, order, lens);
  }
  const room = readingRoom({
    snapshot: () => snapshot,
    records: () => scoped,
    scope,
    read,
    walk,
    getFull,
    changed: coverage,
  });
  const ask = createAsk(questions, {
    snapshot: () => snapshot, scope: questionScope, read, walk, dismiss: dismissAsk,
    canWalk: () => !params.has('nowebgl') && !unavailable,
  });
  const today = createToday($('#today'), {
    snapshot: () => snapshot, scope, read,
    includeWorking() {
      if (switching || memoryView !== 'memories') return;
      viewChoice.value = 'all';
      viewChoice.dispatchEvent(new Event('change'));
    },
  });
  let unavailable = false;
  function openAsk() {
    if (!questions.hidden || home.inert || !view) return;
    returnTo = document.activeElement;
    $('.tools').open = false;
    $('#ask-scope').append(...choices);
    $('main').inert = $('.mast').inert = true;
    scene?.askVisible(true);
    ask.open();
  }
  function dismissAsk() {
    if (questions.hidden) return;
    ask.close();
    scene?.askVisible(false);
    $('#garden-scope').prepend(...choices);
    $('main').inert = $('.mast').inert = false;
    if (returnTo?.isConnected) returnTo.focus({preventScroll:true});
    returnTo = null;
  }
  function notice(message = '') {
    $('#notice').hidden = !message;
    $('#notice').textContent = message;
  }
  function coverage() {
    const label = snapshot.demo ? 'Sample Garden' : snapshot.liveRevision ? 'Live Garden' : 'Offline snapshot';
    const recent = scoped.length + ' in this view' + (snapshot.records.length < snapshot.total ? ' · Partial snapshot' : '');
    $('#coverage').textContent =
      label +
      '  ·  ' +
      (view === 'read' && snapshot.liveRevision && !room.history ? 'Searching all eligible records' : recent);
  }
  function library() {
    const key = JSON.stringify(scope());
    const data = { ...snapshot, records: scoped };
    if (!editorSets.has(key))
      editorSets.set(key, {
        chapters: createChapters(data, read),
        walks: createWalks(data, read),
        journal: createJournal(data, read),
      });
    editors = editorSets.get(key);
    editors.chapters.update(scoped, media.images);
    editors.walks.update(scoped, media.images);
    editors.journal.update(data);
    for (const [name, editor] of Object.entries(editors)) editor.mount($('.rp' + name));
  }
  const thumbnails = new Set();
  const thumbnailLoaders = new WeakMap();
  const observer =
    typeof IntersectionObserver === 'function'
      ? new IntersectionObserver((changes, observer) => {
          for (const { target, isIntersecting } of changes) {
            if (!isIntersecting) continue;
            observer.unobserve(target);
            const load = thumbnailLoaders.get(target);
            thumbnailLoaders.delete(target);
            void load?.();
          }
        })
      : null;
  function clearGallery() {
    galleryRequest++;
    observer?.disconnect();
    for (const url of thumbnails) URL.revokeObjectURL(url);
    thumbnails.clear();
    $('#media-list').replaceChildren();
  }
  function gallery() {
    clearGallery();
    const request = galleryRequest;
    const query = $('#media-clue').value.toLowerCase().trim();
    const photos = media.images
      .map((item) => ({ ...describe(item), item, load: async () => item.blob || attachmentBlob(item.sha256) }))
      .filter((file) => file.text.includes(query));
    const list = $('#media-list');
    $('#media-notice').textContent =
      photos.length +
      ' items in this view' +
      (media.withheld || media.truncated ? ' · Some media is withheld or outside this snapshot.' : '');
    photos.forEach((file, index) => {
      const entry = document.createElement('div');
      const b = document.createElement('button');
      b.textContent = file.title;
      if (file.kind === 'image' && observer) {
        const img = document.createElement('img');
        img.alt = '';
        thumbnailLoaders.set(img, async () => {
          const blob = await file.load().catch(() => null);
          if (!img.isConnected || galleryRequest !== request) return;
          if (!blob) {
            img.remove();
            return;
          }
          const url = URL.createObjectURL(blob);
          thumbnails.add(url);
          img.src = url;
        });
        b.prepend(img);
        observer.observe(img);
      }
      const meta = document.createElement('small');
      meta.textContent = file.kind + ' · ' + file.variant;
      entry.append(b, meta);
      for (const link of file.item.memoryLinks) {
        const r = get(link.memoryId);
        if (!r) continue;
        const source = document.createElement('button');
        source.textContent = 'Read ' + r.title;
        source.onclick = () => read(r.id, source);
        entry.append(source);
      }
      b.onclick = () => {
        home.inert = true;
        viewer.open(photos, index, () => {
          home.inert = false;
          b.focus();
        });
        $('#viewer .v-close').focus();
      };
      list.append(entry);
    });
  }
  $('#media-clue').oninput = gallery;
  function walk(id) {
    const target = get(id);
    dismissAsk();
    const row = scoped.find(r => r.id === id);
    if (target && eligible(target) && (!row || target.revision > row.revision)) {
      extra = target;
      if (scene && !walked.some(r => r.id === id && r.revision === target.revision)) {
        walked = all().filter(eligible);
        scene.update(walked);
      }
    }
    if (view === 'walk' && scene && scene.focus(id)) return;
    void show('walk', id);
  }
  async function startWalk(token, id) {
    const land = $('#landscape');
    land.textContent = 'Opening your garden…';
    try {
      if (params.has('nowebgl')) throw Error();
      const { createWalk, loadGarden } = await import('../eden/main.js');
      if (token !== page) return;
      const garden = await loadGarden();
      if (token !== page) {
        garden.dispose();
        return;
      }
      land.replaceChildren();
      walked = all().filter(eligible);
      scene = createWalk(land, {
        garden,
        records: walked,
        filters: $('.filters'),
        onRead: (key, ids, lens) => read(key, document.activeElement, ids, lens),
        onAsk: openAsk,
        onToday: () => show('today'),
        onExit: () => show('read'),
        onGallery: () => show('gallery'),
      });
      unavailable = false;
      if (!questions.hidden) scene.askVisible(true);
      if (id && !scene.focus(id)) notice('The selected record is outside this walk.');
    } catch (error) {
      if (import.meta.env.DEV) console.error(error);
      if (token !== page) return;
      unavailable = true;
      await show('read');
      notice(
        'The 3D walk could not open. You can still read and search here. Check WebGL 2 support before trying again.'
      );
    }
  }
  async function show(next, id, keepAsk = false) {
    if (next === 'ask') return openAsk();
    if (!keepAsk) dismissAsk();
    const token = ++page;
    clearGallery();
    collection?.destroy();
    collection = null;
    scene?.destroy();
    scene = null;
    walked = [];
    $('#landscape').replaceChildren();
    if (editors) {
      for (const [name, editor] of Object.entries(editors)) {
        editor.unmount();
        $('.rp' + name).replaceChildren();
      }
      editors = null;
    }
    const entered = view !== next;
    if (entered && view === 'today') today.close();
    view = next;
    home.toggleAttribute('data-walk', view === 'walk');
    home.toggleAttribute('data-room', view === 'read' || view === 'today');
    $('.tools').open = false;
    for (const button of document.querySelectorAll('button[data-view]:not([data-view="ask"])'))
      button.setAttribute('aria-pressed', String(button.getAttribute('data-view') === next));
    for (const [section, name] of Object.entries({
      room: 'read',
      today: 'today',
      landscape: 'walk',
      gallery: 'gallery',
      library: 'library',
    }))
      $('#' + section).hidden = view !== name;
    $('#collection').hidden = !['timeline', 'letters', 'preservation'].includes(view);
    notice();
    coverage();
    if (view === 'today') {
      if (entered) $('#today-name').focus({ preventScroll: true });
      await today.open();
      return;
    }
    if (view === 'read') {
      if (!room.rows.length) await room.query();
      return;
    }
    if (view === 'walk') {
      await startWalk(token, id);
      return;
    }
    if (view === 'library') {
      library();
      return;
    }
    if (view === 'gallery') {
      gallery();
      return;
    }
    collection = mountCollection($('#collection'), {
      view,
      records: scoped,
      read,
      listing: media,
      live: !!snapshot.liveRevision,
      total: snapshot.total,
      workspaceId: snapshot.workspaceId,
      generation: snapshot.generation,
      state,
      ...scope(),
    });
  }
  function changeScope(keepSearch = false) {
    room.reset({keepSearch});
    $('#media-clue').value = '';
    rescope();
    ask.clear();
    if (view === 'walk') {
      walked = scoped.filter(eligible);
      coverage();
      scene?.update(walked);
    } else if (view === 'read') {
      coverage();
      void room.query();
    } else void show(view, undefined, true);
  }
  $('#visibility').onchange = $('#sensitivity').onchange = $('#area').onchange = $('#keepsakes').onchange = () => changeScope();
  viewChoice.onchange = async () => {
    const requested = viewChoice.value;
    if (requested === memoryView || switching) return;
    const focused = document.activeElement === viewChoice;
    switching = viewChoice.disabled = true;
    viewChoice.value = memoryView;
    try {
      const next = snapshot.demo ? snapshot : await fetchSnapshot(undefined, requested);
      if (!next || next.workspaceId !== snapshot.workspaceId || next.generation !== snapshot.generation ||
          reader.isOpen || viewer.isOpen) throw Error();
      const mediaNext = next.liveMediaRevision !== snapshot.liveMediaRevision ? await attachmentListing() : listing;
      if (reader.isOpen || viewer.isOpen) throw Error();
      snapshot = next;
      listing = mediaNext;
      memoryView = viewChoice.value = requested;
    } catch {
      const message = 'Could not switch memory views. Your previous selection is still open.';
      if (questions.hidden) notice(message);
      else $('#ask-status').textContent = message;
      return;
    } finally {
      switching = viewChoice.disabled = false;
      if (focused && document.activeElement === document.body) viewChoice.focus({preventScroll:true});
    }
    notice();
    changeScope(true);
  };
  for (const button of document.querySelectorAll('button[data-view]')) {
    const next = button.getAttribute('data-view');
    button.addEventListener('click', () => {
      if (view !== next) void show(next);
    });
  }
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') $('.tools').open = false;
    if (
      !home.inert && questions.hidden &&
      (e.key.toLowerCase() === 'q' || (e.key === '/' && (view === 'walk' || view === 'read'))) &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.altKey &&
      e.target instanceof Element &&
      !e.target.closest('input,textarea,select,[contenteditable]')
    ) {
      e.preventDefault();
      if (view === 'read' && e.key === '/') $('#clue').focus();
      else if (!e.repeat) openAsk();
    }
  });
  document.addEventListener('click', (e) => {
    if (!(e.target instanceof Element)) return;
    if (!e.target.closest('.tools')) $('.tools').open = false;
    if (!e.target.closest('#filters')) $('#filters').open = false;
  });
  // Never replace an open draft, selected files, the active reader or a pending search on a poll.
  async function refresh() {
    if (!snapshot.liveRevision || document.hidden || reader.isOpen || viewer.isOpen || refreshing || switching || !questions.hidden) return;
    if (!mustRefresh && !['read', 'walk', 'today'].includes(view)) return;
    const epoch = page;
    refreshing = true;
    try {
      const previous = snapshot;
      const next = await fetchSnapshot(mustRefresh ? undefined : snapshot.liveRevision, memoryView);
      if (switching || previous !== snapshot) return;
      if (!next) throw Error();
      if (next.unchanged) {
        if ($('#notice').textContent.startsWith('Could not refresh.')) notice();
        return;
      }
      const mediaNext = next.liveMediaRevision !== snapshot.liveMediaRevision ? await attachmentListing() : listing;
      if (switching || previous !== snapshot || page !== epoch || reader.isOpen || viewer.isOpen || !questions.hidden) return;
      if (next.workspaceId !== snapshot.workspaceId || next.generation !== snapshot.generation) {
        notice('The Garden identity changed. Open a fresh owner link before continuing.');
        return;
      }
      mustRefresh = false;
      snapshot = next;
      listing = mediaNext;
      ask.clear();
      rescope();
      notice();
      const focus = document.activeElement?.closest('#matches button')?.getAttribute('data-id');
      if (view === 'read') {
        await room.query();
        if (focus) $('#matches button[data-id="' + CSS.escape(focus) + '"]')?.focus({ preventScroll: true });
      } else {
        room.reset();
        if (scene) {
          walked = scoped.filter(eligible);
          scene.update(walked);
        } else await show(view);
      }
      coverage();
    } catch {
      notice('Could not refresh. Displaying the last available snapshot.');
    } finally {
      refreshing = false;
    }
  }
  $('#loading').remove();
  $('main').hidden = false;
  const initial = params.get('view');
  await show(initial && ['read', 'today', 'timeline', 'library', 'gallery', 'letters', 'preservation'].includes(initial)
    ? initial : 'walk');
  if (initial === 'ask') openAsk();
  if (snapshot.liveRevision) setInterval(refresh, 5000);
}
launch().catch(() => {
  const message = $('#loading') || $('#notice');
  message.hidden = false;
  message.textContent = 'The Garden could not finish opening. Reopen the local Garden link and try again.';
});
