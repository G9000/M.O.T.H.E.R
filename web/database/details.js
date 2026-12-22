import { badge, button, byId, copy, date, el, graph, icon, keyLine, records, typeLabel, words } from './ui.js';

function section(parent, title) {
  const block = el('section', 'section');
  block.append(el('h3', '', title));
  parent.append(block);
  return block;
}

function dataLine(list, label, value) {
  if (value == null || value === '') return;
  const cell = el('dd');
  if (value instanceof Node) cell.append(value);
  else cell.textContent = value;
  list.append(el('dt', '', label), cell);
}

function paragraphs(parent, heading, value) {
  if (value == null || value === '' || Array.isArray(value) && !value.length) return;
  const block = section(parent, heading);
  if (Array.isArray(value)) {
    const list = el('ul');
    for (const item of value) list.append(el('li', '', typeof item === 'string' ? item : JSON.stringify(item)));
    block.append(list);
  } else {
    block.append(el('div', 'prose', typeof value === 'string' ? value : JSON.stringify(value, null, 2)));
  }
}

export function rawJson(parent, json) {
  const head = el('div', 'raw-head');
  head.append(el('span', '', 'Row value'), copy(json, 'JSON', true));
  const pre = el('pre', 'json');
  if (json.length > 120000) {
    pre.textContent = json;
  } else {
    const token = /"(?:\\.|[^"\\])*"(?=\s*:)|"(?:\\.|[^"\\])*"|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null/g;
    let start = 0;
    for (const match of json.matchAll(token)) {
      const word = match[0];
      pre.append(json.slice(start, match.index));
      start = match.index + word.length;
      const type = word.startsWith('"') ? (json[start] === ':' ? 'property' : 'string') : 'literal';
      pre.append(el('span', type, word));
    }
    pre.append(json.slice(start));
  }
  parent.append(head, pre);
}

export function heading(detail, latest) {
  const root = byId('record-heading');
  const { summary: row } = detail;
  const line = el('div', 'record-type');
  line.append(typeLabel(row.kind), badge(row.status));
  const title = el('h2', '', row.title);
  root.replaceChildren(line, title, keyLine(row.id));
  if (detail.historical) {
    const banner = el('div', 'revision-banner');
    banner.append('Revision ' + row.revision + ' of ' + detail.currentRevision, button('View latest', 'link', latest));
    root.append(banner);
  }
}

