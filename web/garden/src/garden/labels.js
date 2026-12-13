export function accountLabels(record) {
  const labels = new Set();
  const content = record.content?.trim() ?? '';
  if (record.basis === 'model_inference' || content.startsWith('{')) return labels;
  const lines = content.split(/\r?\n/);
  if (record.truncated) lines.pop();
  for (const line of lines) {
    const label = line.trim().match(/^(Person|Place|Subject|Topic)\s*:\s*(.{1,80})$/i);
    if (label) labels.add(label[1].toLowerCase() + ' · ' + label[2]);
  }
  return labels;
}
