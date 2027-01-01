const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { sha256, write } = require('./lib/files.cjs');

const parsers = {
  dart: require('./parser/dart/generate.cjs'),
  go: require('./parser/go/generate.cjs'),
  lua: require('./parser/lua/generate.cjs'),
};

// Verify installed bytes because a PATH override can bypass mise's installation.
function verifyArchive(language, bytes, lock) {
  const tool = 'tools."http:' + language + '-source"]]\n';
  const section = lock.split('[[').find(part => part.startsWith(tool));
  const hashes = Array.from((section ?? '').matchAll(/^checksum = "sha256:([0-9a-f]{64})"$/gm), m => m[1]);
  const actual = sha256(bytes);
  if (!hashes.length || hashes.some(hash => hash !== actual)) throw new Error(language + ' source differs from mise.lock');
}

function generate(language, inputs, scratch, stage) {
  const { directories, manifest } = parsers[language];
  const archive = process.env.PATH.split(path.delimiter).map(dir => path.resolve(dir, language + '-source.tar.gz'))
    .find(file => fs.existsSync(file));
  if (!archive) throw new Error('missing source archive, run mise run reference ' + language + ' parser');
  const lock = fs.readFileSync(path.resolve(__dirname, '../../mise.lock'), 'utf8');
  verifyArchive(language, fs.readFileSync(archive), lock);
  const work = path.join(scratch, 'upstream');
  fs.mkdirSync(work);
  const entries = execFileSync('tar', ['-tzf', archive], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  const root = entries.split('/', 1)[0];
  if (!/^[\w.-]+$/.test(root) || root === '..') throw new Error('unexpected source archive root');
  execFileSync('tar', ['-xzf', archive, '-C', work, '--strip-components=1',
    ...directories.map(dir => root + '/' + dir)]);
  write(path.join(stage, 'manifest.tsv'), manifest(work, inputs));
}

module.exports = { parsers, generate, verifyArchive };
