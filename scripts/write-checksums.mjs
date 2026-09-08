import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';

const label = process.argv[2];
if (!label) throw new Error('platform label is required');
const root = path.join(process.env.CARGO_TARGET_DIR || 'target', 'release', 'bundle');
const files = [];
function visit(dir) {
  if (!fs.existsSync(dir)) return;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const file = path.join(dir, entry.name);
    if (entry.isDirectory()) visit(file);
    else if (/\.(appimage|deb|dmg|exe|msi|rpm|appx|nsis)$/i.test(entry.name)) files.push(file);
  }
}
visit(root);
if (files.length === 0) throw new Error(`no release artifacts found under ${root}`);
const output = files.sort().map((file) => {
  const digest = crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');
  return `${digest}  ${path.basename(file)}`;
}).join('\n') + '\n';
fs.writeFileSync(`checksums-${label}.txt`, output);
