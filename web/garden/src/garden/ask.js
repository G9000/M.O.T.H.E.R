import { errorMessage, hasErrorCode } from '../../public/errors.js';
import { eligible, visible, inArea, inMemoryView, searchPages } from './browse.js';
import { validDate } from './chapters.js';
import { snapshotQuestion, questionPassage, separateQuestions, shorterQueries } from './questions.js';
import { areaName, recordDate, readingTitle, kindName } from './identity.js';
import { icon } from './reading-nav.js';
import { queryGarden, searchGarden } from './session.js';

const capacity = 24;

const leadReasons = new Map([
  ['missing_name', 'The name may refer to someone else.'],
  ['name_only', 'The name matches, but the detail is unclear.'],
  ['missing_attribute', 'The requested detail is missing.'],
  ['missing_time', 'The timing is unclear.'],
  ['missing_amount', 'The price or amount is unclear.'],
  ['different_direction', 'This may describe a different leg of the trip.'],
  ['missing_topic', 'The topic may be different.'],
  ['question_only', 'The match is an unanswered question.'],
  ['fragment_only', 'The matching words may be unrelated.'],
  ['word_form', 'Another form of a search word matched. Check the original.'],
  ['multiple_accounts', 'Several accounts give this detail. Compare the originals.'],
  ['uncertain_account', 'This account questions or corrects the detail.'],
  ['inferred_account', 'This detail comes from an assistant’s interpretation.'],
  ['unverified_speaker', 'The speaker uses “I” or “my”. Check whose words these are.'],
  ['translated_terms', 'The topic matches in translation. Check who and what the original describes.'],
  ['missing_identifier', 'The exact code is missing.'],
  ['meaning_only', 'The meaning is similar. Check the original for the detail.'],
]);

export function evidenceLabel(record, evidence) {
  if (record.leadOnly || (Array.isArray(evidence?.ids) && !evidence.ids.includes(record.id)))
    return 'Possible lead · ' + (leadReasons.get(record.leadOnly) ?? 'Similar wording or meaning. Check the original.');
  if (!Array.isArray(evidence?.ids)) return '';
  const caution = leadReasons.get(record.recallReason?.caution);
  if (caution) return 'Check the original · ' + caution;
  const proof = record.recallReason?.corroboration;
  if (proof?.kind === 'extractive_passage')
    return 'Suggested source · Check the name and detail in the original wording.';
  let label = 'Suggested source';
  if (proof?.kind === 'multiple_properties') label += ' for both parts';
  else if (proof?.questionPart === 1) label += ' for the first part';
  else if (proof?.questionPart === 2) label += ' for the second part';
  return label + (record.recallReason?.lexical?.nameMatch
    ? ' · The name matched across scripts. Check the spelling in the original.'
    : proof ? ' · Read the original to verify.' : ' · It shares words with your question but may not answer it.');
}

function windowOf(from, through) {
  if (!validDate(from) || !validDate(through)) throw Error('Choose valid start and end dates for each period.');
  if (from > through) throw Error('The start date must be on or before the end date.');
  const end = new Date(through + 'T00:00:00Z');
  end.setUTCDate(end.getUTCDate() + 1);
  if (!Number.isFinite(end.valueOf()) || end.getUTCFullYear() > 9999) throw Error('Check the end date.');
  return { since: from, before: end.toISOString().slice(0, 10) };
}

export function buildQuery(values, area) {
  const question = values.question.trim();
  if (!question) throw Error('Enter a question or a few words.');
  const { mode, order, period } = values;
  const args = { question, area, memoryView: 'memories', kind: 'memory', mode, order, limit: 8, previewMaxChars: 280 };
  if (values.basis) args.basis = values.basis;
  if (values.person?.trim()) args.person = values.person.trim();
  if (period !== 'all') {
    const earlier = windowOf(values.from, values.through);
    if (period === 'compare') {
      const later = windowOf(values.laterFrom, values.laterThrough);
      if (earlier.before > later.since) throw Error('The later period must follow the first without overlap.');
      args.compare = { earlier, later };
    } else {
      args.eventSince = earlier.since;
      args.eventBefore = earlier.before;
    }
  }
  return args;
}

