import { errorMessage, hasErrorCode } from './errors.js';
// Owner controls. The service remains the authority for scope and capture policy.
export function preferencesForConversation(current, id, controls) {
  if (!/^[A-Za-z0-9_.:-]{1,128}$/.test(id)) throw Error('Enter the conversation identifier configured for this connection.');
  const preferences = structuredClone(current || {personalSaving:'off',workSaving:'off',workspaces:[],conversations:{}});
  preferences.conversations = {...preferences.conversations, [id]:structuredClone(controls)};
  preferences.activeConversation = id;
  return preferences;
}

export function createPolicyWriter({storage, send, uuid = () => crypto.randomUUID()}) {
  const key = 'mother-memory-policy-pending';
  /** @type {{operationId: string} | null} */
  let pending = null;
  let blocked = false;
  try { pending = JSON.parse(storage.getItem(key) || 'null'); } catch { blocked = true; }
  const clear = () => { storage.removeItem(key); pending = null; };
  async function check() {
    if (!pending) throw Error('There is no pending policy save to check.');
    try {
      const result = await send({action:'memoryControls',request:pending});
      if (result.saved !== true || result.operationId !== pending.operationId || !Number.isSafeInteger(result.revision)) throw Error('Unconfirmed save receipt');
      clear();
      return result;
    } catch (error) {
      if (hasErrorCode(error, 'REVISION_CONFLICT', 'INVALID_INPUT', 'WORKSPACE_MISMATCH', 'FORBIDDEN', 'UNAUTHORIZED')) {
        clear();
        throw error;
      }
      throw Error('The save is uncertain. Use Check save to reconcile the same request. ' + errorMessage(error));
    }
  }
  return {
    get pending() { return pending; },
    async save(overview, change) {
      if (pending) throw Error('Use Check save before making another change.');
      if (blocked) throw Error('Pending-save storage could not be read. Restore session storage before saving.');
      const next = {...change,workspaceId:overview.workspace.id,generation:overview.workspace.generation,expectedRevision:overview.revision,operationId:uuid()};
      try { storage.setItem(key, JSON.stringify(next)); } catch { throw Error('Session storage must be available before saving memory controls.'); }
      pending = next;
      return check();
    },
    check,
  };
}

export function memoryStatusText(status, timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone, locale) {
  if (!status) return 'Memory update coverage is unavailable.';
  const date = value => {
    const instant = new Date(value);
    if (!value || Number.isNaN(instant.getTime())) return 'an unavailable date';
    return new Intl.DateTimeFormat(locale, {timeZone,dateStyle:'short',timeStyle:'short'}).format(instant);
  };
  let text = status.message || 'Memory update coverage is unknown.';
  if (status.state === 'no_matching_updates') text = 'No memory records updated since ' + date(status.filters?.updatedSince)
    + (status.filters?.updatedBefore ? ' and before ' + date(status.filters.updatedBefore) : '')
    + ' were found in the records this connection can access under these filters.';
  if (status.coverage?.details === 'partial') text += ' More pages are required to inspect all matching records.';
  if (status.coverage?.details === 'unknown') text += ' Complete review coverage has not been established.';
  return text;
}

