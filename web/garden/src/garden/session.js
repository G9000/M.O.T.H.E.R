/** @type {string | null} */
let session = null;

function forgetSession() {
  session = null;
  try { sessionStorage.removeItem('garden-session'); } catch {}
}

function sessionExpired(message = 'This session expired. Open a fresh Garden link.') {
  return Object.assign(Error(message), {code:'SESSION_EXPIRED'});
}

function currentSession(res, token) {
  if (session !== token) return false;
  if (res.status !== 401 && res.status !== 403) return true;
  forgetSession();
  return false;
}

async function readResponse(res, token) {
  const data = await res.json();
  if (session !== token) throw sessionExpired();
  return data;
}

async function ownerRead(path, token) {
  if (!token || session !== token) return null;
  const res = await fetch(path, {mode:'same-origin',redirect:'error',headers:{Authorization:'Bearer ' + token}});
  return currentSession(res, token) ? res : null;
}

function reopenOnLaunch() {
  if (location.hash) location.reload();
}

export async function loadSnapshot() {
  if (typeof window !== 'undefined') window.addEventListener('hashchange', reopenOnLaunch);
  session = null;
  try {
    const launch = location.hash.slice(1);
    if (launch) {
      forgetSession();
      history.replaceState(null, '', location.pathname + location.search);
      const res = await fetch('./api/session', { method: 'POST', redirect: 'error', mode: 'same-origin',
        headers: { Authorization: `Bearer ${launch}` } });
      if (!res.ok) return null;
      const token = (await res.json()).session;
      if (typeof token !== 'string' || !token.trim()) return null;
      session = token;
      try { sessionStorage.setItem('garden-session', token); } catch {}
    } else {
      session = sessionStorage.getItem('garden-session');
    }
    return await fetchSnapshot();
  } catch {
    return null;
  }
}

/** A live record can leave the selection. A missing offline reading still has a snapshot preview. */
export async function fetchReading(id, media, live = false) {
  const token = session;
  const res = await ownerRead(`./api/garden/records/${encodeURIComponent(id)}?memoryView=memories`, token);
  if (!res) return live ? {expired:true} : null;
  if (live && res.status === 404) return {filtered:true};
  if (!res.ok) return null;
  const reading = await res.json();
  if (session !== token) return live ? {expired:true} : null;
  const listing = media ?? await attachmentListing();
  if (session !== token) return live ? {expired:true} : null;
  reading.attachments = (listing.images ?? []).flatMap(item =>
    (item.memoryLinks ?? []).filter(link => link.memoryId === id).map(link => ({
      sha256: item.sha256, originalSha256: item.originalSha256, mediaType: item.mediaType,
      variant: item.variant, link, acquisition: item.acquisitions?.find(a => a.id === link.acquisitionId),
    })));
  reading.mediaWithheld = (listing.unavailableMemories ?? []).includes(id);
  return reading;
}

export async function attachmentListing() {
  const token = session;
  try {
    const res = await ownerRead('./api/media', token);
    return res?.ok ? await readResponse(res, token) : {};
  } catch { return {}; }
}

export async function attachmentBlob(sha) {
  if (!session || !/^[0-9a-f]{64}$/.test(sha)) return null;
  const token = session;
  const res = await ownerRead(`./api/media/${sha}`, token);
  const blob = res?.ok ? await res.blob() : null;
  return session === token ? blob : null;
}

export async function fetchSnapshot(since) {
  if (!session) return null;
  const token = session;
  const query = new URLSearchParams({ memoryView: 'memories' });
  if (since) query.set('since',since);
  const res = await ownerRead('./api/garden?' + query, token);
  if (!res?.ok) return null;
  const next = await res.json();
  return session === token && (next.unchanged || next.memoryView === 'memories') ? next : null;
}

// Keep private search text out of URLs, history and referrers.
export async function searchGarden({clue, tags, area, privacy, includeKeepsakes, offset, limit, actor, kind, basis, order, collection}, signal) {
  if (!session) throw sessionExpired('Reopen the live Garden to search.');
  const token = session;
  const res = await postQuery('./api/garden/search', {
    clue,tags:tags?.length ? tags : undefined,area,memoryView:'memories',privacy,includeKeepsakes,offset,limit,
    actor:actor || undefined,kind:kind || undefined,basis:basis || undefined,order,collection,
  }, signal);
  if (!currentSession(res, token)) throw sessionExpired();
  if (!res.ok) throw Error(res.status === 400 ? 'Use a shorter clue or check the filters.' :
    'Full search is unavailable. Check the connection to the running owner.');
  return readResponse(res, token);
}

function postQuery(path, args, signal) {
  return fetch(path, {
    method: 'POST', signal, redirect: 'error', mode: 'same-origin',
    // With the page's no-referrer policy Firefox sends Origin: null. Send only the origin to this owner.
    referrerPolicy: 'strict-origin',
    headers: {Authorization: 'Bearer ' + session, 'Content-Type':'application/json'},
    body: JSON.stringify(args),
  });
}

/** Questions and cursor positions stay inside the authenticated request body. */
export async function queryGarden(args, signal) {
  if (!session) throw sessionExpired('Reopen the live Garden to ask a question.');
  const token = session;
  const unavailable = () => Object.assign(Error('The Garden could not respond. Check the connection and try again.'),
    {code:'QUERY_UNAVAILABLE'});
  const res = await postQuery('./api/garden/query', args, signal).catch(error => {
    if (signal?.aborted) throw error;
    if (session !== token) throw sessionExpired();
    throw unavailable();
  });
  if (!currentSession(res, token)) throw sessionExpired();
  if (!res.ok) {
    if (res.status >= 500) throw unavailable();
    if (res.status === 409) throw Error('The Garden changed. Search again for the latest results.');
    if (res.status === 400) throw Error('Check your question and filters, then try again.');
    throw Error('Could not reach the query engine. Reopen the live Garden and try again.');
  }
  return readResponse(res, token);
}

export async function readToday(args, signal) {
  if (!session) throw sessionExpired('Open a fresh Garden link to see Today.');
  const token = session;
  const res = await postQuery('./api/garden/today', args, signal);
  if (!currentSession(res, token)) throw sessionExpired();
  if (res.status === 400) throw Error('Check the topic and filters, then try again.');
  if (!res.ok) throw Error('Today could not reach the Garden. Try again in a moment.');
  return readResponse(res, token);
}

/** Explicit owner curation; no automatic retry after an uncertain outcome. */
export async function saveCuration(request) {
  if (!session) throw Error('Open the live owner Garden first.');
  const res = await postQuery('./api/garden/curation', request);
  const value = await res.json();
  if (!res.ok) throw Object.assign(Error(value.message || 'Curation was refused.'), { status: res.status, code: value.code });
  return value;
}

/** The attached photos, recordings and videos of the same snapshot, each with its bytes: [{ item, blob }]. */
export async function loadMedia() {
  if (!session) return [];
  const token = session;
  try {
    const { images = [] } = await attachmentListing();
    if (session !== token) return [];
    const out = await Promise.all(
      images.map(async (item) => {
        const blob = await attachmentBlob(item.sha256).catch(() => null);
        return blob ? { item, blob } : null;
      }),
    );
    return session === token ? out.filter(Boolean) : [];
  } catch {
    return [];
  }
}
