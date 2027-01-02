import { errorMessage, hasErrorCode } from './errors.js';

const permissions = {
  addTags: 'Assign and normalize tags', removeTags: 'Remove tags', mergeTags: 'Merge tags',
  classify: 'Organize by memory type', link: 'Link related memories', unlink: 'Remove links',
  consolidate: 'Consolidate exact duplicates', archiveWorking: 'Archive working memories',
  restore: 'Restore archived memories', reindex: 'Refresh local search indexes',
};
const actions = {
  create_tag: 'Create tag', edit_tags: 'Edit tags', merge_tags: 'Merge tags',
  archive: 'Archive', restore: 'Restore', consolidate: 'Consolidate duplicates',
  classify: 'Classify', link: 'Link', unlink: 'Unlink', review_batch: 'Review batch', reindex: 'Request local reindex',
};

export function gardeningWriter({storage, send, uuid = () => crypto.randomUUID()}) {
  const key = 'mother-gardening-pending-v1';
  const allowed = ['gardeningPolicy', 'undoGardening', 'review'];
  let pending;
  let busy = false;
  let blocked = false;
  try {
    pending = JSON.parse(storage.getItem(key) || 'null');
    if (pending && (!allowed.includes(pending.action) || !pending.request?.operationId)) blocked = true;
  } catch { blocked = true; }
  function clear() {
    storage.removeItem(key);
    pending = null;
  }
  async function check(workspace) {
    if (blocked || !pending || busy) throw Error('No gardening change available to check.');
    const {action, request} = pending;
    if (request.workspaceId !== workspace.id || request.generation !== workspace.generation) {
      throw Error('Check the previous change in the original Garden session.');
    }
    busy = true;
    try {
      const result = await send(pending);
      const confirmed = action === 'gardeningPolicy'
        ? result.saved === true && result.clientId === request.clientId && result.revision === request.expectedRevision + 1
        : action === 'review' ? result.proposalId === request.proposalId &&
          result.status === (request.action === 'save' ? 'saved' : 'dismissed')
        : result.gardening?.status === 'undone' && Number.isSafeInteger(result.gardening.activityId);
      if (!confirmed || result.operationId !== request.operationId || result.generation !== request.generation) {
        throw Error('Missing or mismatched receipt.');
      }
      clear();
      return result;
    } catch (error) {
      if (hasErrorCode(error, 'CONFLICT', 'REVISION_CONFLICT', 'INVALID_INPUT', 'FORBIDDEN', 'NOT_FOUND',
        'WORKSPACE_MISMATCH', 'STALE_GENERATION', 'GENERATION_MISMATCH', 'OPERATION_REUSED', 'MEMORY_SAVING_OFF', 'CONVERSATION_REQUIRED',
        'DESTINATION_REQUIRED', 'UNAUTHORIZED', 'DUPLICATE_RECORD')) {
        clear();
        throw error;
      }
      throw Error('Change unconfirmed. Use Check last change to reconcile it. ' + errorMessage(error));
    } finally {
      busy = false;
    }
  }
  return {
    get pending() { return pending; },
    check,
    async save(workspace, action, change) {
      if (blocked) throw Error('Restore session storage before changing gardening settings.');
      if (pending || busy) throw Error('Check the previous gardening change first.');
      if (!allowed.includes(action)) throw Error('Unknown gardening control.');
      const request = {...change, workspaceId:workspace.id, generation:workspace.generation, operationId:uuid()};
      const next = {action, request};
      storage.setItem(key, JSON.stringify(next));
      pending = next;
      return check(workspace);
    },
  };
}

function node(name, text = '') {
  const element = document.createElement(name);
  element.textContent = text;
  return element;
}

function policyLabel({effective, authority}) {
  if (effective.requiresOwnerSetup) return 'Paused. The connection changed. Review the grant and save a fresh policy.';
  if (authority === 'read') return 'This connection has read access only. A policy cannot grant it write or proposal access.';
  if (!effective.configured) return 'No gardening policy yet. Tags need review.' +
    (effective.legacySingleArchive ? ' This grant still permits direct single-memory archive and restore.' : '');
  if (effective.suspended) return 'Gardening paused. The saved settings are preserved.';
  if (effective.automatic) return 'Autonomous gardening is active for the selected areas and operations.';
  return effective.mode === 'supervised' ? 'Supervised gardening. You review each change.' : 'Observation only. This app can analyze memories.';
}

