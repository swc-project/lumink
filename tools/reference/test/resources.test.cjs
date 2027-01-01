const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { test } = require('node:test');
const { json, sha256, write, writeJson } = require('../lib/files.cjs');
const { sources, checksums, github, cachedFile, resource } = require('../lib/sources.cjs');
const { definitionFor, cacheMatches } = require('../prepare-zed.cjs');
const { builtins } = require('../textmate.cjs');
const { capture } = require('../capture-vscode.cjs');
const { reconcile } = require('../lib/references.cjs');
const zed = require('../pins/zed.json');
const textmate = require('../pins/textmate.json');

function temporary(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-test-'));
  t.after(() => fs.rmSync(dir, { force: true, recursive: true }));
  return dir;
}

test('every source is used and only standalone downloads need a digest in the lock', () => {
  const git = new Set([textmate.editor, textmate.grammars.source, textmate.python.source]);
  const archives = new Set();
  for (const pin of Object.values(zed)) {
    const definition = definitionFor(pin);
    git.add(pin.highlights);
    if (definition.crate) archives.add(pin.archive);
    else git.add(pin.grammar);
    for (const child of Object.values(pin.injections ?? {})) assert.ok(zed[child]);
  }
  for (const extension of Object.values(textmate.extensions)) git.add(extension.source);
  for (const name of git) github(name);
  assert.deepEqual([...git].sort(), Object.keys(sources.github).sort());
  assert.deepEqual([...archives].sort(), Object.keys(sources.archives).sort());
  assert.deepEqual(Object.keys(checksums), [...archives, ...Object.keys(sources.external)].sort());
  for (const digest of Object.values(checksums)) assert.match(digest, /^[a-f0-9]{64}$/);
});

test('changing a cached file or its checksum requires a fresh download', t => {
  const cache = temporary(t);
  const read = () => cachedFile(cache, textmate.editor, 'source.txt', () => Buffer.from(String(++calls)));
  let calls = 0;
  const file = read();
  assert.equal(read(), file);
  assert.equal(calls, 1);
  write(file, 'corrupt');
  assert.equal(fs.readFileSync(read(), 'utf8'), '2');
  fs.unlinkSync(file + '.sha256');
  assert.equal(fs.readFileSync(read(), 'utf8'), '3');
  assert.throws(() => cachedFile(cache, textmate.editor, '../outside'), /invalid source path/);
});

test('cached Zed sources have to match the current grammar, queries and bytes', t => {
  const root = temporary(t);
  const definition = definitionFor(zed.css);
  const files = {};
  for (const file of [definition.src + '/parser.c', 'queries/highlights.scm']) {
    write(path.join(root, file), file);
    files[file] = sha256(file);
  }
  const previous = { ...definition, files };
  assert.ok(cacheMatches(root, previous, definition));
  assert.ok(!cacheMatches(root, previous, { ...definition, queryRevision: 'changed' }));
  write(path.join(root, 'queries/highlights.scm'), 'modified');
  assert.ok(!cacheMatches(root, previous, definition));
  assert.ok(!cacheMatches(root, { ...definition, files: {} }, definition));
});

test('non-persistable editor inputs remain in memory', t => {
  const root = temporary(t);
  const input = Buffer.from([111, 120, 99]);
  const result = resource(root, textmate.editor, 'syntax.json', () => input);
  assert.deepEqual(result.bytes, input);
  assert.deepEqual(fs.readdirSync(root), []);
});

test('built-in TextMate grammars resolve lazily from cached sources without an app', async t => {
  const cache = temporary(t);
  const seed = (name, value) => cachedFile(cache, textmate.editor, name, () => Buffer.from(JSON.stringify(value)));
  seed('builtin-grammars.json', ['extensions/sample']);
  seed('extensions/sample/package.json', { contributes: { grammars: [
    { scopeName: 'source.sample', path: './syntaxes/root.json' },
    { scopeName: 'source.unused', path: './syntaxes/unused.json' },
  ] } });
  seed('extensions/sample/syntaxes/root.json', { scopeName: 'source.sample', patterns: [{ match: 'X', name: 'constant.sample' }] });
  const input = path.join(cache, 'input');
  write(input, 'X');
  const result = await capture({ input, scope: 'source.sample', extension: builtins(cache, 'sample', null) });
  assert.deepEqual(result.tokens[0].scopes, ['source.sample', 'constant.sample']);
  writeJson(path.join(cache, 'product.json'), { commit: 'other' });
  assert.throws(() => builtins(cache, 'sample', cache), /unexpected VS Code revision/);
});

test('checking is read-only and only complete generated sets can replace references', t => {
  const root = temporary(t);
  const stage = path.join(root, 'stage'), output = path.join(root, 'output');
  const expected = new Set(['a', 'b']);
  write(path.join(stage, 'a'), 'new');
  write(path.join(output, 'a'), 'old');
  assert.throws(() => reconcile(stage, output, expected, true), /do not match/);
  write(path.join(stage, 'b'), 'other');
  assert.throws(() => reconcile(stage, output, expected, false), /missing or changed/);
  assert.equal(fs.readFileSync(path.join(output, 'a'), 'utf8'), 'old');
  assert.equal(reconcile(stage, output, expected, true), 2);
  assert.equal(reconcile(stage, output, expected, false), 0);
  writeJson(path.join(output, 'stale'), []);
  assert.throws(() => reconcile(stage, output, expected, true), /unexpected references/);
  assert.deepEqual(json(path.join(output, 'stale')), []);
});
