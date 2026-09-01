import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { validateReleaseTag } from './verify-release-version.mjs';

const matching = {
  package: '1.2.3',
  cargo: '1.2.3',
  tauri: '1.2.3',
};

test('accepts stable and prerelease SemVer tags when all manifests match', () => {
  assert.equal(validateReleaseTag('v1.2.3', matching).ok, true);
  assert.equal(validateReleaseTag('v1.2.3-rc.1', {
    package: '1.2.3-rc.1', cargo: '1.2.3-rc.1', tauri: '1.2.3-rc.1',
  }).ok, true);
});

test('rejects leading-zero prerelease identifiers', () => {
  assert.equal(validateReleaseTag('v1.2.3-01', { ...matching, package: '1.2.3-01', cargo: '1.2.3-01', tauri: '1.2.3-01' }).ok, false);
});

test('rejects build metadata by policy', () => {
  assert.equal(validateReleaseTag('v1.2.3+build.1', { ...matching, package: '1.2.3+build.1', cargo: '1.2.3+build.1', tauri: '1.2.3+build.1' }).ok, false);
});

test('rejects malformed tags and mismatched manifests', () => {
  for (const tag of ['1.2.3', 'v1.2', 'v1.2.3-', 'v1.2.3-rc..1', 'v01.2.3']) {
    assert.equal(validateReleaseTag(tag, matching).ok, false, tag);
  }
  assert.equal(validateReleaseTag('v1.2.3', { ...matching, cargo: '1.2.4' }).ok, false);
});

test('supports CLI and RELEASE_TAG input precedence', () => {
  const script = fileURLToPath(new URL('./verify-release-version.mjs', import.meta.url));
  assert.match(execFileSync(process.execPath, [script, 'not-a-tag'], {
    env: { ...process.env, RELEASE_TAG: 'v0.1.0' }, encoding: 'utf8',
  }), /matches application manifests/);
  assert.throws(() => execFileSync(process.execPath, [script, 'v0.1.0'], {
    env: { ...process.env, RELEASE_TAG: 'not-a-tag' }, encoding: 'utf8',
  }));
});