export function describeActivity(event) {
  const changes = [];
  const {before, after} = event;
  if (before && after) {
    const describe = (value) => {
      if (value === null || value === undefined || (Array.isArray(value) && !value.length)) return 'none';
      if (Array.isArray(value)) return value.map(item =>
        item?.alias && item?.tag ? item.alias + ' names ' + item.tag : String(item)).join(', ');
      if (value.id && Number.isSafeInteger(value.expectedRevision)) return value.id + ' (revision ' + value.expectedRevision + ')';
      return typeof value === 'object' ? JSON.stringify(value) : String(value);
    };
    for (const [key, name] of Object.entries({
      revision:'Record revision', curationRevision:'Curation revision', tags:'Tags', tagAliases:'Tag aliases',
      space:'Memory type', related:'Links', archived:'Archived', archiveReason:'Archive reason', primary:'Consolidated into',
    })) {
      if (JSON.stringify(before[key]) !== JSON.stringify(after[key])) {
        changes.push([name, describe(before[key]) + ' → ' + describe(after[key])]);
      }
    }
  }
  return changes;
}

function activityRow(event, undo, inspect) {
  const row = node('article');
  const details = node('details');
  const summary = node('summary');
  const status = event.proposalStatus || event.status;
  const label = (event.undoOf ? 'Undo · ' : '') + (actions[event.action] || event.action);
  summary.append(node('strong', label + ' · ' + (event.title || event.recordId)));
  summary.append(node('span', [event.actor, new Date(event.at).toLocaleString(), status.replaceAll('_', ' ')].join(' · ')));
  const fields = node('dl');
  const field = (key, value) => fields.append(node('dt', key), node('dd', value));
  if (event.reason) field('Reason', event.reason.replaceAll('_', ' '));
  for (const [name, change] of describeActivity(event)) field(name, change);
  field('Activity', '#' + event.activityId + ' · policy revision ' + event.policyRevision);
  if (event.undoOf) field('Original activity', '#' + event.undoOf);
  field('Memory', event.recordId);
  if (event.relatedId) field('Related memory', event.relatedId);
  field('Operation', event.operationId);
  if (event.proposalId) field('Review', event.proposalId);
  details.append(summary, fields);
  if (event.proposalId && ['pending', 'pending_review'].includes(status)) {
    const button = node('button', 'Inspect exception');
    button.type = 'button';
    button.addEventListener('click', () => inspect(event, button));
    details.append(button);
  }
  if (!event.canUndo && event.status === 'committed') {
    details.append(node('p', event.action === 'reindex' ? 'This request is no longer available to cancel.' :
      'This version is no longer current. Undo would overwrite later changes.'));
  }
  row.append(details);
  if (event.canUndo) {
    const button = node('button', 'Undo');
    button.type = 'button';
    button.setAttribute('aria-label', 'Undo activity ' + event.activityId);
    button.addEventListener('click', () => undo(event));
    row.append(button);
  }
  return row;
}

