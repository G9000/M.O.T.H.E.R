import { errorMessage } from './errors.js';
import {mountMemoryControls, memoryStatusText} from './memory-controls.js';
import { mountGardening } from './gardening.js';

/**
 * @template {HTMLElement} T
 * @param {string} id
 * @param {new () => T} type
 */
function control(id, type) {
  const node = document.getElementById(id);
  if (!(node instanceof type)) throw Error('Missing Agent trust control: ' + id);
  return node;
}

const agents = control('agents', HTMLElement);
const activity = control('activity', HTMLElement);
const notice = control('notice', HTMLElement);
const refresh = control('refresh', HTMLButtonElement);
const serviceStatus = control('service-status', HTMLElement);
const recallForm = control('recall-form', HTMLFormElement);
const recallApp = control('recall-app', HTMLSelectElement);
const recallProfile = control('recall-profile', HTMLSelectElement);
const recallQuery = control('recall-query', HTMLInputElement);
const recallConversation = control('recall-conversation', HTMLInputElement);
const recallSubmit = control('recall-submit', HTMLButtonElement);
const recallDetails = control('recall-details', HTMLElement);
const recallStatus = control('recall-status', HTMLElement);
const recallResults = control('recall-results', HTMLElement);
const session = sessionStorage.getItem('garden-session');
const MiB = 1024 * 1024;
const memoryControls = mountMemoryControls(document.querySelector('#memory-controls'), {request});
const gardening = mountGardening(control('gardening', HTMLElement), request, payload => request(payload, undefined, '/api/inbox'));
const MODES = {
  manual_review: 'Manual review — every attachment waits for you',
  trusted_companion: 'Trusted companion — routine attachments you ask for commit automatically',
  autonomous_gardening: 'Autonomous attachments — includes backfill within limits',
};

async function request(payload, signal, path = '/api/trust') {
  if (!session) throw new Error('Open Agent trust from your live Garden launch link.');
  const headers = { Authorization: 'Bearer ' + session };
  if (payload) headers['Content-Type'] = 'application/json';
  const response = await fetch(path, {
    method: payload ? 'POST' : 'GET',
    headers,
    body: payload ? JSON.stringify(payload) : undefined,
    cache: 'no-store',
    signal,
  });
  if (response.status === 401) throw new Error('Reopen the live Garden to refresh your owner session.');
  const value = await response.json().catch(() => ({}));
  if (!response.ok) {
    throw Object.assign(new Error(value.message || 'Agent trust is unavailable.'), { code: value.code });
  }
  return value;
}

function element(tag, text, className) {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  if (className) node.className = className;
  return node;
}

function addField(fields, label, value) {
  const detail = element('dd');
  detail.append(value);
  fields.append(element('dt', label), detail);
}

function timestamp(value, fallback) {
  if (!value) return fallback;
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return 'Unavailable';
  const time = element('time', date.toLocaleString());
  time.dateTime = value;
  time.title = value;
  return time;
}

function renderService({ build, observedSince }) {
  serviceStatus.replaceChildren();
  addField(serviceStatus, 'Running build', build?.version || 'Unavailable');
  addField(serviceStatus, 'Source HEAD', build?.revision ? element('code', build.revision) : 'Unavailable');
  addField(serviceStatus, 'Binary SHA-256', build?.binarySha256
    ? element('code', build.binarySha256) : 'Unavailable');
  addField(serviceStatus, 'Observing since', timestamp(observedSince, 'Unavailable'));
}

const RECALL_SCOPES = {
  all: 'All records eligible for recall',
  shared: 'Records explicitly shared with this app',
  unavailable: 'Unavailable',
};
let recallAgents = new Map();
let pendingPreview;

function option(value, label) {
  const node = element('option', label);
  node.value = value;
  return node;
}

function clearPreview() {
  pendingPreview?.abort();
  pendingPreview = undefined;
  recallStatus.textContent = '';
  recallResults.replaceChildren();
  recallSubmit.disabled = recallQuery.disabled;
}

function renderRecallDetails(recall) {
  recallDetails.replaceChildren();
  const unobserved = recall ? 'No successful refresh observed' : 'Unavailable';
  const profile = recall?.selectedProfile ?? (recall?.lastSuccessfulRefreshAt ? 'No profile' : unobserved);
  addField(recallDetails, 'Selected context profile', profile);
  addField(recallDetails, 'Effective recall scope', RECALL_SCOPES[recall?.scope] || 'Unavailable');
  addField(recallDetails, 'Last successful context refresh',
    timestamp(recall?.lastSuccessfulRefreshAt, recall ? 'None observed since the owner service started.' : 'Unavailable'));
}

function selectRecallApp() {
  const app = recallAgents.get(recallApp.value);
  const recall = app?.recall;
  const enabled = recall?.scope === 'all' || recall?.scope === 'shared';
  recallProfile.disabled = recallQuery.disabled = recallConversation.disabled = !enabled;
  recallConversation.value = '';
  recallProfile.value = '';
  clearPreview();
  recallDetails.hidden = !app;
  if (!app) return;
  renderRecallDetails(recall);
  if (!enabled) recallStatus.textContent = 'Recall preview is unavailable for this app.';
}

