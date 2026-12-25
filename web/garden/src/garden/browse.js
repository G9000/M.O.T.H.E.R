// Owner-side presentation filters. The owner service and each harness grant remain authoritative.
import { matchesPrivacy } from './privacy.js';
import { rankMoments, clueWords } from './moments.js';

export const archived = record => record.lifecycle?.state === 'archived';

export function eligible(record) {
  return (
    !archived(record) && !['superseded', 'retracted', 'cancelled'].includes(record.status) && record.sourceReview?.state !== 'needs_review'
  );
}

function inCollection(record, collection) {
  if (collection === 'archived') return archived(record);
  if (collection === 'consolidated') return Boolean(record.lifecycle?.consolidatedInto) && (archived(record) || eligible(record));
  return eligible(record);
}
// The owner determines the space from the complete account before clipping its text.
// Older sample entries can have only a kind and status.
export function workingMemory(record) {
  if (record.memorySpace) return record.memorySpace === 'working';
  return (record.kind === 'checkpoint' && record.status === 'active') ||
    (record.kind === 'task' && ['todo','doing','blocked'].includes(record.status)) ||
    (record.kind === 'action' && ['pending','unknown'].includes(record.status));
}

export function inMemoryView(record) {
  return (record.kind === 'memory' || (!record.kind && record.memorySpace === 'reflection')) && !workingMemory(record);
}

export function visible(record, scope) {
  const { area, includeKeepsakes } = scope;
  return (
    matchesPrivacy(record, scope.privacy) && inMemoryView(record) &&
    (area === 'all' || (record.area === area && record.areaSafe !== false)) &&
    (includeKeepsakes || (!record.keepsake && record.keepsakeSafe !== false))
  );
}

export function filterCount(scope) {
  const { area, includeKeepsakes, privacy, actor, history } = scope;
  return [area !== 'all', includeKeepsakes, privacy?.visibility, privacy?.sensitivity, actor, history].filter(Boolean).length;
}

export function resultCount(shown, total, filtered) {
  if (shown < total) return `${shown} of ${total}`;
  if (filtered) return total === 1 ? '1 result' : `${total} results`;
  return total === 1 ? '1 memory' : `${total} memories`;
}

export function readingSource(snapshot, history) {
  if (snapshot.liveRevision && !history) return 'Live Garden · Full text';
  if (snapshot.records.length < snapshot.total) return history ? 'History · Partial snapshot' : 'Partial snapshot';
  if (history) return 'Snapshot history';
  return snapshot.demo ? 'Sample Garden' : 'Offline snapshot';
}

// A scoped snapshot cannot establish the classification of an omitted source.
// Hold dependent records back until the live search confirms them.
export function inArea(records, scope) {
  const { area, includeKeepsakes } = scope;
  const rows = records.filter((record) => !archived(record) && visible(record, {area, includeKeepsakes}));
  if (
    rows.every(
      (r) => (scope.area === 'all' || r.areaSafe === true) && (scope.includeKeepsakes || r.keepsakeSafe === true)
    )
  )
    return rows.filter(r => matchesPrivacy(r, scope.privacy));
  const allowed = new Set(rows.map((r) => r.id));
  const dependents = new Map();
  const remove = [];
  for (const row of rows) {
    const sources = row.sources?.length ? JSON.stringify(row.sources) : '';
    const dependencies = new Set(row.references ?? []);
    if (sources) for (const r of records) if (sources.includes(r.id)) dependencies.add(r.id);
    for (const ref of dependencies) {
      if (!allowed.has(ref)) remove.push(row.id);
      if (!dependents.has(ref)) dependents.set(ref, []);
      dependents.get(ref).push(row.id);
    }
  }
  for (const id of remove) if (allowed.delete(id)) remove.push(...(dependents.get(id) ?? []));
  return rows.filter((r) => allowed.has(r.id) && matchesPrivacy(r, scope.privacy));
}

export function readingInArea(reading, scope, allowedIds) {
  if (!reading || !visible(reading, scope)) return null;
  const allowed = (row) =>
    visible(row, scope) &&
    (allowedIds.has(row.recordId ?? row.id) ||
      ((scope.area === 'all' || row.areaSafe === true) && (scope.includeKeepsakes || row.keepsakeSafe === true)));
  const links = (rows) => rows.filter(allowed);
  const witnesses = reading.witnessAccounts.filter(row => allowed(row) && (!archived(row) || row.relation === 'self'));
  return {
    ...reading,
    primaryMemory: reading.primaryMemory && allowed(reading.primaryMemory) ? reading.primaryMemory : undefined,
    references: links(reading.references),
    referencedBy: links(reading.referencedBy),
    witnessAccounts: witnesses,
    defaultLens: witnesses.length ? reading.defaultLens : 'owner',
  };
}

