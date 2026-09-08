import assert from 'node:assert/strict';
import fs from 'node:fs';

const fixture = JSON.parse(fs.readFileSync(new URL('./operations-fixture-manifest.json', import.meta.url), 'utf8'));
assert.equal(fixture.schema_version, 1);
assert.equal(fixture.provenance.kind, 'synthetic protocol manifest');
assert.match(fixture.provenance.source_commit, /^[0-9a-f]{40}$/);
assert.ok(Array.isArray(fixture.provenance.source_paths) && fixture.provenance.source_paths.length >= 4);
assert.ok(Array.isArray(fixture.cases) && fixture.cases.length >= 6);
const ids = new Set();
for (const entry of fixture.cases) {
  assert.match(entry.id, /^[a-z0-9-]+$/);
  assert.ok(!ids.has(entry.id), `duplicate fixture id: ${entry.id}`);
  ids.add(entry.id);
  for (const field of ['kind', 'input', 'expected', 'validation', 'status']) {
    assert.equal(typeof entry[field], 'string', `${entry.id}.${field}`);
    assert.ok(entry[field].trim(), `${entry.id}.${field} must not be empty`);
  }
}
assert.equal(fixture.cases.filter(entry => entry.status === 'executed').length, 2);
assert.ok(fixture.cases.some(entry => entry.status.startsWith('external gate')));
console.log(`validated ${fixture.cases.length} operations fixture protocols`);
