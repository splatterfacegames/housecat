import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const semver = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-((?:0|[1-9]\d*|[0-9A-Za-z-]*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|[0-9A-Za-z-]*[A-Za-z-][0-9A-Za-z-]*))*))?$/;

export function validateReleaseTag(tag, versions) {
  if (!tag.startsWith('v') || tag.includes('+')) {
    return { ok: false, error: `Release tag must be strict SemVer 2.0.0 with a v prefix and no build metadata: ${tag}` };
  }
  const expected = tag.slice(1);
  if (!semver.test(expected)) {
    return { ok: false, error: `Release tag must be strict SemVer 2.0.0 with a v prefix: ${tag}` };
  }
  for (const [name, version] of Object.entries(versions)) {
    if (version !== expected) {
      return { ok: false, error: `${name} version ${version} does not match tag ${tag}` };
    }
  }
  return { ok: true, expected };
}

export function validateReleaseVersion(version, versions) {
  if (typeof version !== 'string' || version.length === 0) {
    return { ok: false, error: 'Release version is required' };
  }
  return validateReleaseTag(version.startsWith('v') ? version : `v${version}`, versions);
}

function readVersions() {
  const cargo = fs.readFileSync('src-tauri/Cargo.toml', 'utf8').match(/^version\s*=\s*"([^"]+)"/m)?.[1];
  return {
    package: JSON.parse(fs.readFileSync('package.json', 'utf8')).version,
    cargo,
    tauri: JSON.parse(fs.readFileSync('src-tauri/tauri.conf.json', 'utf8')).version,
  };
}

const invoked = process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href;
if (invoked) {
  const tag = process.env.RELEASE_TAG || process.argv[2] || '';
  const result = process.env.RELEASE_VERSION
    ? validateReleaseVersion(process.env.RELEASE_VERSION, readVersions())
    : validateReleaseTag(tag, readVersions());
  if (!result.ok) {
    console.error(result.error);
    process.exit(1);
  }
  console.log(`${tag} matches application manifests`);
}