function matchesQuestion(r, args) {
  if (typeof r?.id !== 'string' || !r.id || r.status !== 'active' || !eligible(r) ||
      r.keepsake || r.keepsakeSafe === false || !inMemoryView(r) || r.kind !== (args.kind ?? 'memory')) return false;
  if (args.basis && args.basis !== r.basis) return false;
  if (args.area && args.area !== 'all' && (r.areaSafe === false || (r.area && r.area !== args.area))) return false;
  if (args.compare ? !['earlier', 'later'].includes(r.period) : r.period != null) return false;
  const {since, before} = args.compare?.[r.period] ?? {since:args.eventSince, before:args.eventBefore};
  if (!since && !before) return true;
  const event = r.eventDate?.value;
  return validDate(event) && (!since || event >= since) && (!before || event < before);
}

function validComparison(comparison, total, earlier) {
  return Number.isSafeInteger(comparison?.earlier) && Number.isSafeInteger(comparison?.later) &&
    comparison.earlier >= 0 && comparison.later >= 0 && comparison.earlier + comparison.later === total &&
    (earlier === undefined || comparison.earlier === earlier);
}

export function questionPages(request) {
  let active, next;
  function cancel() {
    active?.abort();
    active = next = null;
  }
  function changed() {
    cancel();
    throw Error('The results changed. Search again for the latest memories.');
  }
  async function run(args, snapshot, offset = 0) {
    active?.abort();
    const key = JSON.stringify([snapshot.workspaceId, snapshot.generation, {...args, cursor:undefined}]);
    if (!offset) {
      next = null;
      if (args.cursor) changed();
    } else if (next?.key !== key || next.ids.size !== offset || next.cursor !== args.cursor) changed();
    const current = active = new AbortController();
    let value;
    try {
      value = await request(args, current.signal);
    } catch (error) {
      if (current !== active) return null;
      throw error;
    }
    if (current !== active) return null;
    const { workspace, access, records, pagination:p, comparison, search } = value ?? {};
    if (!workspace?.id || workspace.id !== snapshot.workspaceId || workspace.generation !== snapshot.generation ||
        access?.mode !== 'owner' || access.area !== (args.area ?? 'all') ||
        access.memoryView !== args.memoryView ||
        access.privacy?.visibility !== args.privacy?.visibility ||
        access.privacy?.sensitivity !== args.privacy?.sensitivity) changed();
    if (!Array.isArray(records) || records.length > args.limit || !records.every(r => matchesQuestion(r, args))) changed();
    if (p?.offset !== offset ||
        !Number.isSafeInteger(p.matchingRecords) || p.returnedRecords !== records.length ||
        (next && p.matchingRecords !== next.total) ||
        p.remainingAfterPage < 0 || p.remainingAfterPage !== p.matchingRecords - offset - records.length ||
        p.hasMore !== (p.remainingAfterPage > 0) || (p.hasMore && (!records.length ||
          typeof p.nextCursor !== 'string' || !p.nextCursor || p.nextCursor === args.cursor))) changed();
    if (args.compare ? !validComparison(comparison, p.matchingRecords, next?.earlier) : comparison != null) changed();
    let earlierShown = next?.earlierShown ?? 0;
    if (comparison) {
      earlierShown += records.filter(r => r.period === 'earlier').length;
      if (earlierShown > comparison.earlier || offset + records.length - earlierShown > comparison.later) changed();
    }
    const evidence = search?.answerEvidence?.ids;
    if (args.mode === 'hybrid' || evidence !== undefined) {
      const sources = records.filter(r => !r.leadOnly);
      if (!Array.isArray(evidence) || evidence.length !== sources.length ||
          evidence.some((id, i) => id !== sources[i].id)) changed();
    }
    const ids = next?.ids ?? new Set();
    for (const record of records) {
      if (ids.has(record.id)) changed();
      ids.add(record.id);
    }
    next = p.hasMore ? {key, ids, cursor:p.nextCursor, total:p.matchingRecords, earlier:comparison?.earlier, earlierShown} : null;
    return value;
  }
  return { cancel, run };
}

const day = new Intl.DateTimeFormat(undefined, { year:'numeric', month:'short', day:'numeric', timeZone:'UTC' });
const date = s => day.format(new Date(s + 'T00:00:00Z'));
const perspective = {owner_statement:'My account', model_inference:'Assistant reflection', source:'Saved source'};
function node(tag, text, cls) {
  const el = document.createElement(tag);
  if (text) el.textContent = text;
  if (cls) el.className = cls;
  return el;
}

