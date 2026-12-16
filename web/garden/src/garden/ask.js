import { errorMessage } from '../../public/errors.js';
import { eligible, visible, inArea, inMemoryView, scopeKinds, searchPages } from './browse.js';
import { snapshotQuestion, questionPassage } from './questions.js';
import { areaName, recordDate, readingTitle, kindName } from './identity.js';
import { icon, study } from './reading-nav.js';
import { queryGarden, searchGarden } from './session.js';

const capacity = 24;

const leadReasons = new Map([
  ['missing_name', 'The name may refer to someone else.'],
  ['name_only', 'The name matches, but the detail is unclear.'],
  ['missing_attribute', 'The requested detail is missing.'],
  ['missing_time', 'The timing is unclear.'],
  ['missing_topic', 'The topic may be different.'],
  ['question_only', 'The match is an unanswered question.'],
  ['fragment_only', 'The matching words may be unrelated.'],
  ['multiple_accounts', 'Several accounts give this detail. Compare the originals.'],
  ['uncertain_account', 'This account questions or corrects the detail.'],
  ['inferred_account', 'This detail comes from an assistant’s interpretation.'],
  ['unverified_speaker', 'The speaker uses “I” or “my”. Check whose words these are.'],
  ['translated_terms', 'The topic matches in translation. Check who and what the original describes.'],
  ['working_context', 'The project matches. Check the work notes for the detail.'],
  ['completed_terms', 'Related words appear in a completed step. Check the original handoff.'],
]);

export function evidenceLabel(record, evidence) {
  if (record.leadOnly || (Array.isArray(evidence?.ids) && !evidence.ids.includes(record.id)))
    return 'Possible lead · ' + (leadReasons.get(record.leadOnly) ?? 'Similar wording or meaning. Check the original.');
  const proof = record.recallReason?.corroboration;
  if (Array.isArray(evidence?.ids) && proof?.kind === 'extractive_passage')
    return proof.source === 'completed'
      ? 'Suggested source · Check this completed step in the original handoff.'
      : 'Suggested source · Check the name and detail in the original wording.';
  if (Array.isArray(evidence?.ids) && record.recallReason?.lexical?.nameMatch)
    return 'Suggested source · The name matched across scripts. Check the spelling in the original.';
  if (Array.isArray(evidence?.ids)) return 'Suggested source · Read the original to verify.';
  return '';
}

function windowOf(from, through) {
  if (!from || !through) throw Error('Choose both dates for each period.');
  if (from > through) throw Error('The start date must be on or before the end date.');
  const end = new Date(through + 'T00:00:00Z');
  end.setUTCDate(end.getUTCDate() + 1);
  if (!Number.isFinite(end.valueOf()) || end.getUTCFullYear() > 9999) throw Error('Check the end date.');
  return { since: from, before: end.toISOString().slice(0, 10) };
}

