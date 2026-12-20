import { hasStatus } from '../../public/errors.js';
// One explicit owner save at a time. Reloads retain an uncertain operation verbatim.
const KEY = 'garden-curation-pending-v1';
/** @param {{send: typeof import('./session.js').saveCuration, storage?: Storage, uuid?: () => string}} options */
export function createCuration({ send, storage, uuid = () => crypto.randomUUID() }) {
  /** @type {{workspaceId: string, generation: string, operationId: string, recordId: string, action?:string, expectedRecordRevision:number, expectedCurationRevision:number} | null} */
  let pending = null;
  let busy = false, storageError = false;
  try {
    storage ??= globalThis.sessionStorage;
    const raw = storage.getItem(KEY);
    if (raw) {
      pending = JSON.parse(raw);
      if (!pending?.operationId || !pending?.recordId) throw Error();
    }
  } catch { storageError = true; }
  const clear = () => { storage?.removeItem(KEY); pending = null; };
  async function check() {
    if (busy) throw Error('A save is already being checked.');
    const request = pending;
    if (!request) throw Error('There is no pending save.');
    busy = true;
    try {
      const receipt = await send(structuredClone(request));
      if (!receipt?.saved || ['operationId', 'recordId', 'workspaceId', 'generation'].some(k => receipt[k] !== request[k])) throw Error('Unrecognized save receipt');
      if (request.action) {
        const result = receipt.lifecycle?.items?.[0];
        if (receipt.lifecycle?.action !== request.action || receipt.lifecycle.items?.length !== 1 ||
            result?.id !== request.recordId || result.revision !== request.expectedRecordRevision ||
            result.curationRevision !== request.expectedCurationRevision + 1 ||
            result.state !== (request.action === 'archive' ? 'archived' : 'active'))
          throw Error('Unrecognized archive receipt');
      }
      clear();
      return receipt;
    } catch (error) {
      if (hasStatus(error, 400, 404, 409)) { clear(); throw error; }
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
        expectedCurationRevision: reading.curation.revision,
        ...(changes.action ? {} : { keepsake: reading.keepsake === true, eventDate: reading.eventDate?.value ?? null }),
        ...changes,
      };
      try {
        if (storageError || !storage) throw Error();
        storage.setItem(KEY, JSON.stringify(request));
      } catch { throw Error('Browser storage is unavailable. This change was not sent.'); }
      pending = request;
      return check();
    },
    check,
  };
}
