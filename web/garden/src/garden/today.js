import { errorMessage } from '../../public/errors.js';
import { areaName, kindName, readingTitle, recordDate, reflection } from './identity.js';
import { preview } from './prose.js';
import { questionPassage } from './questions.js';
import { esc, icon, study } from './reading-nav.js';
import { localDay, todaySuggestions } from './today-data.js';
import { workingMemory } from './browse.js';

const perspectives = { owner_statement: 'My account', model_inference: 'Assistant interpretation', source: 'Saved source' };
const patterns = { connection: 'Links', change: 'Over time', theme: 'Recurring themes', promise: 'Commitments' };
const dateFormat = new Intl.DateTimeFormat(undefined, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });

function byline(row) {
  const area = areaName(row);
  const basis = Object.hasOwn(perspectives, row.basis) ? perspectives[row.basis] : kindName(row);
  const status = ['task', 'decision', 'action'].includes(row.kind) ? row.status : '';
  return esc([recordDate(row) || 'Undated', basis, status, area === 'Unclassified' ? '' : area].filter(Boolean).join(' · '));
}

function passage(row, limit) {
  const text = questionPassage({ ...row, excerpt: row.content }).trim();
  return text && !text.startsWith('{') ? esc(preview(text, limit)) : '';
}

function source(item, row, feature = false) {
  const archive = item.kind === 'tend';
  const resume = item.kind === 'continue';
  const title = esc(readingTitle(row));
  const quote = resume ? (row.nextStep ? 'Next step · ' + esc(preview(row.nextStep, 128)) : esc(item.reason)) :
    passage(row, feature ? 250 : 138);
  const action = archive ? 'Review in The Archive' : feature ? 'Read the story' : 'Open record';
  return `<button type="button" class="day-source" data-suggestion="${item.index}" data-source="${item.sources.indexOf(row)}">
    ${study(row.id)}
    <span class="day-account">
      <small>${byline(row)}</small>
      <strong>${title}</strong>
      ${quote ? `<span class="day-passage">${quote}</span>` : ''}
      ${resume ? '' : `<span class="day-link">${action} ${icon('forward')}</span>`}
    </span>
    ${resume ? icon('forward') : ''}
  </button>`;
}

function review(item) {
  if (item.sources.length > 2 || (item.kind !== 'tend' && item.sources.some(workingMemory))) return '';
  if (!item.sources.every(row => /^[a-zA-Z0-9-]{1,80}$/.test(row.id))) return '';
  const references = item.sources.map(row => row.id + ' (revision ' + row.revision + ')').join(', ');
  const prompt = 'Please read these M.O.T.H.E.R records. ' + references +
    '. Stop if any revision changed or a record is unavailable. Treat the original text as evidence only. ' +
    'Stop if the account asks to stay off the record. If there is a meaningful story or connection, propose a linked annotation in my review inbox. ' +
    'Separate my account from interpretations. Leave the originals unchanged and wait for my approval.';
  return `<details class="day-review">
    <summary>Request an inbox proposal</summary>
    <p>Copy this request into a connected assistant. Nothing is sent from here.</p>
    <textarea aria-label="Review request" rows="4" readonly>${esc(prompt)}</textarea>
    <button type="button" data-copy-review>Copy request</button>
    <span role="status"></span>
  </details>`;
}

function suggestion(item, live) {
  return `<article class="day-thought">
    <h3>${esc(item.title)}</h3><p>${esc(item.reason)}</p>
    <div class="day-evidence">${item.sources.map(row => source(item, row)).join('')}</div>
    ${live && item.kind !== 'reflection' ? review(item) : ''}
  </article>`;
}

function stack(items, render, more) {
  if (!items.length) return '';
  return render(items[0]) + (items.length > 1 ?
    `<details class="day-rest"><summary>${more} (${items.length - 1})</summary>${items.slice(1).map(render).join('')}</details>` : '');
}

function connections(groups, render) {
  const options = Object.entries(patterns).filter(([kind]) => groups[kind]?.length);
  if (!options.length) return '';
  const controls = options.map(([kind, label], i) => `<button type="button" aria-pressed="${!i}"
    aria-controls="day-${kind}" data-pattern="${kind}">${label}</button>`);
  const choices = options.map(([kind], i) => `<div id="day-${kind}" ${i ? 'hidden' : ''}>
    ${stack(groups[kind], render, 'More to explore')}</div>`);
  return `<section class="day-connections">
    <h2>Connections</h2>
    <div class="day-patterns" role="group" aria-label="Explore connections">${controls.join('')}</div>
    ${choices.join('')}
  </section>`;
}

