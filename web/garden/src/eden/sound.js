import { createAmbience } from '../valley/ambience.js';
import { features, TILE } from './trails.js';

function inlineBytes(url) {
  const text = atob(url.slice(url.indexOf(',') + 1));
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
  return bytes;
}

export function poolLevel(x, z) {
  const pond = features(Math.round(x / TILE), Math.round(z / TILE)).pond;
  if (!pond) return 0;
  const distance = Math.hypot(x - pond.x, z - pond.z) - pond.r;
  return Math.max(0, Math.min(1, 1 - distance / (TILE / 2 - pond.r)));
}

function outdoors(ctx, output, footsteps) {
  const garden = createAmbience(ctx, output);
  const steps = [];
  let last = -1, stride = 0, lastStep = -1, water = 0;
  for (const url of footsteps) {
    ctx.decodeAudioData(inlineBytes(url).buffer).then(buffer => steps.push(buffer)).catch(() => {});
  }

  function fade(name, level) {
    garden.voices[name].gain.setTargetAtTime(level, ctx.currentTime, .55);
  }
  fade('grass', .093);
  fade('leaves', .018);
  return {
    chime: garden.chime,
    birds: () => garden.update(.115),
    light(name) {
      const dusk = name === 'Moonrise' ? 1 : name === 'Sunset' ? .45 : 0;
      fade('crickets', dusk * .025);
      fade('summer', (1 - dusk) * .095);
    },
    location(x, z, distance) {
      const level = poolLevel(x, z);
      if (Math.abs(level - water) > .025 || (!level && water)) {
        water = level;
        fade('lake', water * .31);
      }
      if (distance > .85 || !distance) stride = 0;
      else stride += distance;
      if (stride < .97 || ctx.currentTime - lastStep < .29 || !steps.length) return;
      stride = 0;
      lastStep = ctx.currentTime;
      const pick = Math.floor(Math.random() * steps.length);
      last = pick === last ? (pick + 1) % steps.length : pick;
      const source = ctx.createBufferSource(), gain = ctx.createGain();
      source.buffer = steps[last];
      source.playbackRate.value = .86 + Math.random() * .17;
      gain.gain.value = .21;
      source.connect(gain).connect(output);
      source.start();
    },
  };
}

// Each layer starts on a user gesture. Pausing retains the playhead until this walk ends.
export function walkSound(ui, signal, track, footsteps, host = window) {
  const song = ui('score'), piano = ui('piano'), nature = ui('nature');
  const error = ui('soundError'), light = ui('light');
  const webAudio = typeof host.AudioContext === 'function';
  if (!webAudio) {
    nature.parentElement.hidden = true;
    ui('natureLevel').hidden = true;
  }
  let ctx, music, breeze, garden, blobUrl, timer, fadeEnd, attempt = 0;
  let playing = false, reading = false, x = 0, z = 0, moving = false;
  const on = (el, event, fn) => el.addEventListener(event, fn, { signal });
  const active = () => !signal.aborted && !host.document.hidden && !reading;

  function volume(channel, value) {
    if (!channel) return;
    const now = ctx.currentTime;
    if (value === 0) channel.gain.setValueAtTime(0, now);
    else channel.gain.setTargetAtTime(value / 100, now, .035);
  }
  function mix() {
    const level = Number(ui('pianoLevel').value);
    if (webAudio) volume(music, level);
    else song.volume = level / 100;
    volume(breeze, nature.checked ? Number(ui('natureLevel').value) : 0);
  }
  function fail(message) {
    error.textContent = message;
    error.hidden = false;
  }
  function setPlaying(value) {
    playing = value;
    piano.toggleAttribute('data-playing', value);
    ui('pianoLabel').textContent = value ? 'Pause piano' : 'Play piano';
  }
  function preparePiano() {
    if (ctx && !music) {
      music = ctx.createGain();
      music.gain.value = 0;
      ctx.createMediaElementSource(song).connect(music).connect(ctx.destination);
    }
    if (!song.hasAttribute('src')) {
      if (track.startsWith('data:')) {
        blobUrl ??= URL.createObjectURL(new Blob([inlineBytes(track)], {type: 'audio/mpeg'}));
      }
      song.src = blobUrl ?? track;
    }
  }
  function silence() {
    song.pause();
    clearInterval(timer);
    timer = undefined;
    if (ctx && ctx.state !== 'closed') void ctx.suspend().catch(() => {});
  }
  function pianoError() {
    if (!playing || signal.aborted) return;
    setPlaying(false);
    song.removeAttribute('src');
    song.load();
    if (!nature.checked) silence();
    fail('The piano could not play. Press Play piano to retry.');
  }
  function sync() {
    const id = ++attempt;
    clearTimeout(fadeEnd);
    if (!active() || (!playing && !nature.checked)) {
      if (reading && !host.document.hidden && ctx?.state === 'running') {
        for (const channel of [music, breeze]) channel?.gain.setTargetAtTime(0, ctx.currentTime, .04);
        fadeEnd = setTimeout(silence, 220);
        return;
      }
      mix();
      return silence();
    }
    if (!playing) song.pause();
    function unavailable() {
      if (attempt !== id || signal.aborted) return;
      setPlaying(false);
      nature.checked = false;
      silence();
      fail('Sound is unavailable. Try again or continue in silence.');
    }
    try {
      if (webAudio) {
        ctx ??= new host.AudioContext();
        void ctx.resume().catch(unavailable);
      }
      if (nature.checked && ctx) {
        if (!garden) {
          breeze = ctx.createGain();
          breeze.gain.value = 0;
          breeze.connect(ctx.destination);
          garden = outdoors(ctx, breeze, footsteps);
        }
        garden.light(light.value);
        garden.location(x, z, 0);
        timer ??= setInterval(garden.birds, 300);
      } else {
        clearInterval(timer);
        timer = undefined;
      }
      if (playing) preparePiano();
      mix();
      if (playing) void song.play().catch(() => {
        if (id === attempt) pianoError();
      });
    } catch {
      unavailable();
    }
  }
  on(piano, 'click', () => {
    error.hidden = true;
    setPlaying(!playing);
    sync();
  });
  on(song, 'error', pianoError);
  on(nature, 'change', () => {
    error.hidden = true;
    sync();
  });
  on(ui('pianoLevel'), 'input', mix);
  on(ui('natureLevel'), 'input', mix);
  on(ui('greet'), 'garden:statue', () => {
    if (active() && nature.checked) garden?.chime();
  });
  on(host.document, 'visibilitychange', sync);
  signal.addEventListener('abort', () => {
    ++attempt;
    clearTimeout(fadeEnd);
    clearInterval(timer);
    song.pause();
    if (song.hasAttribute('src')) {
      song.removeAttribute('src');
      song.load();
    }
    if (blobUrl) URL.revokeObjectURL(blobUrl);
    if (ctx) void ctx.close().catch(() => {});
  }, {once: true});

  return {
    light: () => garden?.light(light.value),
    reading(value) {
      if (reading === value) return;
      reading = value;
      sync();
    },
    location(point, walking) {
      const distance = moving && walking ? Math.hypot(x - point.x, z - point.z) : 0;
      x = point.x;
      z = point.z;
      moving = walking;
      if (nature.checked && active()) garden?.location(x, z, distance);
    },
  };
}
