const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { decode } = require('../lib/semantic.cjs');
const { json, sha256 } = require('../lib/files.cjs');
const { profileNames } = require('../python/pyrefly.cjs');

const legend = { tokenTypes: ['variable'], tokenModifiers: ['declaration', 'readonly'] };

test('decodes UTF-8, UTF-16, and UTF-32 over original Unicode and CRLF source bytes', () => {
  const source = '名称😀\r\nnext\r\n';
  for (const [encoding, length] of [['utf-8', 10], ['utf-16', 4], ['utf-32', 3]]) {
    assert.deepEqual(decode(source, [0, 0, length, 0, 3, 1, 0, 4, 0, 0], legend, encoding), [
      { start: 0, end: 10, type: 'variable', modifiers: ['declaration', 'readonly'] },
      { start: 12, end: 16, type: 'variable', modifiers: [] },
    ]);
  }
});

test('retains overlapping and duplicate tokens in response order', () => {
  const tuples = [0, 0, 4, 0, 0, 0, 0, 2, 0, 1, 0, 0, 2, 0, 1];
  const result = decode('next', tuples, legend, 'utf-16');
  assert.equal(result.length, 3);
  assert.deepEqual(result[1], result[2]);
  assert.equal(result[0].end, 4);
});

test('requires explicit profile choices for overlong and multiline token lengths', () => {
  assert.throws(() => decode('abc\ndef', [0, 0, 20, 0, 0], legend, 'utf-16'));
  assert.equal(decode('abc\ndef', [0, 0, 20, 0, 0], legend, 'utf-16', { clampToLine: true })[0].end, 3);
  assert.equal(decode('a\r\n😀b', [0, 0, 5, 0, 0], legend, 'utf-16', { multiline: true })[0].end, 7);
  assert.throws(() => decode('😀', [0, 1, 1, 0, 0], legend, 'utf-16'));
  assert.throws(() => decode('x', [0, 0, 1, 0, 4], legend, 'utf-16'));
  assert.throws(() => decode('x', [0, 0, 1, 0], legend, 'utf-16'));
});

test('replays every Pyrefly profile against its original input in UTF-16', () => {
  const root = path.resolve(__dirname, '../../../tests/languages/python');
  const fixtures = fs.readdirSync(path.join(root, 'inputs'), { recursive: true }).filter(name => /\.pyi?$/u.test(name)).sort();
  const snapshots = path.join(root, 'references/semantic');
  assert.ok(fixtures.length > 0);
  assert.deepEqual(fs.readdirSync(snapshots, { recursive: true }).filter(name => name.endsWith('.json')).sort(), fixtures.map(name => `${name}.json`).sort());
  for (const fixture of fixtures) {
    const source = fs.readFileSync(path.join(root, 'inputs', fixture));
    const text = source.toString('utf8');
    const record = json(path.join(snapshots, `${fixture}.json`));
    assert.equal(sha256(source), record.sourceHash, fixture);
    assert.equal(record.positionEncoding, 'utf-16');
    const profiles = { 'advertised-no-overlap': record.result, ...record.probes };
    assert.deepEqual(Object.keys(profiles).sort(), profileNames(path.basename(fixture)).sort(), fixture);
    const legend = record.legend;
    // JavaScript string indices are UTF-16 units. Map each character boundary once.
    const byteAt = [0];
    let units = 0;
    let bytes = 0;
    for (const character of text) {
      units += character.length;
      bytes += Buffer.byteLength(character);
      byteAt[units] = bytes;
    }
    const lineStarts = [0];
    for (const ending of text.matchAll(/\r\n|\r|\n/gu)) lineStarts.push(ending.index + ending[0].length);
    for (const [mode, { data }] of Object.entries(profiles)) {
      const tokens = decode(text, data, legend, record.positionEncoding);
      assert.equal(tokens.length * 5, data.length);
      let line = 0;
      let column = 0;
      for (const [index, token] of tokens.entries()) {
        const [deltaLine, deltaColumn, length, kind, bits] = data.slice(index * 5, index * 5 + 5);
        line += deltaLine;
        column = deltaLine ? deltaColumn : column + deltaColumn;
        const start = lineStarts[line] + column;
        assert.deepEqual(token, {
          start: byteAt[start], end: byteAt[start + length], type: legend.tokenTypes[kind],
          modifiers: legend.tokenModifiers.filter((_, bit) => bits & (2 ** bit)),
        }, `${fixture}/${mode}, token ${index}`);
      }
    }
  }
});

test('decodes complete native TypeScript results against their original source bytes', () => {
  const tests = path.resolve(__dirname, '../../../tests/languages/typescript');
  const snapshots = path.join(tests, 'references/semantic');
  const files = fs.readdirSync(snapshots, { recursive: true }).filter(file => file.endsWith('.json'));
  assert.ok(files.length > 0);
  for (const file of files) {
    const record = json(path.join(snapshots, file));
    const source = fs.readFileSync(path.join(tests, 'inputs', file.slice(0, -5)), 'utf8');
    assert.equal(record.sourceHash, sha256(Buffer.from(source)));
    assert.ok(record.result === null || Array.isArray(record.result.data));
    const data = record.result?.data ?? [];
    assert.equal(decode(source, data, record.legend, 'utf-16').length, data.length / 5);
  }
});
