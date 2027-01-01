const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { writeJson } = require('../../lib/files.cjs');

const directories = ['src/go/ast', 'src/go/parser', 'src/go/scanner', 'src/go/token'];

// Replace all four packages together. A host SDK can predate the syntax
// accepted by the pinned front end, or contain files the latter removed.
function manifest(work, inputs) {
  const env = { ...process.env, GOENV: 'off', GOTOOLCHAIN: 'local', GOMODCACHE: work };
  const root = execFileSync('go', ['env', 'GOROOT'], { env, encoding: 'utf8' }).trim();
  const replace = {};
  for (const dir of directories) {
    const host = path.join(root, dir);
    const source = path.join(work, dir);
    for (const file of fs.readdirSync(host)) {
      if (file.endsWith('.go')) replace[path.join(host, file)] = '';
    }
    for (const file of fs.readdirSync(source)) {
      if (file.endsWith('.go') && !file.endsWith('_test.go')) replace[path.join(host, file)] = path.join(source, file);
    }
  }
  const overlay = path.join(work, 'overlay.json');
  writeJson(overlay, { Replace: replace });
  return execFileSync('go', ['run', '-overlay=' + overlay, path.join(__dirname, 'main.go'), inputs], { env });
}

module.exports = { directories, manifest };
