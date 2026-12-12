// The page's one conversation with the local server that served it: a session traded for the launch link, then
// reads for the snapshot, media and records, plus explicit owner curation on this same origin.
/**
 * The link from the terminal carries a single-use token after the "#". It is traded once for this tab's session
 * and taken out of the address bar; a reload uses the session again.
 */
let session = null;
export async function loadSnapshot() {
  try {
    const launch = location.hash.slice(1);
    try {
      session = sessionStorage.getItem('garden-session');
    } catch {
      // storage may be blocked: this page still has the session it is about to be given
    }
    if (launch) {
      history.replaceState(null, '', location.pathname + location.search);
      const res = await fetch('./api/session', { method: 'POST', headers: { Authorization: `Bearer ${launch}` } });
      if (res.ok) {
        session = (await res.json()).session;
        try {
          sessionStorage.setItem('garden-session', session);
        } catch {
          // as above
        }
      }
    }
    return await fetchSnapshot();
  } catch {
    return null;
  }
}

/** One record's full reading (its whole text, provenance and links), or null when it cannot be had. */
export async function fetchReading(id, media) {
  if (!session) return null;
  const res = await fetch(`./api/garden/records/${encodeURIComponent(id)}`, { headers: { Authorization: `Bearer ${session}` } });
  if (!res.ok) return null;
  const reading = await res.json();
  const listing = media ?? await attachmentListing();
  reading.attachments = (listing.images ?? []).flatMap(item =>
    (item.memoryLinks ?? []).filter(link => link.memoryId === id).map(link => ({
      sha256: item.sha256, originalSha256: item.originalSha256, mediaType: item.mediaType,
      variant: item.variant, link, acquisition: item.acquisitions?.find(a => a.id === link.acquisitionId),
    })));
  reading.mediaWithheld = (listing.unavailableMemories ?? []).includes(id);
  return reading;
}

export async function attachmentListing() {
  if (!session) return {};
  try {
    const res = await fetch('./api/media', { headers: { Authorization: `Bearer ${session}` } });
    return res.ok ? await res.json() : {};
  } catch { return {}; }
}

export async function attachmentBlob(sha) {
  if (!session || !/^[0-9a-f]{64}$/.test(sha)) return null;
  const res = await fetch(`./api/media/${sha}`, { headers: { Authorization: `Bearer ${session}` } });
  return res.ok ? res.blob() : null;
}

export async function fetchSnapshot(since) {
  if (!session) return null;
  const path = since ? `./api/garden?since=${encodeURIComponent(since)}` : './api/garden';
  const res = await fetch(path, { headers: { Authorization: `Bearer ${session}` } });
  return res.ok ? res.json() : null;
}

// Keep private search text out of URLs, history and referrers.
export async function searchGarden({clue, tags, area, includeKeepsakes, offset, limit, actor, kind, basis, order}, signal) {
  if (!session) throw Error('Reopen the live Garden to search.');
  const res = await fetch('./api/garden/search', {
    method: 'POST', signal,
    headers: {Authorization: 'Bearer ' + session, 'Content-Type':'application/json'},
    body: JSON.stringify({clue,tags:tags?.length ? tags : undefined,area,includeKeepsakes,offset,limit,actor:actor || undefined,kind:kind || undefined,basis:basis || undefined,order}),
  });
  if (!res.ok) throw Error(res.status === 400 ? 'Use a shorter clue or check the filters.' :
    'Full search is unavailable. Check the connection to the running owner.');
  return res.json();
}

/** Questions and cursor positions stay inside the authenticated request body. */
export async function queryGarden(args, signal) {
  if (!session) throw Error('Reopen the live Garden to ask a question.');
  const res = await fetch('./api/garden/query', {
    method: 'POST', signal, redirect: 'error', mode: 'same-origin',
    headers: {Authorization: 'Bearer ' + session, 'Content-Type':'application/json'},
    body: JSON.stringify(args),
  });
  if (!res.ok) {
    if (res.status === 409) throw Error('The Garden changed. Search again for the latest results.');
    if (res.status === 400) throw Error('Check your question and filters, then try again.');
    if (res.status === 401 || res.status === 403) throw Error('This session expired. Open a fresh Garden link.');
    throw Error('Could not reach the query engine. Reopen the live Garden and try again.');
  }
  return res.json();
}

/** Explicit owner curation; no automatic retry after an uncertain outcome. */
export async function saveCuration(request) {
  if (!session) throw Error('Open the live owner Garden first.');
  const res = await fetch('./api/garden/curation', {
    method: 'POST', headers: { Authorization: `Bearer ${session}`, 'Content-Type': 'application/json' },
    body: JSON.stringify(request),
  });
  const value = await res.json();
  if (!res.ok) throw Object.assign(Error(value.message || 'Curation was refused.'), { status: res.status, code: value.code });
  return value;
}

/** The attached photos, recordings and videos of the same snapshot, each with its bytes: [{ item, blob }]. */
export async function loadMedia() {
  if (!session) return [];
  try {
    const auth = { headers: { Authorization: `Bearer ${session}` } };
    const res = await fetch('./api/media', auth);
    if (!res.ok) return [];
    const { images = [] } = await res.json();
    const out = await Promise.all(
      images.map(async (item) => {
        const r = await fetch(`./api/media/${item.sha256}`, auth).catch(() => null);
        return r?.ok ? { item, blob: await r.blob() } : null;
      }),
    );
    return out.filter(Boolean);
  } catch {
    return [];
  }
}
