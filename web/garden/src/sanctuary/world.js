import * as T from 'three';
import { atmosphere, lake } from './light.js';
import { buildings } from './buildings.js';
import { grove, lawn } from './grove.js';
import { PLACES, walkable } from './plan.js';
import { disposeTree, vec } from './shapes.js';
import { closeUp, pointerHit, specimens } from './specimens.js';

export function createWorld(canvas, { signal, onPick, onMove, onEmpty }) {
  const renderer = new T.WebGLRenderer({ canvas, alpha: false, antialias: true });
  const scene = new T.Scene();
  const camera = new T.PerspectiveCamera(56, 1, .05, 228);
  camera.rotation.order = 'YXZ';
  const keys = new Set();
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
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
    pond?.dispose();
    renderer.dispose();
    renderer.forceContextLoss();
  }
  function position(eye, aim) {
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
  function clear() {
    if (inspect) position(inspect.stop.eye, inspect.stop.center);
    leaveLens();
    mark.visible = false;
    dirty = true;
  }
  function go(place) {
    clear();
    position(PLACES[place].eye, PLACES[place].aim);
  }
  function choose(stop) {
    leaveLens();
    mark.visible = true;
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
    camera.fov = Math.min(86, 56 / Math.pow(Math.min(1, camera.aspect), .54));
    camera.updateProjectionMatrix();
    renderer.setPixelRatio(Math.min(devicePixelRatio || 1, 1.65, Math.sqrt((slow ? 520000 : 1440000) / (width * height))));
    renderer.setSize(width, height, false);
    dirty = true;
  }

  function step(dt) {
    if (!keys.size) return;
    onMove();
    const held = name => +keys.has(name);
    const forward = held('w') - held('s'), side = held('d') - held('a');
    camera.rotation.y += (held('left') - held('right')) * dt * 1.72;
    const yaw = camera.rotation.y;
    const distance = dt * 3.55 / Math.max(1, Math.hypot(forward, side));
    const p = camera.position;
    const x = p.x + (side * Math.cos(yaw) - forward * Math.sin(yaw)) * distance;
    const z = p.z + (-side * Math.sin(yaw) - forward * Math.cos(yaw)) * distance;
    if (walkable(x, p.z)) p.x = x;
    if (walkable(p.x, z)) p.z = z;
    p.y = T.MathUtils.damp(p.y, 1.72, 5, dt);
    dirty = true;
  }
  function redraw(t) {
    frame = requestAnimationFrame(redraw);
    const dt = Math.min(.1, (t - last) * .001);
    last = t;
    if (document.hidden || !visible || canvas.closest('[inert], [hidden], [aria-hidden="true"]') ||
        !canvas.clientWidth || !canvas.clientHeight || renderer.getContext().isContextLost()) {
      keys.clear();
      drag = null;
      return;
    }
    step(dt);
    elapsed += dt;
    // A static view on a slow renderer still permits all walking and inspection.
    if (!dirty && (slow || reduced.matches || t - lastDraw < 65)) return;
    const start = performance.now();
    pond.tick(reduced.matches ? 0 : elapsed);
    if (dirty) pond.reflect(renderer, camera);
    renderer.render(scene, camera);
    dirty = false;
    if (!slow && lastDraw && performance.now() - start > 68) {
      slow = true;
      resize();
    }
    lastDraw = t;
  }
  function pick(x, y) {
    if (inspect) return;
    const stop = pointerHit(plot.stops, camera, x, y, canvas.clientWidth, canvas.clientHeight);
    if (stop) onPick(stop);
    else onEmpty();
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
    setLight('Dusk');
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
      if (!e.isPrimary || e.button !== 0) return;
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
        camera.rotation.y -= dx * .005;
        camera.rotation.x = T.MathUtils.clamp(camera.rotation.x - dy * .005, -1.26, 1.26);
        dirty = true;
      }
      drag = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: true };
    }, { signal });
    for (const event of ['pointerup', 'pointercancel', 'lostpointercapture']) canvas.addEventListener(event, dragEnd, { signal });
    window.addEventListener('blur', () => { keys.clear(); drag = null; }, { signal });
    frame = requestAnimationFrame(redraw);
  } catch (error) {
    release();
    throw error;
  }
  return {
    go, clear, choose, orbit, plant, showSeason, keys,
    showLight(value) { setLight(value); dirty = true; },
    center() { pick(canvas.clientWidth / 2, canvas.clientHeight / 2); },
    nudge(key) { keys.add(key); step(.1); keys.delete(key); },
    dispose: release,
  };
}
