const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { capture } = require('../capture-vscode.cjs');
const { foregroundMatcher } = require('../lib/textmate.cjs');

function resources(t) {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-textmate-'));
  t.after(() => fs.rmSync(directory, { recursive: true, force: true }));
  const write = (file, value) => {
    const target = path.join(directory, file);
    fs.writeFileSync(target, typeof value === 'string' ? value : JSON.stringify(value));
    return target;
  };
  const root = write('root.json', { scopeName: 'source.sample', patterns: [{ include: 'source.word' }] });
  const word = write('word.json', { scopeName: 'source.word', patterns: [{ match: '\\p{L}+', name: 'variable.other.sample' }] });
  write('todo.json', { scopeName: 'sample.todo', injectionSelector: 'L:source.sample', patterns: [{ match: 'TODO', name: 'keyword.todo.sample' }] });
  write('package.json', { contributes: { grammars: [
    { scopeName: 'source.sample', path: 'root.json' },
    { scopeName: 'source.word', path: 'word.json' },
    { scopeName: 'sample.todo', path: 'todo.json', injectTo: ['source.sample'] },
  ] } });
  const input = write('input', 'TODO 名😀\r\nTODO\n');
  return { directory, root, word, input };
}

test('loads explicit grammar includes and preserves Unicode and CRLF coordinates', async t => {
  const { root, word, input } = resources(t);
  const result = await capture({ scope: 'source.sample', input, grammar: [root, word] });
  assert.equal(result.metadata.source.byteLength, 19);
  assert.deepEqual(result.tokens.find(token => token.byteStart === 5), {
    line: 1, startIndex: 5, endIndex: 6, byteStart: 5, byteEnd: 8,
    scopes: ['source.sample', 'variable.other.sample'],
  });
  const next = result.tokens.find(token => token.line === 2);
  assert.equal(next.byteStart, 14);
  assert.deepEqual(next.scopes, ['source.sample', 'variable.other.sample']);
  assert.deepEqual(result.provenance.missingScopes, []);
});

test('loads declared injections from an explicitly selected extension', async t => {
  const { directory, input } = resources(t);
  const result = await capture({ scope: 'source.sample', input, extension: [directory] });
  assert.deepEqual(result.tokens[0].scopes, ['source.sample', 'keyword.todo.sample']);
  assert.deepEqual(result.provenance.grammars['source.sample'].injections, ['sample.todo']);
  assert.ok(result.provenance.grammars['sample.todo']);
});

test('reports unavailable includes and rejects an unavailable root scope', async t => {
  const { root, input } = resources(t);
  const result = await capture({ scope: 'source.sample', input, grammar: [root] });
  assert.deepEqual(result.provenance.missingScopes, ['source.word']);
  await assert.rejects(capture({ scope: 'source.missing', input, grammar: [root] }), /source\.missing/u);
});

test('uses the upstream parent-scope matcher and inherits unspecified foregrounds', () => {
  const matcher = foregroundMatcher([
    { settings: { foreground: '#111111' } },
    { scope: 'variable.other.sample', settings: { foreground: '#222222' } },
    { scope: 'meta.call variable.other.sample', settings: { foreground: '#333333' } },
  ]);
  try {
    assert.equal(matcher.foreground(['source.sample']), '#111111');
    assert.equal(matcher.foreground(['source.sample', 'variable.other.sample']), '#222222');
    assert.equal(matcher.foreground(['source.sample', 'meta.call', 'variable.other.sample']), '#333333');
    assert.equal(matcher.foreground(['source.sample', 'meta.call', 'variable.other.sample', 'punctuation.sample']), '#333333');
  } finally { matcher.dispose(); }
});