export function mountMemoryControls(panel, {request, storage = sessionStorage}) {
  let overview, selected = '', busy = false;
  const writer = createPolicyWriter({storage,send:request});
  const field = id => panel.querySelector('#memory-' + id);
  const status = field('status');
  const inputs = [...panel.querySelectorAll('input,select,button')];
  const prefs = () => overview?.clients?.[selected] || {personalSaving:'off',workSaving:'off',workspaces:[],conversations:{}};
  const checkedDestination = (area, workspace, project) => {
    if (!area) return null;
    const target = {area};
    if (area === 'work') {
      if (!workspace.trim()) throw Error('Choose a work workspace for this destination.');
      target.workspace = workspace.trim();
      if (project.trim()) target.project = project.trim();
    }
    return target;
  };
  function enabled() {
    for (const input of inputs) input.disabled = busy || !overview || !!writer.pending;
    field('check').disabled = busy || !writer.pending;
    field('app').disabled = busy || !overview || !!writer.pending;
    if (!selected) for (const input of inputs) if (!['memory-app','memory-check'].includes(input.id)) input.disabled = true;
    field('work-saving').disabled ||= !field('work-opt-in').checked;
    field('workspaces').disabled ||= !field('work-opt-in').checked;
    for (const name of ['destination-workspace','destination-project']) field(name).disabled ||= field('destination').value !== 'work';
    for (const name of ['classify-workspace','classify-project']) field(name).disabled ||= field('classify-area').value !== 'work';
  }
  function conversation() {
    const value = prefs().conversations?.[field('conversation').value] || {useContext:'none',saveMemories:'off',workspace:null,project:null,destination:null};
    field('use').value = value.useContext;
    field('save').value = value.saveMemories;
    field('workspace').value = value.workspace || '';
    field('project').value = value.project || '';
    field('destination').value = value.destination?.area || '';
    field('destination-workspace').value = value.destination?.workspace || '';
    field('destination-project').value = value.destination?.project || '';
    enabled();
  }
  function select() {
    selected = field('app').value;
    const p = prefs();
    field('personal').value = p.personalSaving;
    field('work-opt-in').checked = p.workSaving !== 'off';
    field('work-saving').value = p.workSaving === 'off' ? 'ask' : p.workSaving;
    field('workspaces').value = (p.workspaces || []).join(', ');
    const conversations = Object.keys(p.conversations || {});
    field('conversation').value = p.activeConversation || (conversations.length === 1 ? conversations[0] : '');
    field('conversation-list').replaceChildren(...Object.keys(p.conversations || {}).map(id => {
      const option = document.createElement('option'); option.value = id; return option;
    }));
    field('setup-note').textContent = !selected ? 'Choose a connected app.' : overview.clients?.[selected]
      ? 'Your saved choices are shown below. Changes apply to this connected credential. Active conversation: ' + (p.activeConversation || (conversations.length === 1 ? conversations[0] : 'none selected')) + '.'
      : 'This app has no memory controls configured yet. Choose explicitly before saving; existing grants and records remain in place.';
    conversation();
  }
  async function reload() {
    const result = await request({action:'memoryOverview'});
    overview = result;
    const connections = result.connections || Object.keys(result.clients || {});
    field('app').replaceChildren(...['', ...connections].map(id => {
      const option = document.createElement('option'); option.value=id; option.textContent=id || 'Choose a connected app'; return option;
    }));
    field('app').value = connections.includes(selected) ? selected : '';
    select();
  }
  async function save(change) {
    busy = true; enabled(); status.textContent = 'Saving memory controls…';
    try {
      await writer.save(overview,change);
      status.textContent = 'Saved. Existing memories and the host chat history are unchanged.';
      try { await reload(); } catch (error) { status.textContent = 'Saved, but the updated preferences could not be loaded. Refresh before editing again. ' + errorMessage(error); overview = null; }
    } catch (error) { status.textContent = errorMessage(error); }
    finally { busy=false; enabled(); }
  }
  async function guarded(action) {
    try { await action(); } catch (error) { status.textContent=errorMessage(error); }
  }
  function setupPreferences(off = false) {
    const current = structuredClone(prefs());
    const work = !off && field('work-opt-in').checked;
    current.personalSaving = off ? 'off' : field('personal').value;
    current.workSaving = work ? field('work-saving').value : 'off';
    current.workspaces = [...new Set(field('workspaces').value.split(',').map(s=>s.trim()).filter(Boolean))];
    if (work && !current.workspaces.length) throw Error('Choose at least one workspace before enabling work saving.');
    return current;
  }
  field('app').addEventListener('change',select);
  field('conversation').addEventListener('change',conversation);
  for (const name of ['work-opt-in','destination','classify-area']) field(name).addEventListener('change',enabled);
  field('setup').addEventListener('submit',event=>{
    event.preventDefault(); guarded(()=>save({action:'preferences',clientId:selected,preferences:setupPreferences()}));
  });
  field('off').addEventListener('click',()=>guarded(()=>save({action:'preferences',clientId:selected,preferences:setupPreferences(true)})));
  field('conversation-form').addEventListener('submit',event=>{
    event.preventDefault(); guarded(()=>{
      const workspace = field('workspace').value.trim() || null;
      const project = field('project').value.trim() || null;
      if (project && !workspace) throw Error('Select a workspace before a project.');
      const controls = {useContext:field('use').value,saveMemories:field('save').value,workspace,project,
        destination:checkedDestination(field('destination').value,field('destination-workspace').value,field('destination-project').value)};
      return save({action:'preferences',clientId:selected,preferences:preferencesForConversation(prefs(),field('conversation').value.trim(),controls)});
    });
  });
  field('classify').addEventListener('submit',event=>{
    event.preventDefault(); guarded(()=>{
      if (!field('reviewed').checked) throw Error('Review the original wording before classifying the record.');
      const revision=Number(field('record-revision').value);
      if (!Number.isSafeInteger(revision) || revision < 1) throw Error('Enter the current record revision.');
      return save({action:'classify',id:field('record-id').value.trim(),recordRevision:revision,
        destination:checkedDestination(field('classify-area').value,field('classify-workspace').value,field('classify-project').value)});
    });
  });
  field('check').addEventListener('click',()=>guarded(async()=>{
    busy=true; enabled();
    try { await writer.check(); status.textContent='Save confirmed.'; await reload(); }
    finally {busy=false;enabled();}
  }));
  enabled();
  if (writer.pending) status.textContent='A previous save is unresolved. Use Check save before making another change.';
  return { async load() { try { await reload(); } catch (error) { status.textContent=errorMessage(error); } finally {enabled();} } };
}