function renderRecallOptions(overview) {
  const previousApp = recallApp.value;
  recallAgents = new Map(overview.agents.map(agent => [agent.clientId, agent]));
  recallApp.replaceChildren(option('', 'Choose an app'),
    ...overview.agents.map(agent => option(agent.clientId, agent.clientId)));
  recallApp.value = recallAgents.has(previousApp) ? previousApp : '';
  recallApp.disabled = !recallAgents.size;
  recallProfile.replaceChildren(option('', "Use the app's last observed profile"), option('-', 'No profile'),
    ...(overview.recallProfiles || []).map(profile => option(profile, profile)));
  selectRecallApp();
  if (!recallAgents.size) recallStatus.textContent = 'No app grants are available to preview.';
}

function renderRecallList(label, records, empty) {
  recallResults.append(element('h3', label));
  if (!records.length) {
    recallResults.append(element('p', empty, 'muted'));
    return;
  }
  const list = element('ul');
  for (const record of records) {
    const item = element('li');
    item.append(element('strong', record.title || record.id), record.kind ? ' (' + record.kind + ')' : '');
    const excerpt = record.excerpt ?? record.content;
    if (excerpt) item.append(element('p', excerpt, 'recall-excerpt'));
    if (record.truncated) {
      item.append(element('p', record.compact ? 'Excerpt omitted by the response budget.' : 'Excerpt shortened.', 'muted'));
    }
    list.append(item);
  }
  recallResults.append(list);
}

async function previewRecall(event) {
  event.preventDefault();
  if (recallSubmit.disabled) return;
  const payload = { action: 'previewRecall', clientId: recallApp.value };
  if (recallConversation.value.trim()) payload.conversationId = recallConversation.value.trim();
  const query = recallQuery.value.trim();
  if (query) payload.query = query;
  if (recallProfile.value) payload.profile = recallProfile.value === '-' ? null : recallProfile.value;
  clearPreview();
  const preview = pendingPreview = new AbortController();
  recallSubmit.disabled = true;
  recallStatus.textContent = 'Loading recall preview…';
  try {
    const { context, recall } = await request(payload, preview.signal);
    if (preview.signal.aborted) return;
    renderRecallDetails(recall);
    const records = context.records || [];
    const pinned = context.pinned || [];
    const profile = context.selection?.profile || 'no profile';
    const omitted = context.selection?.omittedRecords ?? context.omitted ?? 0;
    recallStatus.textContent = 'Preview for ' + payload.clientId + ' (' + profile + '). '
      + records.length + ' record previews and ' + pinned.length + ' pinned records returned.'
      + (omitted ? ' ' + omitted + ' matching records were omitted.' : '');
    renderRecallList('Record previews', records, 'No records matched this preview.');
    renderRecallList('Pinned context', pinned, 'No pinned records were returned.');
    recallResults.append(element('p', memoryStatusText(context.memoryStatus), 'muted'));
  } catch (error) {
    if (!preview.signal.aborted) recallStatus.textContent = errorMessage(error);
  } finally {
    if (pendingPreview === preview) {
      pendingPreview = undefined;
      recallSubmit.disabled = recallQuery.disabled;
    }
  }
}

