const visibility = {private:'Private', shared:'Shared', public:'Public'};
const sensitivity = {sensitive:'Sensitive', non_sensitive:'Non-sensitive', unclassified:'Unclassified'};
const warning = /^Privacy: PRIVATE, SENSITIVE\.?[ \t]*(?:\r?\n|$)/i;

function privacyOf(record) {
  const text = record.text ?? record.content ?? '';
  const legacy = warning.test(text) || text.startsWith('HIGHLY PRIVATE, RETROSPECTIVE ASSISTANT REFLECTION, WRITTEN ');
  const value = record.privacy;
  return {
    visibility: Object.hasOwn(visibility, value?.visibility) ? value.visibility : 'private',
    sensitivity: Object.hasOwn(sensitivity, value?.sensitivity) ? value.sensitivity : legacy ? 'sensitive' : 'unclassified',
  };
}

export function matchesPrivacy(record, filter) {
  if (!filter) return true;
  if (record.kind !== 'memory' && !record.privacy && !record.relation) return false;
  const value = privacyOf(record);
  return (!filter.visibility || value.visibility === filter.visibility) &&
    (!filter.sensitivity || value.sensitivity === filter.sensitivity);
}

export function privacyPills(record) {
  const value = privacyOf(record);
  return '<span class="rprivacy"><span>' + (record.privacyDefault ? 'Private (default)' : visibility[value.visibility]) +
    '</span><span class="' + value.sensitivity + '">' + sensitivity[value.sensitivity] + '</span></span>';
}

export function narrative(record) {
  const value = privacyOf(record);
  if (value.visibility !== 'private' || value.sensitivity !== 'sensitive') return record;
  const content = (record.content ?? '').replace(warning,'').trimStart();
  return content && warning.test(record.content) ? {...record,content} : record;
}

export function privacyFields(r, disabled = '') {
  const value = privacyOf(r);
  const options = (labels, selected) => Object.entries(labels).map(([key,label]) =>
    '<option value="' + key + '"' + (key === selected ? ' selected' : '') + '>' + label + '</option>').join('');
  return '<label>Visibility<select data-visibility ' + disabled + '>' + options(visibility,value.visibility) +
    '</select></label><label>Sensitivity<select data-sensitivity ' + disabled + '>' + options(sensitivity,value.sensitivity) +
    '</select></label>';
}
