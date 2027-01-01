const ranges = { pace:[50,175], turn:[25,200] };

/** Read saved walk settings. Anything unfamiliar keeps its default. */
export function walkSettings(text, lights) {
  let saved;
  try { saved = JSON.parse(text); }
  catch { return {}; }
  if (!saved || typeof saved !== 'object') return {};
  const out = {};
  for (const [name, [low, high]] of Object.entries(ranges))
    if (Number.isFinite(saved[name]) && saved[name] >= low && saved[name] <= high) out[name] = saved[name];
  for (const name of ['tap', 'marks', 'reverse', 'named'])
    if (typeof saved[name] === 'boolean') out[name] = saved[name];
  if (lights.includes(saved.light)) out.light = saved.light;
  return out;
}