function renderAgent(agent, limits, observedSince) {
  const section = element('section');
  section.append(element('h2', agent.clientId));
  const automatic = agent.effective.routineAttachments === 'automatic';
  section.append(element('p', automatic ? 'Routine attachments commit automatically.' : 'Every attachment waits for your review.',
    automatic ? 'mode-auto' : 'mode-manual'));
  const fields = element('dl');
  const field = (label, value) => addField(fields, label, value);
  field('Granted scopes', agent.scopes.join(', ') || 'none');
  field('Record visibility', String(agent.visibility ?? 'unknown'));
  field('Last observed request', timestamp(agent.lastHostRequestAt,
    observedSince ? 'No activity observed since the owner service started.' : 'Unavailable'));
  field('Last successful record read', timestamp(agent.lastRecordReadAt,
    observedSince ? 'No successful record read observed since the owner service started.' : 'Unavailable'));
  field('Policy revision', String(agent.policy.revision) + (agent.policy.updatedAt ? ' · ' + new Date(agent.policy.updatedAt).toLocaleString() : ' · default'));
  section.append(fields);
  if (!agent.eligibleForTrust) {
    section.append(element('p', 'This credential lacks read and media:attach, so it cannot be trusted with attachments. Grants are changed with the owner CLI.', 'muted'));
    return section;
  }
  const form = element('div', undefined, 'actions');
  const modeLabel = element('label', 'Trust mode');
  const mode = element('select');
  for (const [value, text] of Object.entries(MODES)) {
    const option = element('option', text);
    option.value = value;
    option.selected = value === agent.policy.mode;
    mode.append(option);
  }
  modeLabel.append(mode);
  const countLabel = element('label', 'Automatic commits per day');
  const count = element('input');
  Object.assign(count, { type: 'number', min: 1, max: limits.maxAutoCommitsPerDay, value: agent.policy.maxAutoCommitsPerDay });
  countLabel.append(count);
  const bytesLabel = element('label', 'Automatic MiB per day');
  const bytes = element('input');
  Object.assign(bytes, { type: 'number', min: 1, max: limits.maxAutoBytesPerDay / MiB, value: Math.round(agent.policy.maxAutoBytesPerDay / MiB) });
  bytesLabel.append(bytes);
  const save = element('button', 'Save trust', 'save');
  save.type = 'button';
  const revoke = element('button', 'Return to manual review', 'revoke');
  revoke.type = 'button';
  revoke.disabled = agent.policy.mode === 'manual_review';
  const apply = async (chosen) => {
    save.disabled = revoke.disabled = true;
    notice.textContent = 'Saving trust for ' + agent.clientId + '…';
    try {
      await request({
        action: 'set', clientId: agent.clientId, mode: chosen,
        maxAutoCommitsPerDay: Number(count.value), maxAutoBytesPerDay: Math.round(Number(bytes.value) * MiB),
        expectedRevision: agent.policy.revision,
      });
      notice.textContent = 'Saved. ' + agent.clientId + ' now uses ' + chosen.replaceAll('_', ' ') + '.';
      await load();
    } catch (error) {
      notice.textContent = errorMessage(error);
      save.disabled = false;
      revoke.disabled = agent.policy.mode === 'manual_review';
    }
  };
  save.addEventListener('click', () => apply(mode.value));
  revoke.addEventListener('click', () => apply('manual_review'));
  form.append(modeLabel, countLabel, bytesLabel, save, revoke);
  section.append(form);
  return section;
}

function mechanism(item) {
  const by = item.authorization && item.authorization.mechanism;
  if (by === 'owner_granted_trust_policy') return 'trust policy (rev ' + item.authorization.policy.policyRevision + ')';
  if (by === 'owner_manual_approval') return 'you approved';
  return '—';
}

function renderActivity(items) {
  activity.replaceChildren();
  if (!items.length) {
    activity.append(element('p', 'No attachment operations yet.', 'muted'));
    return;
  }
  const table = element('table');
  const head = element('tr');
  for (const title of ['When', 'Agent', 'Memory', 'File', 'Status', 'Authorized by', 'Digest', '']) head.append(element('th', title));
  table.append(head);
  for (const item of items) {
    const row = element('tr');
    const when = item.createdAt ? new Date(item.createdAt * 1000).toLocaleString() : '';
    const digest = item.verification?.sha256 || item.file?.sha256 || '';
    const status = item.reviewReason && item.status === 'pending_owner_review'
      ? 'pending review: ' + item.reviewReason.replaceAll('_', ' ') : String(item.status).replaceAll('_', ' ');
    for (const text of [when, item.proposedBy, item.memoryTitle, item.file?.fileName || '', status, mechanism(item), digest.slice(0, 12)]) {
      row.append(element('td', text));
    }
    const cell = element('td');
    if (item.status === 'approved' && item.reviewId) {
      const retract = element('button', 'Retract link', 'revoke');
      retract.type = 'button';
      retract.addEventListener('click', async () => {
        if (!confirm('Remove this media link from "' + item.memoryTitle + '"? The original file and receipt stay in the Garden.')) return;
        retract.disabled = true;
        try {
          await request({ action: 'retract', operationId: item.operationId, reviewId: item.reviewId });
          notice.textContent = 'Link retracted.';
          await load();
        } catch (error) {
          notice.textContent = errorMessage(error);
          retract.disabled = false;
        }
      });
      cell.append(retract);
    }
    row.append(cell);
    table.append(row);
  }
  activity.append(table);
}

async function load() {
  refresh.disabled = true;
  try {
    const overview = await request();
    for (const item of document.querySelectorAll('[data-attachments]')) {
      if (item instanceof HTMLElement) item.hidden = overview.attachmentsAvailable === false;
    }
    renderService(overview);
    renderRecallOptions(overview);
    agents.replaceChildren(...overview.agents.map(agent => renderAgent(agent, overview.limits, overview.observedSince)));
    if (!overview.agents.length) agents.append(element('p', 'No app grants.', 'muted'));
    renderActivity(overview.activity || []);
    await Promise.all([gardening.load(), memoryControls.load()]);
  } catch (error) {
    notice.textContent = errorMessage(error);
  } finally {
    refresh.disabled = false;
  }
}

refresh.addEventListener('click', load);
recallApp.addEventListener('change', selectRecallApp);
recallProfile.addEventListener('change', clearPreview);
recallQuery.addEventListener('input', clearPreview);
recallConversation.addEventListener('input', clearPreview);
recallForm.addEventListener('submit', previewRecall);
load();