export function mountGardening(root, request, review) {
  const get = id => root.querySelector('#' + id);
  const app = get('gardener');
  const mode = get('gardening-mode');
  const form = get('gardening-form');
  const pause = get('gardening-pause');
  const save = get('gardening-save');
  const check = get('gardening-check');
  const log = get('gardening-log');
  const message = get('gardening-message');
  const historyMessage = get('gardening-history-message');
  const older = get('gardening-older');
  const state = get('gardening-state');
  const writer = gardeningWriter({storage:sessionStorage,
    send:payload => payload.action === 'review' ? review(payload) : request(payload)});
  let overview;
  let current;
  let busy = false;
  let loading = false;
  const boxes = Object.entries(permissions).map(([value, name]) => {
    const label = node('label');
    const box = node('input');
    Object.assign(box, {type:'checkbox', value});
    label.append(box, name);
    get('gardening-options').append(label);
    return box;
  });
  function update() {
    const locked = busy || loading || !!writer.pending;
    app.disabled = locked || !overview?.agents.length;
    older.disabled = loading || busy;
    check.hidden = !writer.pending;
    check.disabled = busy || loading || !overview;
    for (const button of log.querySelectorAll('button')) button.disabled = locked;
    form.hidden = !current;
    if (!current) return;
    const observation = mode.value === 'observation';
    const automatic = mode.value === 'autonomous';
    const ineligible = automatic && !current.effective.eligible;
    mode.disabled = locked;
    get('gardening-areas').disabled = locked;
    get('gardening-permissions').hidden = !automatic;
    get('gardening-permissions').disabled = locked;
    get('gardening-help').textContent = ineligible
      ? 'This connection needs full read access and memory:curate or memory:write before you can enable autonomy.'
      : observation || current.authority === 'read' ? 'The app can analyze memories in the selected areas. Changes are blocked.'
      : automatic ? 'Only checked operations can run automatically. Conversation settings may still require review.'
      : 'The app can submit changes in the areas below for your review.';
    pause.hidden = !current.effective.configured || current.effective.requiresOwnerSetup ||
      (current.policy.mode === 'observation' && !current.policy.suspended);
    pause.disabled = locked;
    pause.textContent = current.policy.suspended ? 'Resume saved policy' : 'Pause gardening';
    save.disabled = locked || ineligible;
    save.textContent = current.policy.suspended ? 'Save while paused' : 'Save policy';
  }
  function select() {
    current = overview.agents.find(agent => agent.clientId === app.value);
    state.textContent = current ? policyLabel(current) : overview.agents.length ? 'Select an app to inspect its policy.' : 'No connected apps with read access.';
    state.className = current?.effective.automatic ? 'mode-auto' : 'mode-manual';
    if (current) {
      const policy = current.policy;
      mode.value = current.effective.mode;
      get('gardening-personal').checked = policy.personal;
      get('gardening-unclassified').checked = policy.unclassified;
      get('gardening-workspaces').value = policy.workspaces.join('\n');
      for (const box of boxes) box.checked = policy.operations.includes(box.value);
    }
    update();
  }
  async function load(more = false) {
    if (loading) return;
    loading = true;
    update();
    try {
      const page = await request(more ? {action:'gardeningOverview',before:overview.nextBefore} : {action:'gardeningOverview'});
      if (more) {
        if (page.workspace.generation !== overview.workspace.generation || page.workspace.id !== overview.workspace.id) {
          throw Error('The Garden changed. Refresh before loading older activity.');
        }
        overview.nextBefore = page.nextBefore;
      } else {
        const previous = app.value;
        overview = page;
        app.replaceChildren(new Option('Choose a connected app', ''), ...page.agents.map(agent => {
          const identity = agent.subject && agent.subject !== agent.clientId ? agent.clientId + ' · ' + agent.subject : agent.clientId;
          return new Option(agent.authority ? identity + ' (' + agent.authority + ')' : identity, agent.clientId);
        }));
        app.value = page.agents.some(agent => agent.clientId === previous) ? previous : page.agents.length === 1 ? page.agents[0].clientId : '';
        select();
        log.replaceChildren();
        if (!page.activity.length) log.append(node('p', 'No gardening activity recorded yet.'));
      }
      for (const event of page.activity) log.append(activityRow(event, undo, inspect));
      older.hidden = !page.nextBefore;
      if (writer.pending) message.textContent = 'A previous change needs checking. Use Check last change to reconcile it.';
    } catch (error) {
      (more ? historyMessage : message).textContent = errorMessage(error);
    } finally {
      loading = false;
      update();
    }
  }
  async function submit(action, change) {
    if (busy || loading) return;
    busy = true;
    update();
    const output = (action || writer.pending?.action) === 'gardeningPolicy' ? message : historyMessage;
    if (!action && output !== message) message.textContent = '';
    output.textContent = 'Checking the change…';
    try {
      const result = action ? await writer.save(overview.workspace, action, change) : await writer.check(overview.workspace);
      output.textContent = result.saved ? 'Policy saved for ' + result.clientId + '.' :
        result.proposalId ? 'Exception ' + result.status + '.' : 'Change undone. The original receipt is preserved.';
      await load();
    } catch (error) {
      output.textContent = errorMessage(error);
      if (hasErrorCode(error, 'CONFLICT', 'REVISION_CONFLICT')) await load();
    } finally {
      busy = false;
      update();
    }
  }
  function undo(event) {
    if (confirm('Undo ' + (actions[event.action] || event.action) + ' on “' + (event.title || event.recordId) + '”?')) {
      return submit('undoGardening', {activityId:event.activityId});
    }
  }
  async function inspect(event, button) {
    if (busy || loading || writer.pending) return;
    button.disabled = true;
    try {
      const proposal = await request({action:'gardeningException', activityId:event.activityId});
      if (proposal.id !== event.proposalId || proposal.actor !== event.actor ||
        proposal.workspaceId !== overview.workspace.id || proposal.status !== 'pending') {
        throw Error('The exception changed. Refresh activity before reviewing.');
      }
      const panel = node('div');
      panel.className = 'gardening-review';
      const records = proposal.currentRecords || [proposal.currentRecord].filter(Boolean);
      for (const record of records) {
        const evidence = node('blockquote');
        evidence.append(node('strong', record.title), node('small', record.id + ' · revision ' +
          record.revision + ' · ' + record.actor), node('p', record.content));
        for (const source of record.sources ?? []) evidence.append(node('p', source.label + ' · ' + source.uri));
        panel.append(evidence);
      }
      const changes = node('dl');
      if (proposal.lifecycle) {
        for (const item of proposal.lifecycle.items) {
          const peer = item.relatedTo || item.consolidatedInto;
          changes.append(node('dt', actions[event.action] || proposal.lifecycle.action),
            node('dd', [item.id, item.space, item.reason, peer?.id].filter(Boolean).join(' · ')));
        }
      } else {
        for (const [field, value] of describeActivity({before:proposal.before, after:proposal.record})) {
          if (field === 'Tags' || field === 'Tag aliases') changes.append(node('dt', field), node('dd', value));
        }
      }
      panel.append(node('h3', 'Proposed change'), changes);
      const decisions = node('div');
      decisions.className = 'actions';
      const decide = (action, label) => {
        const control = node('button', label);
        control.type = 'button';
        control.addEventListener('click', () => submit('review',
          {proposalId:proposal.id, expectedRevision:proposal.revision, action}));
        decisions.append(control);
      };
      if (proposal.conflict || proposal.generation !== overview.workspace.generation || !records.length || !changes.childElementCount) {
        panel.append(node('p', 'This proposal is stale or incomplete. You can dismiss it and request a fresh assessment.'));
      } else {
        decide('save', 'Approve change');
      }
      decide('dismiss', 'Dismiss');
      panel.append(decisions);
      button.replaceWith(panel);
      update();
    } catch (error) {
      historyMessage.textContent = errorMessage(error);
      button.disabled = false;
    }
  }
  function setPolicy(policy) {
    return submit('gardeningPolicy', {...policy, clientId:current.clientId, grantVersion:current.grantVersion,
      expectedRevision:current.effective.revision});
  }
  app.addEventListener('change', () => { message.textContent = ''; select(); });
  mode.addEventListener('change', update);
  form.addEventListener('submit', event => {
    event.preventDefault();
    if (!current || save.disabled) return;
    const personal = get('gardening-personal').checked;
    const unclassified = get('gardening-unclassified').checked;
    const workspaces = [...new Set(get('gardening-workspaces').value.split('\n').map(name => name.trim()).filter(Boolean))];
    const operations = boxes.filter(box => box.checked).map(box => box.value);
    if (!personal && !unclassified && !workspaces.length) {
      message.textContent = 'Choose an area or add a work workspace.';
    } else if (mode.value === 'autonomous' && !operations.length) {
      message.textContent = 'Choose at least one operation to run automatically.';
    } else {
      setPolicy({mode:mode.value, suspended:current.policy.suspended, operations, personal, unclassified, workspaces});
    }
  });
  pause.addEventListener('click', () => setPolicy({...current.policy, suspended:!current.policy.suspended}));
  check.addEventListener('click', () => submit(null, null));
  older.addEventListener('click', () => load(true));
  return {load:() => busy ? undefined : load()};
}
