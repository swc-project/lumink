const fs = require('node:fs');
const { execFileSync } = require('node:child_process');
const { sources, checksums, lockFile, archive, downloadArchive } = require('./lib/sources.cjs');
const { sha256, writeJson } = require('./lib/files.cjs');

// Package managers already verify build dependencies. Only standalone files
// and grammar archives need a separate lock here.
function update(name, file) {
  if (Object.hasOwn(sources.archives, name) && !file) return sha256(downloadArchive(archive(name)));
  if (!Object.hasOwn(sources.external, name) || !file) {
    throw new Error('usage: mise run reference:lock NAME [EXTERNAL_FILE]');
  }
  const { version } = sources.external[name];
  if (version && execFileSync(fs.realpathSync(file), ['--version'], { encoding: 'utf8' }).trim() !== version) {
    throw new Error('unexpected version: ' + name);
  }
  return sha256(fs.readFileSync(file));
}

const [name, file, ...extra] = process.argv.slice(2);
if (!name || extra.length) throw new Error('usage: mise run reference:lock NAME [EXTERNAL_FILE]');
const digest = update(name, file);
const names = [...Object.keys(sources.archives), ...Object.keys(sources.external)].sort();
writeJson(lockFile, Object.fromEntries(names.map(key => [key, key === name ? digest : checksums[key]])));
