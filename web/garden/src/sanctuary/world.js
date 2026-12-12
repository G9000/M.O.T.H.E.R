import * as T from 'three';
import { atmosphere, lake } from './light.js';
import { buildings } from './buildings.js';
import { grove, lawn } from './grove.js';
import { createKeeper } from './keeper.js';
import { journey, closest } from './journey.js';
import { enchantment } from './magic.js';
import { disposeTree, vec } from './shapes.js';
import { closeUp, pointerHit, specimens } from './specimens.js';

export function createWorld(canvas, { signal, onPick, onMove, onGuide, onLight }) {
  const renderer = new T.WebGLRenderer({ canvas, alpha: false, antialias: true });
  const scene = new T.Scene();
  const camera = new T.PerspectiveCamera(56, 1, .05, 228);
  camera.rotation.order = 'YXZ';
  const keys = new Set();
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const keeper = createKeeper(), quest = journey(), { player } = quest;
  const magic = enchantment(scene, quest);
  scene.add(keeper.group);
  let tilt = .095, zoom = 4.65, mirrorAt = -Infinity, pendingMirror = true;
  let viewing = false, paused = false, slowFrames = 0;
  let ground, pond, seasonGroup, setLight, plot, frame, observer;
  let inspect = null, drag = null, dirty = true, visible = true;
  let last = 0, lastDraw = 0, elapsed = 0, slow = false;
  const mark = new T.Mesh(new T.TorusGeometry(.33, .018, 5, 48), new T.MeshBasicMaterial({ color: '#fff1b3' }));
  mark.rotation.x = -Math.PI / 2;
  mark.visible = false;
  scene.add(mark);

  function release() {
    cancelAnimationFrame(frame);
    observer?.disconnect();
    disposeTree(scene);
    magic.dispose();
    pond?.dispose();
    renderer.dispose();
    renderer.forceContextLoss();
  }
  function position(eye, aim) {
    camera.near = .05;
    camera.updateProjectionMatrix();
    camera.position.set(...eye);
    camera.lookAt(...aim);
    camera.updateMatrixWorld();
    dirty = true;
  }
  function leaveLens() {
    if (!inspect) return;
    disposeTree(inspect.group);
    plot.group.visible = true;
    inspect = null;
  }
  function chase() {
    // The camera tracks the keeper on land. Jump height is deliberately
    // damped so the horizon remains legible throughout a leap.
    const distance = zoom * Math.cos(tilt);
    // Cull scenery between the chase camera and the back of the keeper.
    const near = Math.max(.05, zoom - 1.65);
    if (camera.near !== near) {
      camera.near = near;
      camera.updateProjectionMatrix();
    }
    camera.position.set(player.x + distance * Math.sin(player.yaw),
      1.89 + zoom * Math.sin(tilt) + player.height * .23, player.z + distance * Math.cos(player.yaw));
    camera.rotation.set(-tilt, player.yaw, 0, 'YXZ');
    camera.updateMatrixWorld();
    dirty = true;
  }
  function clear() {
    leaveLens();
    viewing = mark.visible = false;
    keeper.group.visible = magic.group.visible = true;
    chase();
  }
  function go(place) {
    quest.go(place);
    tilt = .095;
    zoom = 4.65;
    clear();
  }
  function choose(stop) {
    leaveLens();
    quest.arrive(stop.eye, stop.center.toArray());
    viewing = mark.visible = true;
    keeper.group.visible = magic.group.visible = false;
    mark.position.set(stop.x, .23, stop.z);
    position(stop.eye, stop.center);
  }
  function orbit(stop, partner, turn = 0) {
    if (!inspect || inspect.stop !== stop || inspect.partner !== partner) {
      leaveLens();
      // Isolate the selected plant so even the shortest river stone can be
      // examined without other stems crossing the line of sight.
      inspect = { stop, turn: 0, partner, group: closeUp(stop, partner) };
      plot.group.visible = false;
      scene.add(inspect.group);
    }
    inspect.turn += turn;
    const center = partner ? stop.partner : stop.center;
    const range = partner ? .59 : .82, t = inspect.turn;
    mark.visible = false;
    const aim = center.clone();
    aim.y -= (partner ? .086 : .11) + (stop.appearance.stone && !partner ? .08 : 0);
    position([center.x + Math.sin(t) * range, center.y + range * .68, center.z + Math.cos(t) * range], aim);
  }
  function showSeason(value) {
    if (seasonGroup) disposeTree(seasonGroup);
    seasonGroup = grove(ground, value);
    scene.add(seasonGroup);
    dirty = true;
  }
  function plant(records) {
    clear();
    if (plot) disposeTree(plot.group);
    plot = specimens(records);
    scene.add(plot.group);
    return plot.stops;
  }
  function resize() {
    const width = canvas.clientWidth, height = canvas.clientHeight;
    if (!width || !height) return;
    camera.aspect = width / height;
    camera.fov = Math.min(74, 51 / Math.pow(Math.min(1, camera.aspect), .42));
    camera.updateProjectionMatrix();
    renderer.setPixelRatio(Math.min(devicePixelRatio || 1, 1.65, Math.sqrt((slow ? 680000 : 1750000) / (width * height))));
    renderer.setSize(width, height, false);
    dirty = true;
  }

  function step(dt) {
    if (!keys.size && !player.speed && !player.height && !player.velocity) return;
    if (viewing) onMove();
    quest.step(dt, keys);
    chase();
  }
  function redraw(t) {
    frame = requestAnimationFrame(redraw);
    const dt = Math.max(0, Math.min(.1, (t - (last || t)) * .001));
    last = t;
    if (document.hidden || !visible || canvas.closest('[inert], [hidden], [aria-hidden="true"]') ||
        !canvas.clientWidth || !canvas.clientHeight || renderer.getContext().isContextLost()) {
      keys.clear();
      drag = null;
      return;
    }
    if (!paused) {
      step(dt);
      elapsed += dt;
    }
    if (!dirty && !pendingMirror && (paused || reduced.matches || t - lastDraw < (slow ? 66 : 32))) return;
    const time = reduced.matches ? 0 : elapsed;
    const start = performance.now();
    keeper.group.position.set(player.x, .15 + player.height, player.z);
    keeper.group.rotation.y = player.angle;
    keeper.tick(time, player.speed / 7.8, dt, reduced.matches, player.height);
    magic.tick(time, camera, reduced.matches);
    pond.tick(time);
    if (dirty) {
      pendingMirror = true;
      if (!viewing) onGuide(quest, closest(player, plot?.stops ?? [], 1.6));
    }
    if (scene.userData.aurora > 0 && !reduced.matches && t - mirrorAt > (slow ? 1000 : 430)) pendingMirror = true;
    if (pendingMirror && (t - mirrorAt > (slow ? 210 : 83) || !dirty || paused || reduced.matches)) {
      pond.reflect(renderer, camera);
      mirrorAt = t;
      pendingMirror = false;
    }
    renderer.render(scene, camera);
    dirty = false;
    if (!slow && lastDraw && (performance.now() - start > 55 || (keys.size && dt > .065))) {
      if (++slowFrames >= 4) {
        slow = true;
        resize();
      }
    }
    lastDraw = t;
  }
  function awaken() {
    const post = quest.awaken();
    if (!post) return false;
    magic.ignite(post, reduced.matches ? 0 : elapsed);
    dirty = true;
    onLight(post, quest);
    return true;
  }
  function pick(x, y) {
    if (inspect || paused) return;
    const post = quest.nearby();
    if (post && !viewing) {
      const screen = vec(post.x,1.36,post.z).project(camera);
      if (screen.z < 1 && Math.hypot((screen.x + 1) * canvas.clientWidth / 2 - x,
          (1 - screen.y) * canvas.clientHeight / 2 - y) < Math.max(34, canvas.clientHeight * .077)) {
        awaken();
        return;
      }
    }
    const stop = pointerHit(plot.stops, camera, x, y, canvas.clientWidth, canvas.clientHeight);
    if (stop) onPick(stop);
    else if (viewing) onMove();
  }
  function dragEnd(e) {
    if (drag?.id !== e.pointerId) return;
    const tap = !drag.moved && e.type === 'pointerup';
    drag = null;
    if (tap) {
      const rect = canvas.getBoundingClientRect();
      pick(e.clientX - rect.left, e.clientY - rect.top);
    }
  }
  try {
    setLight = atmosphere(scene);
    setLight('Night');
    ground = lawn();
    scene.add(ground);
    pond = lake(scene, ground);
    buildings(scene);
    showSeason('Summer');
    go('lake');
    resize();
    const resizeWatch = new ResizeObserver(resize);
    signal.addEventListener('abort', () => resizeWatch.disconnect(), { once: true });
    resizeWatch.observe(canvas);
    observer = new IntersectionObserver(entries => {
      visible = entries[entries.length - 1].isIntersecting;
      dirty = true;
    });
    observer.observe(canvas);
    canvas.addEventListener('webglcontextrestored', () => { dirty = true; }, { signal });
    canvas.addEventListener('pointerdown', e => {
      if (paused || !e.isPrimary || e.button !== 0) return;
      canvas.focus({ preventScroll: true });
      canvas.setPointerCapture(e.pointerId);
      drag = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: false };
    }, { signal });
    canvas.addEventListener('pointermove', e => {
      if (drag?.id !== e.pointerId) return;
      const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
      if (!drag.moved && Math.hypot(dx, dy) < 4) return;
      if (inspect) orbit(inspect.stop, inspect.partner, -dx * .013);
      else {
        if (!drag.moved) onMove();
        player.yaw -= dx * .005;
        tilt = T.MathUtils.clamp(tilt + dy * .004, -.17, .89);
        chase();
      }
      drag = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: true };
    }, { signal });
    for (const event of ['pointerup', 'pointercancel', 'lostpointercapture']) canvas.addEventListener(event, dragEnd, { signal });
    canvas.addEventListener('wheel', e => {
      if (paused || viewing || e.ctrlKey) return;
      e.preventDefault();
      zoom = T.MathUtils.clamp(zoom + e.deltaY * .004, 3.4, 7.5);
      chase();
    }, { signal, passive: false });
    window.addEventListener('blur', () => { keys.clear(); drag = null; }, { signal });
    frame = requestAnimationFrame(redraw);
  } catch (error) {
    release();
    throw error;
  }
  return {
    go, clear, choose, orbit, plant, showSeason, keys,
    showLight(value) { setLight(value); dirty = true; },
    quest,
    pause(value) { paused = value; keys.clear(); drag = null; dirty = true; },
    jump() { if (!viewing && !paused) quest.jump(); },
    center() {
      if (viewing || paused || awaken()) return;
      const stop = closest(player, plot.stops, 1.6);
      if (stop) onPick(stop);
      else pick(canvas.clientWidth / 2, canvas.clientHeight / 2);
    },
    nudge(key) { keys.add(key); step(.1); keys.delete(key); },
    dispose: release,
  };
}
