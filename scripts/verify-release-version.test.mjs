import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { fileURLToPath } from 'node:url';
import { validateReleaseTag } from './verify-release-version.mjs';
import { validateMsrvAlignment } from './verify-msrv.mjs';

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

test('keeps the declared MSRV aligned across Cargo, CI, and public docs', () => {
  const result = validateMsrvAlignment({
    cargoToml: fs.readFileSync('src-tauri/Cargo.toml', 'utf8'),
    cargoLock: fs.readFileSync('src-tauri/Cargo.lock', 'utf8'),
    ciWorkflow: fs.readFileSync('.github/workflows/ci.yml', 'utf8'),
    releaseWorkflow: fs.readFileSync('.github/workflows/release.yml', 'utf8'),
    readme: fs.readFileSync('README.md', 'utf8'),
  });

  assert.deepEqual(result, { ok: true, msrv: '1.88.0' });
});

test('rejects a release workflow that silently falls back to another Rust toolchain', () => {
  const result = validateMsrvAlignment({
    cargoToml: 'rust-version = "1.88.0"',
    cargoLock: '[[package]]\nname = "time"\nversion = "0.3.55"\n[[package]]\nname = "plist"\nversion = "1.10.0"\n[[package]]\nname = "icu_collections"\nversion = "2.3.0"',
    ciWorkflow: `\n  msrv:\n    steps:\n      - toolchain: 1.88.0\n      - run: cargo check --manifest-path src-tauri/Cargo.toml --locked --lib\n  platform-compile:\n    matrix:\n      - ubuntu-latest\n      - macos-latest\n    - run: cargo check --manifest-path src-tauri/Cargo.toml --locked --lib`,
    releaseWorkflow: 'toolchain: stable',
    readme: '- Rust 1.88+',
  });

  assert.equal(result.ok, false);
  assert.match(result.error, /release workflow/i);
});
