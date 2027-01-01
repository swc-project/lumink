const { test } = require('node:test');
const assert = require('node:assert/strict');
const { jsonStream } = require('../capture-go.cjs');

test('reads complete Go command JSON objects without splitting quoted braces or escapes', () => {
  const objects = [{ text: '{"quoted": "}\\"}', list: [{ valid: true }] }, { path: '名称😀' }];
  assert.deepEqual(jsonStream(objects.map(value => JSON.stringify(value, null, 2)).join('\n\n')), objects);
  assert.deepEqual(jsonStream(' \n'), []);
  for (const invalid of ['{', '{"value":"unfinished', '{}garbage']) assert.throws(() => jsonStream(invalid));
});