export function recentMemories(records, area, basis) {
  return records.filter(record => visible(record, { area, includeKeepsakes: false }))
    .filter(record => eligible(record) &&
      (!basis || basis === record.basis))
    .sort((a,b) => Date.parse(b.createdAt) - Date.parse(a.createdAt))
    .slice(0, capacity);
}

export function createAsk(root, { snapshot, scope, read, walk, dismiss, canWalk }) {
  const $ = s => root.querySelector(s);
  const form = $('#ask-form'), fields = form.elements, toggle = $('#ask-toggle'), filters = $('#ask-filters');
  const examples = $('#ask-examples'), results = $('#ask-results'), status = $('#ask-status');
  const start = $('#ask-start'), list = $('#ask-recent'), pane = $('.ask-scroll');
  const switches = root.querySelectorAll('.ask-switch button');
  const info = $('#ask-info'), more = $('#ask-more');
  const latest = searchPages(searchGarden), pages = questionPages(queryGarden);
  const live = () => !!snapshot().liveRevision;
  let rows = [], items = [], cursor = null, request, columns = {}, searching = false;

  function entry(record, recent = false, evidence = undefined) {
    const container = node('div', '', 'ask-entry');
    const button = node('button', '', 'ask-row');
    const title = readingTitle(record);
    const body = node('span', '', 'ask-body');
    const label = perspective[record.basis] || kindName(record);
    const area = areaName(record);
    const meta = [label, area === 'Unclassified' ? '' : area, recordDate(record)].filter(Boolean).join(' · ');
    body.append(node('strong', title), node('small', meta));
    if (!recent) {
      const excerpt = questionPassage(record);
      if (excerpt) body.append(node('span', excerpt, 'ask-passage'));
      const hint = evidenceLabel(record, evidence);
      if (hint) body.append(node('small', hint, 'ask-evidence'));
      else if (record.recallReason?.semantic) body.append(node('small', record.recallReason.lexical ?
        'Words and similar meaning' : 'Similar meaning'));
    }
    button.append(body);
    button.onclick = () => read(record.id, button, (recent ? items : rows).map(r => r.id),
      record.basis === 'model_inference' ? 'mother' : 'owner');
    container.append(button);
    if (canWalk()) {
      const visit = node('button', '', 'ask-walk');
      visit.innerHTML = icon('walk');
      visit.append('Visit');
      visit.title = 'Visit in the Garden';
      visit.setAttribute('aria-label', 'Visit ' + title + ' in the Garden');
      visit.onclick = () => walk(record.id);
      container.append(visit);
    }
    return container;
  }
  function selectList(id) {
    for (const button of switches) button.setAttribute('aria-pressed', String(button.getAttribute('aria-controls') === id));
    list.hidden = id !== list.id;
    examples.hidden = id !== examples.id;
  }
  for (const button of switches) button.onclick = () => selectList(button.getAttribute('aria-controls'));
  function clearRecent() {
    latest.cancel();
    items = [];
    list.replaceChildren();
  }
  function showError(error) {
    if (hasErrorCode(error, 'SESSION_EXPIRED')) clearRecent();
    clear();
    searching = true;
    start.hidden = true;
    status.textContent = errorMessage(error);
    reveal();
  }
  async function recent() {
    const { area, memoryView } = scope();
    const basis = fields.basis.value;
    items = [];
    list.replaceChildren(node('p', 'Loading memories…'));
    try {
      const page = live() ? await latest.run({clue:'',area,memoryView,privacy:scope().privacy,includeKeepsakes:false,kind:'memory',basis,
        order:'saved',offset:0,limit:capacity},snapshot()) :
        { records: inArea(snapshot().records, scope()) };
      if (!page || root.hidden || area !== scope().area || memoryView !== scope().memoryView) return;
      items = recentMemories(page.records, area, basis);
      list.replaceChildren(...items.map(r => entry(r, true)));
      if (!items.length) list.append(node('p','No recent memories in this view. Try a question or change the area.'));
    } catch (error) {
      if (hasErrorCode(error, 'SESSION_EXPIRED')) return showError(error);
      list.replaceChildren(node('p','Could not load recent memories. Try a question above.'));
    }
  }
  function controls() {
    const range = fields.period.value !== 'all';
    const compare = fields.period.value === 'compare';
    $('#ask-dates').hidden = filters.hidden || !range;
    $('#ask-dates legend').textContent = compare ? 'Earlier period' : 'Event dates';
    $('#ask-dates fieldset:last-child').hidden = !compare;
    for (const input of root.querySelectorAll('input[type=date]')) input.disabled = !range || (!compare && input.name.startsWith('later'));
    const count = Number(!!fields.basis.value) + Number(!!fields.person.value.trim()) +
      Number(live() && fields.mode.value !== 'hybrid') + Number(range) + Number(fields.order.value !== 'relevance');
    $('#ask-toggle span').textContent = count ? 'Filters (' + count + ')' : 'Filters';
  }
  function clear() {
    pages.cancel();
    searching = false;
    rows = [];
    cursor = null;
    columns = {};
    more.hidden = true;
    more.disabled = false;
    more.textContent = 'Show more';
    start.hidden = fields.period.value !== 'all' || !!fields.person.value.trim();
    status.textContent = start.hidden ? 'Enter a question to search with these filters.' : '';
    info.replaceChildren();
    results.replaceChildren();
    results.classList.remove('ask-split');
    root.removeAttribute('aria-busy');
  }
  function expand(show) {
    filters.hidden = !show;
    $('#ask-dates').hidden = !show || fields.period.value === 'all';
    toggle.setAttribute('aria-expanded',String(show));
  }
  function followUps(questions, empty) {
    const [original, ...parts] = questions;
    const together = request.question === original;
    function action(text, label = text) {
      const button = node('button', label);
      button.type = 'button';
      button.onclick = () => {
        fields.question.value = text;
        fields.question.focus();
        if (form.reportValidity()) return run(false, questions);
      };
      return button;
    }
    if (parts.length === 2) {
      const group = node('details', '', 'ask-parts');
      group.open = empty || !together;
      group.append(node('summary', together ? 'Ask separately' : 'Switch questions'));
      if (!together) group.append(action(original, 'Both questions'));
      for (const part of parts) if (part !== request.question) group.append(action(part));
      info.append(group);
    } else if (!together) {
      info.append(action(original, 'Back to original question'));
    }
    if (empty) {
      const words = shorterQueries(request.question);
      if (!words.length) return;
      const group = node('div', '', 'ask-words');
      group.append(node('span', 'Try a word'), ...words.map(word => action(word)));
      info.append(group);
    }
  }
  function renderInfo(value, questions) {
    const { plan, search, dateCoverage, comparison } = value;
    const notes = [];
    if (search?.reason) notes.push(search.semanticUsed ?
      'Meaning search covers part of the selection. Word search covers all of it.' :
      'Meaning search is unavailable. Showing word matches only.');
    if (dateCoverage?.undated) notes.push('Before matching, ' + dateCoverage.undated +
      (dateCoverage.undated === 1 ? ' record had' : ' records had') + ' no event date and could not be included.');
    info.textContent = notes.join(' ');
    followUps(questions ?? [request.question, ...separateQuestions(request.question)], !value.records.length);
    if (plan?.focus && plan.focus !== request.question) {
      const details = node('details');
      details.append(node('summary','Search terms'),node('span','Also searched for “' + plan.focus + '”.'));
      info.append(details);
    }
    results.classList.toggle('ask-split', !!comparison);
    if (comparison) {
      for (const period of ['earlier','later']) {
        const list = columns[period] = node('div');
        const input = period === 'earlier' ? fields.through : fields.laterThrough;
        list.append(node('h2', date(request.compare[period].since) + ' – ' + date(input.value)),
          node('small', comparison[period] + (comparison[period] === 1 ? ' match' : ' matches')));
        if (!comparison[period]) list.append(node('p','No dated matches for this period.'));
        results.append(list);
      }
    }
  }
  function reveal() {
    pane.scrollTop = 0;
  }
  async function run(append, questions = undefined) {
    if (!append) clear();
    try {
      if (!append) request = {...buildQuery(Object.fromEntries(new FormData(form)),scope().area), privacy:scope().privacy};
      searching = true;
      root.setAttribute('aria-busy','true');
      start.hidden = true;
      more.disabled = true;
      status.textContent = 'Searching your Garden…';
      const args = append ? { ...request, cursor } : request;
      const value = live() ? await pages.run(args,snapshot(),rows.length) :
        snapshotQuestion(snapshot().records, args, rows.length);
      if (!value) return;
      if (!append) {
        expand(false);
        renderInfo(value, questions);
      }
      const p = value.pagination;
      cursor = p.hasMore ? p.nextCursor : null;
      let first;
      const evidence = value.search?.answerEvidence;
      for (const r of value.records) {
        const card = entry(r, false, evidence);
        first ??= card.querySelector('button');
        (columns[r.period] || results).append(card);
        rows.push({ ...r, content:r.excerpt, lead:!!r.leadOnly ||
          (Array.isArray(evidence?.ids) && !evidence.ids.includes(r.id)) });
      }
      const count = p.hasMore ? rows.length + ' of ' + p.matchingRecords : p.matchingRecords;
      status.textContent = !rows.length ? 'No matches. Try a different phrase or broaden your filters.' :
        count + (p.matchingRecords === 1 ? ' matching record' : ' matching records');
      const sources = rows.filter(r => !r.lead).length;
      if (rows.length && !sources)
        status.textContent += ' · Only possible leads so far. Try a name, date or more specific detail.';
      else if (sources && Array.isArray(evidence?.ids))
        status.textContent += ' · ' + sources + (sources === 1 ? ' suggested source' : ' suggested sources') +
          (p.hasMore ? ' shown' : '');
      more.hidden = !p.hasMore;
      more.textContent = 'Show more';
      if (append) first?.focus();
      else reveal();
    } catch (error) {
      if (append && hasErrorCode(error, 'QUERY_UNAVAILABLE')) {
        status.textContent = 'Could not load more memories. Your earlier results are still here.';
        more.textContent = 'Try loading more';
      } else {
        showError(error);
      }
    }
    root.removeAttribute('aria-busy');
    more.disabled = false;
  }
  toggle.onclick = () => expand(filters.hidden);
  more.onclick = () => run(true);
  // The offline demo runs in a sandbox that disallows form submissions.
  function submitQuestion() {
    if (form.reportValidity()) void run(false);
  }
  $('.ask-submit').onclick = submitQuestion;
  form.onsubmit = event => { event.preventDefault(); submitQuestion(); };
  form.onkeydown = event => {
    if (event.key === 'Enter' && !event.isComposing && event.target instanceof HTMLInputElement) {
      event.preventDefault();
      if (!event.repeat) submitQuestion();
    }
  };
  form.oninput = event => {
    if (event.target.closest('#ask-scope')) return;
    controls();
    if (event.target === fields.question && !searching) return;
    clear();
    if (event.target === fields.basis) void recent();
  };
  form.onreset = () => {
    pages.cancel();
    requestAnimationFrame(() => {
      controls(); clear(); expand(false);
      if (!root.hidden) { void recent(); fields.question.focus(); }
    });
  };
  const suggestions = snapshot().demo ?
    ['What did we keep from the ferry?', 'Where did we plant the lemon tree?', 'What did Mira play on Sundays?'] :
    ['Which ideas keep coming back?', 'What did I enjoy making?', 'What do I remember about home?'];
  for (const text of suggestions) {
    const button = node('button', text);
    button.onclick = () => {
      fields.question.value = text;
      fields.question.focus();
      submitQuestion();
    };
    examples.append(button);
  }
  if (!live()) {
    fields.mode.value = 'literal';
    fields.mode.closest('label').hidden = true;
    $('#ask-privacy').textContent = (snapshot().demo ? 'Sample' : 'Snapshot') + ' · Words only · Keepsakes excluded';
  }
  const close = $('#ask-close');
  close.onclick = dismiss;
  root.onclick = e => { if (e.target === root) dismiss(); };
  root.addEventListener('keydown', e => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (filters.hidden) dismiss();
      else { expand(false); toggle.focus(); }
    }
    if (e.key === 'Tab') {
      const controls = [...root.querySelectorAll('button, input, select, summary')]
        .filter(el => !el.disabled && el.getClientRects().length);
      const last = controls.at(-1);
      if (e.shiftKey && document.activeElement === close) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); close.focus(); }
    }
  });
  controls();
  return {
    clear() {
      clearRecent();
      controls();
      clear();
      if (!root.hidden) void recent();
    },
    open() {
      root.hidden = false;
      if (!items.length) void recent();
      fields.question.focus({preventScroll:true});
    },
    close() {
      latest.cancel();
      if (root.hasAttribute('aria-busy')) clear();
      root.hidden = true;
    },
    byId: id => rows.find(r=>r.id===id) ?? items.find(r=>r.id===id),
  };
}
