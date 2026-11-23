import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { validateReleaseTag } from './verify-release-version.mjs';
import { validateMsrvAlignment } from './verify-msrv.mjs';

const matching = {
  package: '1.2.3',
  cargo: '1.2.3',
  tauri: '1.2.3',
};

test('CI authentication is required and scoped only to the private shared-stack repository', () => {
  const fixture = fs.mkdtempSync(path.join(os.tmpdir(), 'housecat-ci-auth-'));
  const script = fileURLToPath(new URL('./configure-shared-stack-auth.sh', import.meta.url));
  const bash = process.platform === 'win32' ? path.join(process.env.ProgramFiles, 'Git', 'bin', 'bash.exe') : 'bash';
  const env = { ...process.env, GIT_CONFIG_GLOBAL: path.join(fixture, 'gitconfig'), GIT_CONFIG_NOSYSTEM: '1' };
  delete env.HOUSECAT_SHARED_STACK_READ_TOKEN;
  delete env.HOUSECAT_SHARED_STACK_DEPLOY_KEY;
  try {
    const missing = spawnSync(bash, [script], { cwd: fixture, env, encoding: 'utf8' });
    assert.equal(missing.status, 1);
    assert.match(missing.stdout, /HOUSECAT_SHARED_STACK_READ_TOKEN/);
    env.HOUSECAT_SHARED_STACK_READ_TOKEN = 'fixture-read-token';
    execFileSync(bash, [script], { cwd: fixture, env, stdio: 'pipe' });
    for (const suffix of ['', '.git']) {
      const header = execFileSync('git', ['config', '--get-urlmatch', 'http.extraheader', `https://github.com/splatterfacegames/jethaforge${suffix}`], { cwd: fixture, env, encoding: 'utf8' });
      assert.equal(header.trim(), `AUTHORIZATION: basic ${Buffer.from('x-access-token:fixture-read-token').toString('base64')}`);
    }
    const unrelated = spawnSync('git', ['config', '--get-urlmatch', 'http.extraheader', 'https://github.com/another/repository'], { cwd: fixture, env, encoding: 'utf8' });
    assert.equal(unrelated.status, 1);
    assert.equal(unrelated.stdout, '');
    delete env.HOUSECAT_SHARED_STACK_READ_TOKEN;
    env.HOUSECAT_SHARED_STACK_DEPLOY_KEY = 'fixture-private-key';
    env.RUNNER_TEMP = fixture;
    env.GITHUB_ENV = path.join(fixture, 'github-env');
    execFileSync(bash, [script], { cwd: fixture, env, stdio: 'pipe' });
    const sshConfig = fs.readFileSync(env.GITHUB_ENV, 'utf8');
    assert.match(sshConfig, /StrictHostKeyChecking=yes/);
    assert.match(sshConfig, /IdentitiesOnly=yes/);
    assert.doesNotMatch(sshConfig, /fixture-private-key/);
    assert.equal(fs.readFileSync(path.join(fixture, 'housecat-shared-stack', 'id_ed25519'), 'utf8'), 'fixture-private-key\n');
    const rewritten = execFileSync('git', ['config', '--global', '--get', 'url.ssh://git@github.com/splatterfacegames/jethaforge.insteadOf'], { cwd: fixture, env, encoding: 'utf8' });
    assert.equal(rewritten.trim(), 'https://github.com/splatterfacegames/jethaforge');
  } finally { fs.rmSync(fixture, { recursive: true, force: true }); }
});

test('writes release checksums from the workspace target or its explicit override', () => {
  const fixture = fs.mkdtempSync(path.join(os.tmpdir(), 'housecat-checksums-'));
  const script = fileURLToPath(new URL('./write-checksums.mjs', import.meta.url));
  try {
    for (const target of ['target', 'custom-target']) {
      const bundle = path.join(fixture, target, 'release', 'bundle', 'msi');
      fs.mkdirSync(bundle, { recursive: true });
      fs.writeFileSync(path.join(bundle, 'fixture.msi'), target);
      const env = { ...process.env };
      if (target === 'target') delete env.CARGO_TARGET_DIR;
      else env.CARGO_TARGET_DIR = path.join(fixture, target);
      execFileSync(process.execPath, [script, 'Windows'], { cwd: fixture, env });
      const digest = crypto.createHash('sha256').update(target).digest('hex');
      assert.equal(fs.readFileSync(path.join(fixture, 'checksums-Windows.txt'), 'utf8'), `${digest}  fixture.msi\n`);
    }
  } finally { fs.rmSync(fixture, { recursive: true, force: true }); }
});

function msrvInputs() {
  return {
    cargoToml: fs.readFileSync('src-tauri/Cargo.toml', 'utf8'),
    cargoLock: fs.readFileSync('Cargo.lock', 'utf8'),
    ciWorkflow: fs.readFileSync('.github/workflows/ci.yml', 'utf8'),
    releaseWorkflow: fs.readFileSync('.github/workflows/release.yml', 'utf8'),
    readme: fs.readFileSync('README.md', 'utf8'),
  };
}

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
  const result = validateMsrvAlignment(msrvInputs());

  assert.deepEqual(result, { ok: true, msrv: '1.88.0' });
});