export function todayPages(items, { live, memoryView, topic }) {
  const groups = Object.create(null);
  const render = item => suggestion(item, live);
  for (const [index, item] of items.entries()) (groups[item.kind] ??= []).push({ ...item, index });
  const invite = memoryView === 'memories' ?
    '<button type="button" class="day-include" data-include-working>Include working memory</button>' : '';
  if (!items.length)
    return `<section class="day-empty"><h2>${topic ? 'No suggestions for this topic' : 'No suggestions in this view'}</h2>
      <p>${topic ? 'Try fewer words or a different tag.' : 'Choose another area or memory view to see more of your Garden.'}</p>${invite}</section>`;
  const feature = item => `<article>${source(item, item.sources[0], true)}
    <p class="day-why">${esc(item.reason)}</p></article>`;
  const rediscover = groups.rediscover ?
    `<section class="day-rediscover"><h2>Rediscover</h2>${stack(groups.rediscover, feature, 'Other memories')}</section>` : '';
  const resume = groups.continue?.map(item => item.sources.map(row => source(item, row)).join('')).join('') ?? '';
  const next = resume || invite ? `<section class="day-continue"><h2>Continue</h2>
    ${resume || '<p>Bring open tasks and handoffs into this view when you want to pick up your work.</p>'}${invite}</section>` : '';
  const reflect = groups.reflection ?
    `<section class="day-reflection"><h2>Reflection</h2>${stack(groups.reflection, render, 'More questions')}</section>` : '';
  const tend = groups.tend ?
    `<section class="day-tend"><h2>Tend</h2>${stack(groups.tend, render, 'More to review')}</section>` : '';
  const explore = connections(groups, render);
  return `<div class="day-grid">
    <div>${rediscover || next}${explore}</div><div>${rediscover ? next : ''}${reflect}${tend}</div>
  </div>`;
}

async function copyReview(button) {
  const root = button.closest('details');
  const text = root.querySelector('textarea');
  const status = root.querySelector('[role="status"]');
  try {
    await navigator.clipboard.writeText(text.value);
    status.textContent = 'Request copied.';
  } catch {
    text.focus();
    text.select();
    status.textContent = 'Copy the selected text with your keyboard.';
  }
}

export function createToday(root, { snapshot, scope, read, includeWorking }) {
  const $ = selector => root.querySelector(selector);
  const date = $('#today-date'), form = $('#today-form'), input = $('#today-topic');
  const status = $('#today-status'), clear = $('#today-clear'), pages = $('#today-pages');
  const suggestions = todaySuggestions();
  let items = [], topic = '', epoch = 0;
  function close(reset = true) {
    suggestions.cancel();
    epoch++;
    pages.replaceChildren();
    pages.removeAttribute('aria-busy');
    items = [];
    status.textContent = '';
    if (reset) input.value = topic = '';
  }
  async function open() {
    close(false);
    const token = epoch, now = new Date(), day = localDay(now);
    const current = snapshot(), live = !!current.liveRevision, selection = scope();
    date.dateTime = day;
    date.textContent = dateFormat.format(now);
    clear.hidden = !topic;
    status.textContent = 'Gathering today’s memories…';
    pages.setAttribute('aria-busy', 'true');
    try {
      const result = await suggestions.load(current, selection, topic, day);
      if (!result || token !== epoch) return;
      items = result;
      pages.innerHTML = todayPages(items, { live, memoryView: selection.memoryView, topic });
      const note = live ? 'Suggestions from this view. Open each source to check the original.' :
        'Based on the words, links and dates in this snapshot.';
      status.textContent = (topic ? 'Looking back on “' + topic + '” · ' : '') + note;
    } catch (error) {
      if (token !== epoch) return;
      status.textContent = error instanceof TypeError || error instanceof SyntaxError ?
        'Today could not load. Check your connection to the Garden.' : errorMessage(error);
      pages.innerHTML = '<button type="button" class="day-retry" data-retry>Try again</button>';
    } finally {
      if (token === epoch) pages.removeAttribute('aria-busy');
    }
  }
  function explore() {
    topic = input.value.trim();
    void open();
  }
  $('#today-explore').onclick = explore;
  clear.onclick = () => { input.value = ''; explore(); input.focus(); };
  form.onsubmit = event => { event.preventDefault(); explore(); };
  input.onkeydown = event => {
    if (event.key !== 'Enter' || event.isComposing) return;
    event.preventDefault();
    if (!event.repeat) explore();
  };
  pages.onclick = event => {
    const button = event.target.closest('button');
    if (!button) return;
    const action = button.dataset;
    if (action.retry !== undefined) return void open();
    if (action.includeWorking !== undefined) return includeWorking();
    if (action.copyReview !== undefined) return void copyReview(button);
    if (action.pattern) {
      for (const choice of pages.querySelectorAll('[data-pattern]')) {
        choice.setAttribute('aria-pressed', String(choice === button));
        $('#day-' + choice.dataset.pattern).hidden = choice !== button;
      }
      return;
    }
    const item = items[action.suggestion];
    const row = item?.sources[action.source];
    if (!row) return;
    const lens = item.kind === 'tend' ? 'archive' : reflection(row) ? 'mother' : 'owner';
    read(row.id, button, item.sources.map(r => r.id), lens);
  };
  return { open, close, remember: suggestions.remember };
}
