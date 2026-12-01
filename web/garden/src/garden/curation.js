// One explicit owner save at a time. Reloads retain an uncertain operation verbatim.
const KEY = 'garden-curation-pending-v1';
export function createCuration({ send, storage, uuid = () => crypto.randomUUID() } = {}) {
  let pending = null, busy = false, storageError = false;
  try {
    storage ??= globalThis.sessionStorage;
    const raw = storage.getItem(KEY);
    if (raw) {
      pending = JSON.parse(raw);
      if (!pending?.operationId || !pending?.recordId) throw Error();
    }
  } catch { storageError = true; }
  const clear = () => { storage.removeItem(KEY); pending = null; };
  async function check() {
    if (busy) throw Error('A save is already being checked.');
    if (!pending) throw Error('There is no pending save.');
    busy = true;
    try {
      const receipt = await send(structuredClone(pending));
      if (!receipt?.saved || ['operationId', 'recordId', 'workspaceId', 'generation'].some(k => receipt[k] !== pending[k])) throw Error('Unrecognized save receipt');
      clear();
      return receipt;
    } catch (error) {
      if ([400, 404, 409].includes(error.status)) { clear(); throw error; }
      throw Error('Save outcome is uncertain. Check this save before editing again.');
    } finally { busy = false; }
  }
  return {
    get pending() { return pending; },
    get busy() { return busy; },
    async save(reading, changes) {
      if (!reading.curation?.editable) throw Error('Open the live owner Garden to curate.');
      if (pending || busy) throw Error('Check the pending save before editing again.');
      const request = {
        workspaceId: reading.curation.workspaceId, generation: reading.curation.generation,
        operationId: uuid(), recordId: reading.recordId, expectedRecordRevision: reading.revision,
        expectedCurationRevision: reading.curation.revision, keepsake: reading.keepsake === true,
        eventDate: reading.eventDate?.value ?? null, ...changes,
      };
      try {
        if (storageError) throw Error();
        storage.setItem(KEY, JSON.stringify(request));
      } catch { throw Error('Browser storage is unavailable. This change was not sent.'); }
      pending = request;
      return check();
    },
    check,
  };
}
