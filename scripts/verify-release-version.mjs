import fs from 'node:fs';

const tag = process.env.RELEASE_TAG || process.argv[2] || '';
const semver = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;
if (!semver.test(tag)) {
  console.error(`Release tag must be strict SemVer with a v prefix: ${tag}`);
  process.exit(1);
}
const expected = tag.slice(1).split('+')[0];
const versions = [
  ['package.json', JSON.parse(fs.readFileSync('package.json', 'utf8')).version],
  ['tauri.conf.json', JSON.parse(fs.readFileSync('src-tauri/tauri.conf.json', 'utf8')).version],
];
for (const [name, version] of versions) {
  if (version !== expected) {
    console.error(`${name} version ${version} does not match tag ${tag}`);
    process.exit(1);
  }
}
console.log(`${tag} matches application manifests`);
