import { validDate } from './chapters.js';
import { reflection, titlePeriod } from './identity.js';
import { story } from './story.js';

// Dates the writer put in the story. They help with browsing and never become an event date by themselves.
const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const month = '(Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|June?|July?|Aug(?:ust)?|' +
  'Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)\\.?';
const year = '((?:19|20)\\d{2})(?![\\d%]|[.,-]\\d)';
const day = '(\\d{1,2})(?:st|nd|rd|th)?(\\s?[–-]\\s?\\d{1,2}(?:st|nd|rd|th)?)?';
const lead = '(?:[Ii]n|[Ss]ince|[Dd]uring|[Uu]ntil|[Ff]rom|[Ee]arly|[Ll]ate|[Mm]id-?|' +
  '[Ss]pring|[Ss]ummer|[Aa]utumn|[Ff]all|[Ww]inter)(?: of)?';
const monthNumber = name => months.indexOf(name.slice(0, 3)) + 1;

/** Each form lists year, month, day and whether the day starts a range.
 * @type {[RegExp, (match: RegExpMatchArray) => {y: string, m?: string | number, d?: string, range?: boolean}][]} */
const forms = [
  [/(?<![\w/-])((?:19|20)\d{2})-(\d{2})-(\d{2})(?![\d-])/g, ([, y, m, d]) => ({ y, m, d })],
  [new RegExp('\\b' + month + ' ' + day + ',? ' + year, 'g'), ([, m, d, to, y]) => ({ y, m: monthNumber(m), d, range: !!to })],
  [new RegExp('(?<![\\d–-])' + day + ' ' + month + ',? ' + year, 'g'), ([, d, to, m, y]) => ({ y, m: monthNumber(m), d, range: !!to })],
  [/((?:19|20)\d{2})年(\d{1,2})月(\d{1,2})[日号號]/g, ([, y, m, d]) => ({ y, m, d })],
  [new RegExp('\\b' + month + ',? ' + year, 'g'), ([, m, y]) => ({ y, m: monthNumber(m) })],
  [/((?:19|20)\d{2})年(\d{1,2})月/g, ([, y, m]) => ({ y, m })],
  [new RegExp('\\b' + lead + ' ?' + year, 'g'), ([, y]) => ({ y })],
  [/((?:19|20)\d{2})年/g, ([, y]) => ({ y })],
];

/** @param {{y: string, m?: string | number, d?: string}} parts */
function calendar({ y, m, d }) {
  if (!m) return y;
  const value = [y, m, ...(d ? [d] : [])].map(part => String(part).padStart(2, '0')).join('-');
  return validDate(d ? value : value + '-01') ? value : '';
}

// Longer forms come first, so "14 March 2024" is never also read as March 2024.
function mentions(text) {
  const found = [];
  for (const [pattern, parts] of forms) {
    for (const match of text.matchAll(pattern)) {
      const at = match.index, end = at + match[0].length;
      if (found.some(other => at < other.end && end > other.at)) continue;
      const fields = parts(match);
      found.push({ at, end, value: calendar(fields), exact: !!fields.d && !fields.range });
    }
  }
  return found.filter(entry => entry.value).sort((a, b) => a.at - b.at);
}

/** Dates in reading order, with a reported period first. A date after the last save is a plan, so it is left out.
 * One day of slack covers a writer whose calendar is ahead of UTC. */
export function storyDates(record) {
  if (record.kind !== 'memory' || reflection(record)) return [];
  const note = story(record);
  if (!note.markdown) return [];
  const saved = Date.parse(record.updatedAt ?? record.createdAt);
  const limit = Number.isFinite(saved) ? new Date(saved + 86400000).toISOString().slice(0, 10) : '9999-12-31';
  const dates = new Map();
  for (const { value, exact } of [note.when, titlePeriod(record.title), note.text].flatMap(mentions))
    if (value <= limit.slice(0, value.length) && !dates.has(value)) dates.set(value, { value, exact });
  return [...dates.values()];
}

/** Full days only. A month, a year or the start of a range is too loose for an event date. */
export const storyDays = record => storyDates(record).filter(entry => entry.exact).slice(0, 3).map(entry => entry.value);
