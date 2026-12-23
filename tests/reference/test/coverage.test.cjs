const { test } = require('node:test');
const assert = require('node:assert/strict');
const { summarize, variant } = require('../coverage.cjs');
const { grammarFor } = require('../lib/files.cjs');

test('counts files per feature and separates missing kinds from recovery', () => {
  const common = {
    kinds: ['identifier', 'call', 'loop'], tokens: ['identifier'], nodes: ['identifier'],
    pairs: [], zed: [], textmate: ['source'], semantic: [],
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
    zed: [], textmate: [], semantic: ['function'],
  });
  assert.deepEqual(report.unique.b.zed, ['variable']);
});

test('reports variants separately even when they share a grammar', () => {
  assert.equal(grammarFor('typescript', 'a.js'), grammarFor('typescript', 'b.jsx'));
  assert.notEqual(variant('typescript', 'a.js'), variant('typescript', 'b.jsx'));
  assert.equal(variant('lua', 'dialects/dialect-jit.lua'), 'LuaJIT');
  assert.equal(variant('lua', 'upstream/lua55/example.lua'), 'Lua 5.5');
});