export function buildQuery(values, area, memoryView) {
  const question = values.question.trim();
  if (!question) throw Error('Enter a question or a few words.');
  const { mode, order, period } = values;
  const kind = values.kind || (memoryView === 'memories' ? 'memory' : undefined);
  const args = { question, area, memoryView, kind, mode, order, limit: 8, previewMaxChars: 280 };
  if (kind === 'memory') {
    if (values.basis) args.basis = values.basis;
    if (values.person?.trim()) args.person = values.person.trim();
  }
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

export function questionPages(request) {
  let active;
  function cancel() {
    active?.abort();
    active = null;
  }
  async function run(args, snapshot, offset = 0) {
    cancel();
    const current = active = new AbortController();
    try {
      const value = await request(args, current.signal);
      if (current !== active) return null;
      const { workspace, access, records, pagination: p } = value;
      const kind = args.kind ?? (args.memoryView ? undefined : 'memory');
      if (!workspace?.id || workspace.id !== snapshot.workspaceId || workspace.generation !== snapshot.generation ||
          access?.mode !== 'owner' || access.area !== (args.area ?? 'all') ||
          access.memoryView !== args.memoryView ||
          access.privacy?.visibility !== args.privacy?.visibility ||
          access.privacy?.sensitivity !== args.privacy?.sensitivity ||
          !Array.isArray(records) || records.length > args.limit || p?.offset !== offset ||
          !Number.isSafeInteger(p.matchingRecords) || p.returnedRecords !== records.length ||
          p.remainingAfterPage < 0 || p.remainingAfterPage !== p.matchingRecords - offset - records.length ||
          p.hasMore !== (p.remainingAfterPage > 0) || (p.hasMore && (!p.nextCursor || !records.length)) ||
          !records.every(r => r.id && r.status && eligible(r) && !r.keepsake && r.keepsakeSafe !== false &&
            inMemoryView(r,args.memoryView) && (!kind || r.kind === kind) && (!args.basis || args.basis === r.basis) &&
            (args.area === 'all' || !r.area || (r.area === args.area && r.areaSafe !== false)) &&
            (!args.compare || ['earlier', 'later'].includes(r.period)))) {
        throw Error('The results changed. Reopen the Garden before continuing.');
      }
      return value;
    } catch (error) {
      if (current !== active) return null;
      throw error;
    }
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

export function recentMemories(records, area, basis, memoryView = 'memories') {
  return records.filter(record => visible(record, { area, memoryView, includeKeepsakes: false }))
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
    const label = record.memorySpace === 'working' ? kindName(record) : perspective[record.basis] || kindName(record);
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
    button.innerHTML = study(record.id);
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
  async function recent() {
    const { area, memoryView } = scope();
    const kind = fields.kind.value || (memoryView === 'memories' ? 'memory' : undefined);
    const basis = kind === 'memory' ? fields.basis.value : '';
    items = [];
    list.replaceChildren(node('p', 'Loading memories…'));
    try {
      const page = live() ? await latest.run({clue:'',area,memoryView,privacy:scope().privacy,includeKeepsakes:false,kind,basis,
        order:'saved',offset:0,limit:capacity},snapshot()) :
        { records: inArea(snapshot().records, scope()) };
      if (!page || root.hidden || area !== scope().area || memoryView !== scope().memoryView) return;
      items = recentMemories(page.records.filter(r => !kind || r.kind === kind), area, basis, memoryView);
      list.replaceChildren(...items.map(r => entry(r, true)));
      if (!items.length) list.append(node('p','No recent memories in this view. Try a question or change the area.'));
    } catch {
      list.replaceChildren(node('p','Could not load recent memories. Try a question above.'));
    }
  }
  function controls() {
    const { memoryView } = scope();
    scopeKinds(fields.kind, memoryView);
    const type = memoryView === 'memories' ? 'memory' : fields.kind.value;
    const range = fields.period.value !== 'all';
    const compare = fields.period.value === 'compare';
    fields.person.disabled = fields.basis.disabled = type !== 'memory';
    $('#ask-dates').hidden = filters.hidden || !range;
    $('#ask-dates legend').textContent = compare ? 'Earlier period' : 'Event dates';
    $('#ask-dates fieldset:last-child').hidden = !compare;
    for (const input of root.querySelectorAll('input[type=date]')) input.disabled = !range || (!compare && input.name.startsWith('later'));
    const count = Number(memoryView !== 'memories' && !!type) + Number(type === 'memory' && !!fields.basis.value) +
      Number(type === 'memory' && !!fields.person.value.trim()) + Number(live() && fields.mode.value !== 'hybrid') + Number(range) + Number(fields.order.value !== 'relevance');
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
    start.hidden = fields.period.value !== 'all' || (!!fields.kind.value && fields.kind.value !== 'memory') ||
      (!fields.person.disabled && !!fields.person.value.trim());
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
  function renderInfo(value) {
    const { plan, search, dateCoverage, comparison } = value;
    const notes = [];
    if (search?.reason) notes.push(search.semanticUsed ?
      'Meaning search covers part of the selection. Word search covers all of it.' :
      'Meaning search is unavailable. Showing word matches only.');
    if (dateCoverage?.undated) notes.push('Before matching, ' + dateCoverage.undated +
      (dateCoverage.undated === 1 ? ' record had' : ' records had') + ' no event date and could not be included.');
    info.textContent = notes.join(' ');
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
  async function run(append) {
    if (!append) clear();
    try {
      if (!append) request = {...buildQuery(Object.fromEntries(new FormData(form)),scope().area,scope().memoryView), privacy:scope().privacy};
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
        renderInfo(value);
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
      if (rows.length && rows.every(r => r.lead))
        status.textContent += ' · Only possible leads so far. Try a name, date or more specific detail.';
      more.hidden = !p.hasMore;
      if (append) first?.focus();
      else reveal();
    } catch (error) {
      clear();
      searching = true;
      start.hidden = true;
      status.textContent = error instanceof TypeError ? 'The Garden could not respond. Check the connection and try again.' : errorMessage(error);
      reveal();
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
    if (event.target === fields.basis || event.target === fields.kind) void recent();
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
      latest.cancel();
      items = [];
      list.replaceChildren();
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
