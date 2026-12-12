// An optional, local comparison of files selected by the owner. It does not
// deserialize records, authorize a restore, or replace GardenStore::verify_backup.
const MiB = 1024 * 1024;
const integer = value => Number.isSafeInteger(value) && value >= 0;
const fields = (object, keys) => object && typeof object === 'object' && !Array.isArray(object) &&
  Object.keys(object).length === keys.length && keys.every(key => Object.hasOwn(object, key));

function identity(value, workspaceId, generation) {
  if (!workspaceId || !generation) throw Error('This view has no Garden identity to compare.');
  if (value?.workspaceId !== workspaceId || value?.generation !== generation)
    throw Error('The workspace or generation differs from this Garden.');
}

function parse(text) {
  try {return JSON.parse(text);}
  catch {throw Error('Expected a complete JSON document.');}
}

export function compareBackup(text, workspaceId, generation) {
  if (text.length > 2048) throw Error('Paste only the short verification report.');
  const report = parse(text);
  if (!fields(report, ['workspaceId', 'generation', 'chunks', 'rows', 'bytes']) ||
      ![report.rows, report.chunks, report.bytes].every(n => integer(n) && n > 0))
    throw Error('Expected a Garden verification report with positive counts.');
  identity(report, workspaceId, generation);
  return {rows: report.rows, chunks: report.chunks, bytes: report.bytes};
}

function inventory(files) {
  if (files.length < 2 || files.length > 4097) throw Error('Choose one bundle folder with 1 to 4,096 chunks.');
  const result = new Map();
  let folder;
  for (const file of files) {
    const path = file.webkitRelativePath?.split('/') ?? [];
    folder ??= path[0];
    if (!folder || path.length !== 2 || folder !== path[0] || path[1] !== file.name ||
        result.has(file.name) || !/^(manifest\.json|chunk-\d{8}\.jsonl)$/.test(file.name))
      throw Error('The selected folder contains nested, unlisted, or duplicate files.');
    result.set(file.name, file);
  }
  const manifest = result.get('manifest.json');
  if (!manifest || manifest.size > 16 * MiB) throw Error('Missing or oversized manifest.');
  return result;
}

function validateManifest(m, files) {
  if (!fields(m, ['format', 'requiredExtensions', 'workspaceId', 'generation', 'sections', 'chunks']) ||
      m.format !== 1 || !fields(m.requiredExtensions, ['mother:full-garden']) ||
      m.requiredExtensions['mother:full-garden'] !== 1 || !m.sections?.garden_metadata ||
      !Array.isArray(m.chunks) || m.chunks.length !== files.size - 1)
    throw Error('The manifest is unsupported or does not match the selected files.');
  const remaining = new Map(Object.entries(m.sections));
  let rows = 0, bytes = 0;
  for (const [index, chunk] of m.chunks.entries()) {
    if (!fields(chunk, ['file', 'sizeBytes', 'rows', 'sha256', 'section']) ||
        chunk.file !== 'chunk-' + String(index).padStart(8, '0') + '.jsonl' ||
        !integer(chunk.sizeBytes) || !chunk.sizeBytes || chunk.sizeBytes > 8 * MiB ||
        files.get(chunk.file)?.size !== chunk.sizeBytes ||
        !integer(chunk.rows) || !chunk.rows || chunk.rows > chunk.sizeBytes ||
        typeof chunk.sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(chunk.sha256) ||
        !integer(remaining.get(chunk.section)))
      throw Error('A chunk is missing, oversized or inconsistent with the manifest.');
    remaining.set(chunk.section, remaining.get(chunk.section) - chunk.rows);
    bytes += chunk.sizeBytes;
    rows += chunk.rows;
  }
  if ([...remaining.values()].some(n => n !== 0)) throw Error('Section counts differ from the chunk list.');
  if (bytes > 2048 * MiB) throw Error('Use the native verifier for a bundle larger than 2 GiB.');
  return {rows, chunks: m.chunks.length, bytes};
}

export async function inspectBundle(selection, workspaceId, generation, cancelled = () => false, progress = () => {}) {
  const check = () => {if (cancelled()) throw Error('Check cancelled.');};
  check();
  const files = inventory(selection);
  const manifest = parse(await files.get('manifest.json').text());
  check();
  identity(manifest, workspaceId, generation);
  const counts = validateManifest(manifest, files);
  for (const [index, chunk] of manifest.chunks.entries()) {
    check();
    const bytes = new Uint8Array(await files.get(chunk.file).arrayBuffer());
    check();
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes));
    check();
    const hex = [...digest].map(value => value.toString(16).padStart(2, '0')).join('');
    if (hex !== chunk.sha256) throw Error('The SHA-256 digest differs for ' + chunk.file + '.');
    let rows = 0, start = 0;
    for (let end = bytes.indexOf(10); end !== -1; end = bytes.indexOf(10, start)) {
      if (end === start || end - start + 1 > 4 * MiB) throw Error('An empty or oversized row was found.');
      start = end + 1;
      rows++;
    }
    if (rows !== chunk.rows || start !== bytes.length) throw Error('The row count differs for ' + chunk.file + '.');
    progress(index + 1, counts.chunks);
  }
  return counts;
}
