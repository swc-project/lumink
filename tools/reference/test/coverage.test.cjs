const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { compareCandidates, summarize, variant } = require('../coverage.cjs');
const { files, grammarFor } = require('../lib/files.cjs');
const profiles = require('../../../tests/languages.json');
const zed = require('../pins/zed.json');
const textmate = require('../pins/textmate.json');

test('scanner inputs resolve to pinned queries and the recorded TextMate root', () => {
  for (const [language, scope] of Object.entries(textmate.scopes)) {
    const root = path.join(__dirname, '../../../tests/languages', language);
    assert.equal(profiles[language].semantic, null, language);
    for (const file of files(path.join(root, 'inputs'))) {
      const grammar = grammarFor(language, file);
      assert.ok(zed[grammar]?.queries.highlights, language + '/' + file);
      const reference = path.join(root, 'references/textmate', file + '.tsv');
      const header = fs.readFileSync(reference, 'utf8').split('\n', 1)[0];
      assert.equal(JSON.parse(header.slice(2)).rootScope, scope, reference);
    }
    for (const dependency of textmate.dependencies[language] ?? []) {
      assert.ok(textmate.grammars.files[dependency], dependency);
    }
  }
});

test('counts files per feature and separates missing kinds from recovery', () => {
  const common = {
    kinds: ['identifier', 'call', 'loop'], tokens: ['identifier'], nodes: ['identifier'],
    pairs: [], zed: [], textmate: ['source'], stacks: ['source variable'], semantic: [],
  };
  const report = summarize([
    { ...common, file: 'a', recovered: true, nodes: ['call', 'identifier', 'call'],
      pairs: ['call > identifier'], semantic: ['function', 'function'] },
    { ...common, file: 'b', zed: ['variable'] },
  ]);
  assert.deepEqual(report.hits.nodes, { call: 1, identifier: 2 });
  assert.deepEqual(report.missing, ['loop']);
  assert.deepEqual(report.recovered, ['a']);
  assert.deepEqual(report.unique.a, {
    tokens: [], nodes: ['call'], pairs: ['call > identifier'],
    zed: [], textmate: [], stacks: [], semantic: ['function'],
  });
  assert.deepEqual(report.unique.b.zed, ['variable']);
});

test('reports variants separately even when they share a grammar', () => {
  assert.equal(grammarFor('typescript', 'a.js'), grammarFor('typescript', 'b.jsx'));
  assert.notEqual(variant('typescript', 'a.js'), variant('typescript', 'b.jsx'));
  assert.equal(variant('lua', 'dialects/dialect-jit.lua'), 'LuaJIT');
  assert.equal(variant('lua', 'upstream/lua55/example.lua'), 'Lua 5.5');
});

test('candidate comparisons isolate dialects and report lost unique syntax on replacement', () => {
  const sample = (file, nodes) => ({ file, nodes, tokens: [], pairs: [], kinds: nodes, bytes: 20, recovered: false });
  const existing = [sample('a.ts', ['call', 'type']), sample('b.ts', ['call']), sample('c.js', ['tag'])];
  const [replace, add] = compareCandidates('typescript', existing, [
    sample('a.ts', ['tag']), sample('d.js', ['call', 'tag']),
  ]);
  assert.deepEqual(replace.added.nodes, ['tag']);
  assert.deepEqual(replace.lost.nodes, ['type']);
  assert.deepEqual(add.added.nodes, ['call']);
  assert.deepEqual(add.lost.nodes, []);
  assert.deepEqual(compareCandidates('typescript', [], [sample('a.ts', ['type'])])[0].added.nodes, ['type']);
});
