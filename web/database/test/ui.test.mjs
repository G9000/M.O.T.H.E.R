import assert from 'node:assert/strict';
import test from 'node:test';
import { displayKey, filterChoices, inventoryPage } from '../ui.js';

test('index keys keep integer precision and literal strings', () => {
  const tuple = '[[9223372036854775807,4294967295],"example",0]';
  assert.equal(displayKey(tuple), tuple);
  assert.equal(displayKey(JSON.stringify('data "with" ☂')), 'data "with" ☂');
});

test('filter menus use distinct fields and preserve active filters across refreshes', () => {
  const page = { actors: ['demo', ''], statuses: ['doing', 'todo'] };
  assert.deepEqual(filterChoices(page, 'status', ''), ['doing', 'todo']);
  assert.deepEqual(filterChoices(page, 'actor', 'demo'), ['demo']);
  assert.deepEqual(filterChoices(page, 'status', 'blocked'), ['doing', 'todo', 'blocked']);
  assert.deepEqual(page.statuses, ['doing', 'todo']);
  assert.deepEqual(filterChoices({}, 'actor', ''), []);
});

test('storage tables sort by inspection level and clamp stale offsets', () => {
  const catalog = { tables: [
    { name: 'garden_principals', rows: 2, browse: false, entries: false },
    { name: 'garden_history', rows: 7, browse: false, entries: true },
    { name: 'garden_current', rows: 3, browse: true, entries: true },
  ] };
  const query = { search: '', limit: 2, offset: 0, sort: 'access', descending: false };
  const page = inventoryPage(catalog, query);
  assert.equal(page.total, 3);
  assert.deepEqual(page.rows.map(t => t.name), ['garden_current', 'garden_history']);
  const match = inventoryPage(catalog, { ...query, search: 'PRINCIPALS', offset: 2 });
  assert.equal(match.offset, 0);
  assert.equal(match.total, 1);
  assert.equal(match.rows[0].entries, false);
  const sorted = inventoryPage(catalog, { ...query, sort: 'rows', descending: true });
  assert.deepEqual(sorted.rows.map(t => t.rows), [7, 3]);
  assert.equal(catalog.tables[0].name, 'garden_principals');
});