export function scopedMedia(listing, records, scope) {
  const ids = new Set(records.map((r) => r.id));
  const images = (listing.images ?? []).flatMap((item) => {
    const links = item.memoryLinks ?? [];
    const matched = links.filter((link) => ids.has(link.memoryId));
    if (!matched.length && (links.length || scope.privacy || scope.area !== 'all' || (item.uses && !scope.includeKeepsakes)))
      return [];
    return [{ ...item, memoryLinks: matched, uses: matched.length || item.uses }];
  });
  return { ...listing, images, unavailableMemories: (listing.unavailableMemories ?? []).filter((id) => ids.has(id)) };
}

export function splitClue(input) {
  const tags = new Set();
  const words = [];
  for (const word of input.trim().split(/\s+/)) {
    if (/^#[\p{L}\p{N}\p{M}_.+&'-]+$/u.test(word)) tags.add(word.slice(1).toLowerCase());
    else words.push(word);
  }
  return { clue: words.join(' '), tags: [...tags] };
}

export function hasTags(record, tags) {
  return !tags?.length || tags.every(tag =>
    record.tags?.includes(tag) || record.tagAliases?.some(pair => pair.alias === tag));
}

export function tagSuggestions(records, input) {
  const match = /(?:^|\s)#([^\s#]*)$/u.exec(input);
  if (!match) return [];
  const prefix = match[1].toLowerCase();
  const selected = new Set(splitClue(input.slice(0, match.index)).tags);
  const counts = new Map();
  for (const record of records) {
    if (!eligible(record)) continue;
    for (const tag of record.tags ?? []) {
      if (selected.has(tag)) continue;
      if (tag.includes(prefix) || record.tagAliases?.some(pair => pair.tag === tag && pair.alias.includes(prefix))) {
        counts.set(tag, (counts.get(tag) ?? 0) + 1);
      }
    }
  }
  return [...counts.keys()].sort((a, b) => counts.get(b) - counts.get(a) || a.localeCompare(b)).slice(0, 6);
}

export function snapshotPage(records, params) {
  const { kind, actor, clue, history, offset, limit } = params;
  const matches = records.filter(
    (r) => !archived(r) && matchesPrivacy(r, params.privacy) && inMemoryView(r) && hasTags(r, params.tags) &&
      (!kind || kind === r.kind) && (!actor || actor === r.actor) && (history || eligible(r))
  );
  const terms = clueWords(clue);
  let found = matches;
  if (clue.trim()) {
    if (!terms.length) found = [];
    else if (history)
      found = matches.filter((r) => terms.every((t) => (r.title + ' ' + r.content).toLowerCase().includes(t)));
    else
      found = rankMoments(matches, clue, params.includeKeepsakes, terms)
        .filter((h) => h.matched.length === terms.length)
        .map((h) => ({ ...h.record, matchedWords: h.matched }));
  }
  const end = offset + limit;
  return { records: found.slice(offset, end), total: found.length, nextOffset: end < found.length ? end : null };
}

export function searchPages(request) {
  let token = 0,
    controller;
  function cancel() {
    token++;
    controller?.abort();
  }
  async function run(params, snapshot) {
    cancel();
    const own = token;
    controller = new AbortController();
    try {
      const page = await request(params, controller.signal);
      if (own !== token) return null;
      if (
        page.workspaceId !== snapshot.workspaceId ||
        page.generation !== snapshot.generation ||
        page.memoryView !== params.memoryView ||
        page.offset !== params.offset ||
        !Array.isArray(page.records) ||
        !Number.isSafeInteger(page.total) ||
        page.total < 0 ||
        page.records.length > params.limit ||
        page.shown !== page.records.length ||
        (page.records.length > 0 && page.offset + page.shown > page.total) ||
        (page.nextOffset === null) !== page.offset + page.shown >= page.total ||
        !page.records.every((r) => visible(r, params) && inCollection(r, params.collection) && hasTags(r, params.tags)) ||
        !(
          page.nextOffset === null ||
          (page.nextOffset === params.offset + page.records.length && page.nextOffset > params.offset)
        )
      )
        throw Error('The Garden changed. Reopen the Garden to check the current results.');
      return page;
    } catch (error) {
      if (own !== token) return null;
      throw error;
    }
  }
  return { run, cancel };
}