export function details({ detail, table, tab, follow, related, revision }) {
  const root = byId('body');
  root.replaceChildren();
  root.scrollTop = 0;
  if (tab === 'JSON') return rawJson(root, detail.valueJson);
  const { context, summary: row } = detail;
  const value = JSON.parse(detail.valueJson);
  const draft = value.draft || value.record || value;
  const info = el('dl', 'metadata');
  dataLine(info, 'Writer', row.actor);
  dataLine(info, 'Revision', row.revision);
  dataLine(info, 'Updated', date(row.updatedAt, true));
  if (value.createdAt) dataLine(info, 'Created', date(value.createdAt, true));
  if (value.metadata) {
    dataLine(info, 'Contributor', value.metadata.contributor);
    dataLine(info, 'Approver', value.metadata.approver);
    dataLine(info, 'Commit', value.metadata.commitSequence);
  }
  if (draft.basis && typeof draft.basis === 'string') dataLine(info, 'Basis', words(draft.basis));
  dataLine(info, 'Assigned to', context?.assignment?.assignee || value.assignee);
  dataLine(info, 'Pinned by', context?.pin?.actor);
  if (context?.archived) dataLine(info, 'Collection', 'Archived');
  if (context?.keepsake) dataLine(info, 'Keepsake', 'Yes');
  if (draft.privacy) dataLine(info, 'Stored privacy', [draft.privacy.visibility, draft.privacy.sensitivity].filter(Boolean).map(words).join(' · '));
  dataLine(info, 'Entity type', draft.entityType);
  dataLine(info, 'Predicate', draft.predicate);
  dataLine(info, 'Media type', draft.mediaType);
  root.append(info);
  paragraphs(root, 'Content', draft.content);
  paragraphs(root, 'Tags', draft.tags);
  paragraphs(root, 'Completed', draft.completed);
  paragraphs(root, 'Open questions', draft.openQuestions);
  paragraphs(root, 'Next step', draft.nextStep);
  paragraphs(root, 'Destination', draft.destination);
  paragraphs(root, 'Aliases', draft.aliases);
  paragraphs(root, 'Excerpt', draft.excerpt);
  paragraphs(root, 'Value', draft.object?.value?.value);
  if (draft.source) paragraphs(root, 'Source', draft.source.uri || draft.source);
  if (draft.validTime?.validFrom || draft.validTime?.validUntil) {
    paragraphs(root, 'Valid time', [draft.validTime.validFrom || 'Open', draft.validTime.validUntil || 'Open'].join(' – '));
  }
  if (draft.observedTime?.at) paragraphs(root, 'Observed', draft.observedTime.at);
  if (draft.sources?.length) {
    const sources = section(root, 'Sources');
    for (const source of draft.sources) {
      sources.append(el('div', 'source-label', source.label), el('div', 'source-address', source.uri));
    }
  }
  if (detail.links.length || table === records || table === graph) {
    const links = section(root, 'References');
    for (const link of detail.links) {
      const jump = button('', 'ref', () => follow(link));
      const label = el('span');
      label.append(el('small', '', link.relation), el('strong', '', link.title || link.id));
      jump.append(icon('assertion'), label, icon('right'));
      jump.disabled = !link.title;
      jump.title = link.id;
      links.append(jump);
    }
    if (detail.omittedLinks) links.append(el('p', 'muted', detail.omittedLinks + ' more references in JSON.'));
    if (!detail.links.length) links.append(el('p', 'muted', 'No outgoing references.'));
    if (!detail.historical && (table === records || table === graph)) {
      links.append(button('Find rows that reference this one', 'link inbound', related, 'open'));
    }
  }
  if (detail.currentRevision > 1 && !detail.historical && (table === records || table === graph)) {
    root.append(button('Browse revisions', 'link history-jump', () => revision(null), 'time'));
  }
}

export function historyPanel(data, detail, choose) {
  const root = byId('body');
  root.replaceChildren();
  root.scrollTop = 0;
  if (data.omittedRevisions) {
    const form = el('form', 'find-revision');
    const input = el('input');
    input.type = 'number';
    input.min = '1';
    input.max = String(data.currentRevision);
    input.required = true;
    input.placeholder = 'Revision number';
    input.setAttribute('aria-label', 'Revision number');
    const go = el('button', 'button small', 'Open');
    form.addEventListener('submit', e => { e.preventDefault(); choose(input.valueAsNumber); });
    form.append(input, go);
    root.append(el('p', 'muted', 'Showing the latest ' + data.revisions.length + ' retained revisions.'), form);
  }
  if (data.missingRevisions?.length) {
    root.append(el('p', 'warning', data.missingRevisions.length + ' revisions have no retained snapshot.'));
  }
  if (!data.revisions.length) root.append(el('p', 'muted', 'No revision snapshots are available.'));
  for (const entry of data.revisions) {
    const node = button('', 'version', () => choose(entry.revision));
    const name = el('div', 'version-title', 'Revision ' + entry.revision);
    if (entry.revision === data.currentRevision) name.append(el('span', 'latest', 'Latest'));
    node.setAttribute('aria-pressed', String(entry.revision === detail.summary.revision));
    node.append(name, el('p', '', entry.title), el('small', '', [entry.actor, date(entry.committedAt, true)].join(' · ')));
    if (entry.changed?.length) node.append(el('small', 'changes', 'Changed ' + entry.changed.join(', ')));
    root.append(node);
  }
}
