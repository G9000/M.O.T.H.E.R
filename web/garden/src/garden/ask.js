import { errorMessage } from '../../public/errors.js';
import { eligible, visible, searchPages } from './browse.js';
import { createMap } from './map.js';
import { capacity } from './constellation.js';
import { queryGarden, searchGarden } from './session.js';

function windowOf(from, through) {
  if (!from || !through) throw Error('Choose both dates for each period.');
  if (from > through) throw Error('The start date must be on or before the end date.');
  // Inputs are calendar dates. Do not let the browser's local timezone change the day.
  const end = new Date(through + 'T00:00:00Z');
  end.setUTCDate(end.getUTCDate() + 1);
  if (!Number.isFinite(end.valueOf()) || end.getUTCFullYear() > 9999) throw Error('Check the end date.');
  return { since: from, before: end.toISOString().slice(0, 10) };
}

export function buildQuery(values, area) {
  const question = values.question.trim();
  if (!question) throw Error('Enter a question or a few words.');
  const { kind, mode, order, period } = values;
  const args = { question, area, kind, mode, order, limit: 8, previewMaxChars: 280 };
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
      if (!workspace?.id || workspace.id !== snapshot.workspaceId || workspace.generation !== snapshot.generation ||
          access?.mode !== 'owner' || access.area !== (args.area ?? 'all') ||
          !Array.isArray(records) || records.length > args.limit || p?.offset !== offset ||
          !Number.isSafeInteger(p.matchingRecords) || p.returnedRecords !== records.length ||
          p.remainingAfterPage < 0 || p.remainingAfterPage !== p.matchingRecords - offset - records.length ||
          p.hasMore !== (p.remainingAfterPage > 0) || (p.hasMore && (!p.nextCursor || !records.length)) ||
          !records.every(r => r.id && r.status && eligible(r) && !r.keepsake && r.keepsakeSafe !== false &&
            r.kind === (args.kind ?? 'memory') && (!args.basis || args.basis === r.basis) &&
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

export function recentMemories(records, area, basis) {
  return records.filter(record => visible(record, { area, includeKeepsakes: false }))
    .filter(record => record.kind === 'memory' && record.status === 'active' && eligible(record) &&
      (!basis || basis === record.basis))
    .sort((a,b) => Date.parse(b.createdAt) - Date.parse(a.createdAt))
    .slice(0, capacity);
}

function marker() {
  const mark = node('i','','map-mark');
  mark.setAttribute('aria-hidden','true');
  return mark;
}

function resultRow(record, open) {
  const button = node('button', '', 'ask-row');
  const text = node('span');
  const when = record.eventDate?.value ? 'Happened ' + date(record.eventDate.value) :
    'Saved ' + new Date(record.createdAt).toLocaleDateString(undefined,{year:'numeric',month:'short',day:'numeric'});
  const label = perspective[record.basis] || record.kind;
  const reason = record.recallReason;
  const found = reason?.lexical && reason.semantic ? 'Words and meaning' : reason?.semantic ? 'Similar meaning' : 'Words';
  const passage = record.match?.startByte > 0 && record.match.text ? record.match : null;
  const excerpt = passage ? '…' + passage.text : record.excerpt;
  text.append(node('small',label + '  ·  ' + when), node('strong',record.title),
    node('span',excerpt + ((passage ?? record).truncated ? '…' : ''), 'ask-passage'),
    node('small',found + '  ·  ' + record.actor + '  ·  Revision ' + record.revision));
  button.append(marker(),text);
  button.onclick = () => open(record,button);
  return button;
}

export function createAsk(root, { snapshot, scope, read }) {
  const $ = s => root.querySelector(s);
  const form = $('#ask-form'), fields = form.elements, toggle = $('#ask-toggle'), filters = $('#ask-filters');
  const examples = $('#ask-examples'), results = $('#ask-results'), status = $('#ask-status');
  const start = $('#ask-start'), list = $('#ask-recent');
  const switches = root.querySelectorAll('.ask-switch button');
  const pane = $('.ask-scroll'), detail = $('#map-selection');
  const entries = new Map();
  const map = createMap($('.atlas'), (point,graph) => {
    detail.hidden = !point;
    detail.replaceChildren();
    for (const part of [start,results,info,more,status]) part.classList.toggle('behind-map',!!point);
    if (!point) return;
    if (!filters.hidden) expand(false);
    const back = node('button','← Back to list','map-back');
    back.onclick = () => { map.choose(null); point.el.focus({preventScroll:true}); };
    detail.append(back);
    const heading = node('h3',point.record?.title ?? point.label);
    heading.style.color = point.color ?? point.group.color;
    detail.append(heading);
    function related(other, why) {
      const b = node('button','','map-item');
      b.append(node('small',why),node('strong',other.record.title));
      b.onclick = () => { map.choose(other); other.el.focus({preventScroll:true}); };
      b.onpointerenter = () => map.highlight(other.record.id);
      b.onpointerleave = () => map.highlight();
      detail.append(b);
    }
    if (point.record) {
      const record = point.record;
      const meta = (perspective[record.basis] || record.kind)+'  ·  '+new Date(record.createdAt).toLocaleDateString();
      detail.append(node('small',meta));
      if (record.excerpt) detail.append(node('p',record.excerpt+(record.truncated?'…':'')));
      const readButton = node('button','Open record ↗','map-read');
      readButton.onclick = () => open(record,readButton);
      detail.append(readButton);
      const group = node('button',(point.group.key ? 'Title word' : 'Group')+'  /  '+point.group.label+'  →','map-back');
      group.onclick = () => map.choose(point.group);
      detail.append(group);
      for (const {a,b,reference,word} of graph.links) {
        if (a!==point && b!==point) continue;
        const other = a===point ? b : a;
        related(other,reference ? (record.references?.includes(other.record.id) ? 'References' : 'Referenced by') : 'Shared title word · '+word);
      }
    } else {
      const frame=node('button','Zoom to group','map-frame');
      frame.onclick=()=>map.frame(point);
      detail.append(frame);
      for (const n of point.members) related(n,point.key ? 'Shared title word' : 'In this group');
    }
    pane.scrollTop = 0;
    if (matchMedia('(max-width:890px)').matches) detail.scrollIntoView({block:'nearest'});
  });
  function track(entry,record) {
    entries.set(record.id,entry);
    entry.onfocus = entry.onpointerenter = () => map.highlight(record.id);
    entry.onblur = entry.onpointerleave = () => map.highlight();
  }
  function redraw(data,empty) {
    const graph = map.show(data,empty);
    for (const entry of entries.values()) entry.style.removeProperty('--color');
    for (const n of graph.nodes) entries.get(n.record.id)?.style.setProperty('--color',n.group.color);
  }
  function selectList(id) {
    for (const button of switches) button.setAttribute('aria-pressed', String(button.getAttribute('aria-controls') === id));
    list.hidden = id !== list.id;
    examples.hidden = id !== examples.id;
  }
  for (const button of switches) button.onclick = () => selectList(button.getAttribute('aria-controls'));
  // The walk snapshot can be filled entirely by other record kinds. Ask the owner
  // to filter dependencies and perspective across all records before limiting.
  const latest = searchPages(searchGarden);
  let items = [], searching = false;
  async function recent() {
    const area = scope().area, basis = fields.basis.value;
    items = [];
    list.replaceChildren();
    if (!searching) {
      entries.clear();
      redraw([],start.hidden ? 'Search to map your results' : 'Loading memories…');
    }
    try {
      const page = await latest.run({clue:'',area,includeKeepsakes:false,kind:'memory',basis,
        order:'saved',offset:0,limit:capacity},snapshot());
      if (!page || root.hidden || area !== scope().area || basis !== fields.basis.value) return;
      items = recentMemories(page.records,area,basis);
    } catch {
      if (!searching) redraw([],'Recent memories unavailable');
      list.append(node('p','Could not load recent memories. Try a search above.'));
      return;
    }
    for (const r of items) {
      const entry = node('button');
      const title = node('span','', 'ask-title');
      title.append(node('strong', r.title), node('small', perspective[r.basis] || 'Memory'));
      const saved = new Date(r.createdAt).toLocaleDateString(undefined,{day:'numeric', month:'short', year:'numeric'});
      title.lastChild.append('  ·  '+saved);
      entry.append(marker(), title);
      if (!searching) track(entry,r);
      entry.onclick = () => read(r.id,entry,items.map(item=>item.id),r.basis === 'model_inference' ? 'mother' : 'owner');
      list.append(entry);
    }
    if (!searching && !start.hidden) redraw(items);
    if (!items.length) list.append(node('p','No recent memories in this view. Search the full Garden above.'));
  }
  const info = $('#ask-info'), more = $('#ask-more');
  const pages = questionPages(queryGarden);
  let rows = [], cursor = null, request, columns = {};
  function controls() {
    const type = fields.kind.value;
    const range = fields.period.value !== 'all';
    const compare = fields.period.value === 'compare';
    fields.person.disabled = fields.basis.disabled = type !== 'memory';
    $('#ask-dates').hidden = filters.hidden || !range;
    $('#ask-dates legend').textContent = compare ? 'Earlier period' : 'Event dates';
    $('#ask-dates fieldset:last-child').hidden = !compare;
    for (const input of root.querySelectorAll('input[type=date]')) input.disabled = !range || (!compare && input.name.startsWith('later'));
    const count = Number(type !== 'memory') + Number(type === 'memory' && !!fields.basis.value) +
      Number(type === 'memory' && !!fields.person.value.trim()) + Number(fields.mode.value !== 'hybrid') + Number(range) + Number(fields.order.value !== 'relevance');
    $('#ask-toggle span').textContent = count ? 'Filters (' + count + ')' : 'Filters';
  }
  function clear() {
    pages.cancel();
    searching = false;
    entries.clear();
    list.querySelectorAll('button').forEach((entry,index) => track(entry,items[index]));
    rows = [];
    cursor = null;
    columns = {};
    more.hidden = true;
    more.disabled = false;
    start.hidden = fields.period.value !== 'all' || fields.kind.value !== 'memory' || !!fields.person.value.trim();
    redraw(start.hidden ? [] : items,start.hidden ? 'Search to map your results' : 'No recent memories');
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
  function open(record, button) {
    read(record.id,button,(searching ? rows : items).map(r=>r.id),record.basis === 'model_inference' ? 'mother' : 'owner');
  }
  function reveal() {
    pane.scrollTop = 0;
  }
  async function run(append) {
    if (!append) clear();
    try {
      if (!append) request = buildQuery(Object.fromEntries(new FormData(form)),scope().area);
      searching = true;
      if (!append) {
        entries.clear();
        redraw([],'Searching…');
      }
      root.setAttribute('aria-busy','true');
      start.hidden = true;
      more.disabled = true;
      status.textContent = 'Searching your Garden…';
      const args = append ? { ...request, cursor } : request;
      const value = await pages.run(args,snapshot(),rows.length);
      if (!value) return;
      if (!append) {
        expand(false);
        renderInfo(value);
      }
      const p = value.pagination;
      cursor = p.hasMore ? p.nextCursor : null;
      let first;
      for (const r of value.records) {
        const card = resultRow(r,open);
        track(card,r);
        first ??= card;
        (columns[r.period] || results).append(card);
        rows.push({ ...r,content:r.excerpt });
      }
      redraw(rows,'No matches');
      const count = p.hasMore ? rows.length + ' of ' + p.matchingRecords : p.matchingRecords;
      status.textContent = !rows.length ? 'No matches. Try a different phrase or broaden your filters.' :
        count + (p.matchingRecords === 1 ? ' result' : ' results');
      more.hidden = !cursor;
      if (append) first?.focus();
      else reveal();
    } catch (error) {
      clear();
      searching = true;
      redraw([],'Could not map results');
      start.hidden = true;
      status.textContent = error instanceof TypeError ? 'The Garden could not respond. Check the connection and try again.' : errorMessage(error);
      reveal();
    }
    root.removeAttribute('aria-busy');
    more.disabled = false;
  }
  toggle.onclick = () => expand(filters.hidden);
  more.onclick = () => run(true);
  form.onsubmit = event => { event.preventDefault(); void run(false); };
  form.oninput = event => {
    controls();
    if (event.target === fields.question && !searching && detail.hidden) return;
    clear();
    if (event.target === fields.basis) recent();
  };
  form.onreset = () => {
    pages.cancel();
    // A native reset applies its default values after the reset event and its microtasks.
    requestAnimationFrame(() => {
      controls(); clear(); recent(); expand(false); fields.question.focus();
    });
  };
  for (const b of examples.querySelectorAll('button')) b.onclick = () => {
    fields.question.value = b.textContent;
    fields.question.focus();
    form.requestSubmit();
  };
  root.addEventListener('keydown',event=>{
    if (event.key === 'Escape') { map.choose(null); map.expand(false); }
  });
  controls();
  return { clear, recent, byId: id => rows.find(r=>r.id===id) ?? items.find(r=>r.id===id), focus: () => { if ($('.atlas').hasAttribute('data-wide')) map.expand(false); fields.question.focus(); } };
}
