const { test } = require('node:test');
const assert = require('node:assert/strict');
const { verifyArchive, parsers } = require('../parser.cjs');
const { sha256 } = require('../lib/files.cjs');

test('rejects a substituted parser archive or inconsistent platform digests', () => {
  const input = Buffer.from('official archive');
  const section = '[[tools."http:lua-source"]]\n';
  const entry = 'checksum = "sha256:' + sha256(input) + '"\n';
  const lock = section + entry + '[[tools.other]]\nchecksum = "other"\n';
  verifyArchive('lua', input, lock);
  assert.throws(() => verifyArchive('lua', Buffer.from('modified'), lock), /mise.lock/);
  assert.throws(() => verifyArchive('go', input, lock), /mise.lock/);
  assert.throws(() => verifyArchive('lua', input, section + entry + entry.replace(sha256(input), sha256('other'))));
});

test('Dart merges literal fragments, deduplicates roles and sorts offsets numerically', () => {
  const trace = '0\nL 1 2 string\nL 2 4 string\nD 12 13\nD 2 3\nD 2 3\nI 2 3\nA 2 3\n';
  assert.deepEqual(parsers.dart.fingerprints(trace), [
    'valid', sha256('1 4 string\n'), sha256('2 3\n12 13\n'), sha256('2 3 A\n2 3 I\n'),
  ]);
  assert.deepEqual(parsers.dart.fingerprints('1\n'), ['recovery', '-', '-', '-']);
  assert.throws(() => parsers.dart.fingerprints('0\nunknown record\n'));
});

test('Lua checks each instrumentation site and separates the three trace streams', () => {
  assert.throws(() => parsers.lua.inject('x x', 'x', ''), /instrumentation/);
  assert.throws(() => parsers.lua.inject('x', 'missing', ''), /instrumentation/);
  assert.deepEqual(parsers.lua.fingerprints('token 0 6 elseif\nop Binary 6\ntoken 6 8 //\nname Local 9\n'), [
    sha256('0 6 ElseIf\n6 8 IDiv\n'), sha256('Local 9\n'), sha256('Binary 6\n'),
  ]);
});