test('requires both real locked MSRV check and build commands', () => {
  const inputs = msrvInputs();
  inputs.ciWorkflow = inputs.ciWorkflow.replace(
    'run: cargo build --manifest-path src-tauri/Cargo.toml --locked --lib',
    'run: echo cargo build --manifest-path src-tauri/Cargo.toml --locked --lib',
  );
  const result = validateMsrvAlignment(inputs);
  assert.equal(result.ok, false);
  assert.match(result.error, /check and build/i);
});

test('does not treat commented or echoed CI commands as MSRV validation', () => {
  for (const [command, replacement] of [
    ['check', 'run: # cargo check --manifest-path src-tauri/Cargo.toml --locked --lib'],
    ['build', 'run: echo cargo build --manifest-path src-tauri/Cargo.toml --locked --lib'],
  ]) {
    const inputs = msrvInputs();
    inputs.ciWorkflow = inputs.ciWorkflow.replace(
      `run: cargo ${command} --manifest-path src-tauri/Cargo.toml --locked --lib`, replacement,
    );
    const result = validateMsrvAlignment(inputs);
    assert.equal(result.ok, false);
    assert.match(result.error, /CI msrv.*check and build/i);
  }
});

test('requires the platform matrix to use the declared MSRV toolchain', () => {
  const inputs = msrvInputs();
  inputs.ciWorkflow = inputs.ciWorkflow.replace(
    /(^  platform-compile:\r?\n[\s\S]*?toolchain:) 1\.88\.0/m,
    '$1 stable',
  );
  const result = validateMsrvAlignment(inputs);
  assert.equal(result.ok, false);
  assert.match(result.error, /platform.*toolchain/i);
});

test('does not treat commented or echoed release checks as validation', () => {
  for (const replacement of [
    'run: "# cargo check --manifest-path src-tauri/Cargo.toml --locked --lib"',
    'run: echo cargo check --manifest-path src-tauri/Cargo.toml --locked --lib',
  ]) {
    const inputs = msrvInputs();
    inputs.releaseWorkflow = inputs.releaseWorkflow.replace(
      'run: cargo check --manifest-path src-tauri/Cargo.toml --locked --lib', replacement,
    );
    const result = validateMsrvAlignment(inputs);
    assert.equal(result.ok, false);
    assert.match(result.error, /release.*check/i);
  }
});

test('keeps unused MT request/settings types private to the implemented API surface', () => {
  const model = fs.readFileSync('crates/housecat-core/src/models/mt.rs', 'utf8');
  const exports = fs.readFileSync('crates/housecat-core/src/models/mod.rs', 'utf8');
  for (const typeName of ['DeepLSettings', 'OpenAISettings', 'OllamaSettings', 'MtBatchRequest', 'MtBatchResponse']) {
    assert.doesNotMatch(model, new RegExp(`pub struct ${typeName}\\b`), typeName);
    assert.doesNotMatch(exports, new RegExp(`\\b${typeName}\\b`), typeName);
  }
});

test('pins Node 24-backed official Actions majors by immutable commit', () => {
  const workflows = `${fs.readFileSync('.github/workflows/ci.yml', 'utf8')}\n${fs.readFileSync('.github/workflows/release.yml', 'utf8')}`;
  assert.match(workflows, /actions\/checkout@fbc6f3992d24b796d5a048ff273f7fcc4a7b6c09\s+# v5/);
  assert.match(workflows, /actions\/setup-node@a0853c24544627f65ddf259abe73b1d18a591444\s+# v5/);
  // No workflow uploads artifacts at the moment (the hosted artifact service is
  // unavailable to this account). If one does again, it must be pinned.
  if (/actions\/upload-artifact@/.test(workflows)) {
    assert.match(workflows, /actions\/upload-artifact@b7c566a772e6b6bfb58ed0dc250532a479d7789f\s+# v6/);
  }
  assert.doesNotMatch(workflows, /actions\/(?:checkout|setup-node)@(?:11d596|49933)/);
});

test('rejects a release workflow that silently falls back to another Rust toolchain', () => {
  const result = validateMsrvAlignment({
    cargoToml: 'rust-version = "1.88.0"',
    cargoLock: '[[package]]\nname = "time"\nversion = "0.3.55"\n[[package]]\nname = "plist"\nversion = "1.10.0"\n[[package]]\nname = "icu_collections"\nversion = "2.3.0"',
    ciWorkflow: `jobs:\n  msrv:\n    steps:\n      - uses: dtolnay/rust-toolchain\n        with:\n          toolchain: 1.88.0\n      - run: cargo check --manifest-path src-tauri/Cargo.toml --locked --lib\n      - run: cargo build --manifest-path src-tauri/Cargo.toml --locked --lib\n  platform-compile:\n    matrix:\n      - ubuntu-latest\n      - macos-latest\n    steps:\n      - uses: dtolnay/rust-toolchain\n        with:\n          toolchain: 1.88.0\n      - run: cargo check --manifest-path src-tauri/Cargo.toml --locked --lib`,
    releaseWorkflow: 'jobs:\n  bundle:\n    steps:\n      - uses: dtolnay/rust-toolchain\n        with:\n          toolchain: stable\n      - run: cargo check --manifest-path src-tauri/Cargo.toml --locked --lib',
    readme: '- Rust 1.88+',
  });

  assert.equal(result.ok, false);
  assert.match(result.error, /release workflow/i);
});
