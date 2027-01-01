const fs = require('node:fs');
const { createHash } = require('node:crypto');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { json, sha256, canStore, write } = require('./files.cjs');
const sources = require('../sources.json');

const lockFile = path.join(__dirname, '../sources.lock');
const checksums = json(lockFile);

// A suffix distinguishes two intentional upstream snapshots of the same repository.
function github(name) {
  const revision = sources.github[name];
  if (!/^[a-f0-9]{40}$/u.test(revision)) throw new Error('unresolved Git source: ' + name);
  return { repo: name.split('#')[0], revision };
}

function archive(name) {
  const version = sources.archives[name];
  if (!version) throw new Error('unknown grammar archive: ' + name);
  return { crate: name, version, checksum: checksums[name] };
}

function downloadArchive({ crate, version }) {
  const url = 'https://static.crates.io/crates/' + crate + '/' + crate + '-' + version + '.crate';
  return execFileSync('curl', ['-fsSL', '--retry', '2', url], { maxBuffer: 100 * 1024 * 1024 });
}

function externalFile(name) {
  const variable = sources.external[name].env;
  const file = process.env[variable];
  if (!file || sha256(fs.readFileSync(file)) !== checksums[name]) {
    throw new Error('set ' + variable + ' to the pinned grammar file');
  }
  return file;
}

function api(resource) {
  for (let attempt = 0; ; attempt++) {
    try {
      return JSON.parse(execFileSync('gh', ['api', '--method', 'GET', resource],
        { timeout: 90_000, maxBuffer: 100 * 1024 * 1024, stdio: ['ignore', 'pipe', 'pipe'] }));
    } catch (error) {
      if (attempt >= 2 || !/EOF|timed? out|ETIMEDOUT|reset by peer|HTTP 5\d\d/i.test(error.message)) throw error;
    }
  }
}

function tree({ repo, revision }) {
  const result = api('repos/' + repo + '/git/trees/' + revision + '?recursive=1');
  if (result.truncated) throw new Error('truncated tree for ' + repo);
  return new Map(result.tree.filter(entry => entry.type === 'blob').map(entry => [entry.path, entry]));
}

// Check the bytes against the Git object at the pinned revision. Large files
// need the blob endpoint because the contents API omits their payload.
function contents({ repo, revision }, file, entry) {
  const prefix = 'repos/' + repo + '/';
  const info = entry ?? api(prefix + 'contents/' + file.split('/').map(encodeURIComponent).join('/') + '?ref=' + revision);
  const blob = info.encoding === 'base64' ? info : api(prefix + 'git/blobs/' + info.sha);
  if (blob.sha !== info.sha || blob.encoding !== 'base64') throw new Error('unexpected blob: ' + file);
  const bytes = Buffer.from(blob.content, 'base64');
  const id = createHash('sha1').update('blob ' + bytes.length + '\0').update(bytes).digest('hex');
  if (id !== info.sha || bytes.length !== info.size) throw new Error('corrupt Git file: ' + file);
  return bytes;
}

const transient = new Map();

function resource(cache, name, file, fetch = contents) {
  const source = github(name);
  const root = path.resolve(cache, 'github', source.repo, source.revision);
  const destination = path.resolve(root, file);
  if (!destination.startsWith(root + path.sep)) throw new Error('invalid source path: ' + file);
  const digest = destination + '.sha256';
  if (transient.has(destination)) return { bytes: transient.get(destination) };
  if (fs.existsSync(destination) && fs.existsSync(digest)) {
    const bytes = fs.readFileSync(destination);
    if (sha256(bytes) === fs.readFileSync(digest, 'utf8').trim()) return { path: destination, bytes };
  }
  const bytes = fetch(source, file);
  // Some editor grammars can be consumed directly but cannot be persisted.
  if (!canStore(bytes)) {
    transient.set(destination, bytes);
    return { bytes };
  }
  write(destination, bytes);
  write(digest, sha256(bytes) + '\n');
  return { path: destination, bytes };
}

function cachedFile(cache, name, file, fetch) {
  const result = resource(cache, name, file, fetch);
  if (!result.path) throw new Error('cannot store ' + file);
  return result.path;
}

module.exports = { sources, lockFile, checksums, github, archive, downloadArchive, externalFile, tree, contents, resource, cachedFile };
