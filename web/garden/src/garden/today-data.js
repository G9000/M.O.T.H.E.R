import { eligible, inArea, snapshotPage, splitClue, workingMemory } from './browse.js';
import { chapterEventDate } from './chapters.js';
import { readToday } from './session.js';

const kinds = new Set(['continue', 'rediscover', 'connection', 'change', 'theme', 'promise', 'reflection', 'tend']);

function skipReflection(row) {
  if (row.truncated) return true;
  const text = [row.title, row.content, row.nextStep, ...(row.completed ?? []), ...(row.openQuestions ?? [])]
    .join(' ').toLowerCase().replaceAll('’', "'").replace(/\s+/gu, ' ');
  return /do not remember|don't remember this|do not save|don't save|off[ -]the[ -]record|forget this|do not store|don't store|jangan simpan|jangan ingat|不要保存|不要记住|不要記住|保存しないで/.test(text);
}

function storyCandidate(row) {
  if (row.kind !== 'checkpoint' || row.status !== 'active' || skipReflection(row)) return false;
  const text = row.content?.trim().toLowerCase().replaceAll('’', "'");
  if (!text || text.startsWith('{') || text.startsWith('[')) return false;
  const cue = /\b(i felt|i was proud|i promised myself|a personal milestone|a turning point|saya rasa bangga|kali pertama saya)\b|我第一次|我终于|我終於|初めて自分で/u;
  return [text, ...(row.completed ?? [])].join('\n').toLowerCase().split('\n')
    .some(line => !/^\s*[>"“\x60{[]/.test(line) && cue.test(line));
}

function comparisonDate(row) {
  if (workingMemory(row)) return;
  if ((row.kind === 'memory' && row.basis === 'owner_statement') ||
      (row.kind === 'decision' && row.status === 'confirmed')) return chapterEventDate(row)?.value;
}

export function localDay(now = new Date()) {
  const pad = value => String(value).padStart(2, '0');
  return [now.getFullYear(), pad(now.getMonth() + 1), pad(now.getDate())].join('-');
}

// Offline suggestions use only visible previews, saved links, tags and explicit dates.
function snapshotSuggestions(records, { day, topic, recentlyRead, includeKeepsakes }) {
  const rows = topic ? snapshotPage(records, {
    ...splitClue(topic), includeKeepsakes, offset: 0, limit: records.length,
  }).records : records;
  if (!rows.length) return [];
  const items = [];
  function add(kind, title, reason, ...sources) {
    items.push({ kind, title, reason, sources });
  }
  const working = rows.filter(workingMemory).sort((a, b) => String(b.updatedAt).localeCompare(String(a.updatedAt)));
  for (const row of working.slice(0, 3)) add('continue', '',
    row.kind === 'action' ? 'The outcome is unsettled. Verify it before trying again.' : 'Recently updated', row);
  const handoff = working.find(storyCandidate);
  if (handoff) add('tend', 'Is there a story in this handoff?',
    'Read the original before deciding what you want to keep.', handoff);

  const accounts = rows.filter(r => !workingMemory(r) && !skipReflection(r) &&
    (r.kind === 'memory' || (r.kind === 'decision' && r.status === 'confirmed')));
  const memories = accounts.filter(r => r.basis !== 'model_inference');
  const promise = memories.find(r => r.basis === 'owner_statement' &&
    /^(i promised myself |i promise to |i committed to |saya berjanji |我答应自己|我承諾|我承诺)/i.test(r.content?.trim()) &&
    !/(\?| if | unless | not to |no longer |already kept)/i.test(r.content));
  if (promise) add('promise', 'Does this commitment still matter to you?', 'Check whether this promise was kept, changed or released.', promise);
  function daily(list) {
    const stories = list.filter(r => r === promise || chapterEventDate(r)?.value || ['episode','preference'].includes(r.memorySpace));
    const pool = stories.length ? stories : list;
    return pool.length ? pool[Math.abs(Math.floor(Date.parse(day) / 86400000)) % pool.length] : undefined;
  }
  const choices = memories.filter(r => !recentlyRead.includes(r.id));
  const pick = daily(choices);
  if (pick) add('rediscover', '', 'Selected for today from memories you haven’t opened recently in this tab.', pick);

  const byId = new Map(accounts.map(row => [row.id, row]));
  for (const row of accounts) {
    const linked = row.references?.find(id => id !== row.id && byId.has(id));
    if (!linked) continue;
    add('connection', 'Two accounts, one link', 'The first record refers to the second.', row, byId.get(linked));
    break;
  }

  const byTag = new Map();
  for (const row of memories) {
    for (const tag of new Set(row.tags ?? [])) {
      if (!byTag.has(tag)) byTag.set(tag, []);
      byTag.get(tag).push(row);
    }
  }
  const recurring = [...byTag].filter(([, group]) => group.length > 1).sort((a, b) => b[1].length - a[1].length);
  const shared = recurring[0];
  if (shared) add('theme', 'Revisiting #' + shared[0], 'These records share a tag.', ...shared[1].slice(0, 3));
  const dated = (topic ? memories : shared?.[1] ?? [])
    .map(record => ({ record, date: comparisonDate(record) }))
    .filter(row => row.date).sort((a, b) => a.date.localeCompare(b.date));
  if (dated.length > 1 && dated[0].date !== dated.at(-1).date)
    add('change', 'What changed between these moments?',
      'Compare the earliest and latest event dates for this topic.', dated[0].record, dated.at(-1).record);
  const focus = daily(memories.filter(r => r !== pick)) ?? pick ?? handoff;
  if (focus) add('reflection', shared && shared[1].includes(focus) ? 'What comes to mind when you revisit #' + shared[0] + '?' :
    'Which part of this would you want to remember a year from now?',
    'A question to consider, based on this account.', focus);
  return items;
}

function resolveSources(value, snapshot, args, allowed) {
  const stale = 'These suggestions no longer match the current view. Reload the Garden to refresh them.';
  if (!snapshot.workspaceId || !snapshot.generation ||
      value?.workspaceId !== snapshot.workspaceId || value.generation !== snapshot.generation ||
      value.area !== args.area || value.memoryView !== args.memoryView ||
      value.privacy?.visibility !== args.privacy?.visibility ||
      value.privacy?.sensitivity !== args.privacy?.sensitivity ||
      value.includeKeepsakes !== args.includeKeepsakes || value.day !== args.day ||
      (value.topic ?? '') !== (args.topic ?? '') || !Array.isArray(value.items)) throw Error(stale);
  return value.items.map(item => {
    if (!kinds.has(item?.kind) || typeof item.title !== 'string' || typeof item.reason !== 'string' ||
        !Array.isArray(item.sources) || !item.sources.length) throw Error(stale);
    const sources = item.sources.map(ref => {
      const row = allowed.get(ref?.id);
      if (!row || !Number.isSafeInteger(ref.revision) || ref.revision < 1 || ref.revision !== row.revision)
        throw Error(stale);
      return row;
    });
    if (new Set(sources).size !== sources.length) throw Error(stale);
    if (item.kind === 'change') {
      const dates = sources.map(comparisonDate);
      if (!dates.every(Boolean) || new Set(dates).size < 2) throw Error(stale);
    }
    return { kind: item.kind, title: item.title, reason: item.reason, sources };
  });
}

export function todaySuggestions(request = readToday) {
  const recent = new Set();
  let pending;
  function remember(id) {
    if (!id) return;
    recent.delete(id);
    recent.add(id);
    if (recent.size > 50) recent.delete(recent.values().next().value);
  }
  function cancel() {
    pending?.abort();
    pending = null;
  }
  async function load(snapshot, scope, topic = '', day = localDay()) {
    cancel();
    topic = topic.trim();
    if (Array.from(topic).length > 120) throw Error('Choose a topic of 120 characters or fewer.');
    if (topic && (!/[\p{L}\p{N}]/u.test(topic) || /\p{Cc}/u.test(topic))) {
      throw Error('Choose a topic with a word or number and no control characters.');
    }
    const records = inArea(snapshot.records, scope).filter(eligible);
    const allowed = new Map(records.map(row => [row.id, row]));
    const recentlyRead = [...recent].filter(id => allowed.has(id));
    const args = { ...scope, day, topic: topic || undefined, recentlyRead };
    if (!snapshot.liveRevision) return snapshotSuggestions(records, args);
    const current = pending = new AbortController();
    try {
      const response = await request(args, current.signal);
      return current === pending ? resolveSources(response, snapshot, args, allowed) : null;
    } catch (error) {
      if (current !== pending) return null;
      throw error;
    } finally {
      if (current === pending) pending = null;
    }
  }
  return { remember, load, cancel };
}
