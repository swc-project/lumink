const { test } = require('node:test');
const assert = require('node:assert/strict');
const path = require('node:path');
const { Frames, Client } = require('../lib/lsp.cjs');

function frame(value) {
  const body = Buffer.from(JSON.stringify(value));
  return Buffer.concat([Buffer.from(`Content-Type: application/vscode-jsonrpc; charset=utf-8\r\ncOnTeNt-LeNgTh: ${body.length}\r\n\r\n`), body]);
}

test('decodes every fragmentation boundary and multiple frames, preserving raw JSON bytes', () => {
  const messages = [{ jsonrpc: '2.0', id: 1, result: '名称😀' }, { jsonrpc: '2.0', method: 'ready', params: {} }];
  const wire = Buffer.concat(messages.map(frame));
  for (const size of [1, 2, 3, 7, wire.length]) {
    const actual = [];
    const parser = new Frames(message => actual.push(message));
    for (let start = 0; start < wire.length; start += size) parser.push(wire.subarray(start, start + size));
    parser.finish();
    assert.deepEqual(actual.map(row => row.message), messages);
    assert.deepEqual(actual.map(row => JSON.parse(row.body)), messages);
  }
});

test('rejects ambiguous lengths, malformed bodies, and truncated messages', () => {
  for (const header of ['Content-Length: 2\r\nContent-Length: 2\r\n\r\n{}', 'Content-Length: -2\r\n\r\n{}', 'Missing: 2\r\n\r\n{}', 'Content-Length: 1\r\n\r\nx']) {
    assert.throws(() => new Frames(() => {}).push(Buffer.from(header)));
  }
  for (const wire of ['Content-Len', 'Content-Length: 3\r\n\r\n{}']) {
    const parser = new Frames(() => {});
    parser.push(Buffer.from(wire));
    assert.throws(() => parser.finish(), /truncated/u);
  }
});

test('answers server requests, retains early notifications and both exact wire streams, and shuts down', async () => {
  const client = new Client([process.execPath, path.join(__dirname, 'peer.cjs')], {
    timeout: 5000,
    onRequest: message => message.method === 'workspace/configuration' ? [{ enabled: true }] : undefined,
  });
  try {
    assert.deepEqual((await client.request('initialize', {})).result, { ready: true });
    const ready = await client.waitFor(message => message.method === 'fixture/ready');
    assert.equal(ready.params.text, '名称😀');
    assert.deepEqual(ready.params.configuration, [{ enabled: true }]);
    await assert.rejects(client.request('fixture/error', {}), /fixture rejection/u);
  } finally { await client.stop(); }
  for (const [direction, wire] of [['client', client.sent], ['server', client.received]]) {
    const messages = [];
    const parser = new Frames(row => messages.push(row.message));
    parser.push(Buffer.concat(wire));
    parser.finish();
    assert.deepEqual(messages, client.messages.filter(row => row.direction === direction).map(row => row.message));
  }
  assert.equal(client.exit.code, 0);
});

test('rejects a nonzero server exit by default', async () => {
  const client = new Client([process.execPath, path.join(__dirname, 'peer.cjs'), '1'], {
    timeout: 5000,
    onRequest: () => [],
  });
  await client.request('initialize', {});
  await assert.rejects(client.stop(), /server exited with 1/u);
});

test('records an explicitly accepted server exit without changing its code', async () => {
  const client = new Client([process.execPath, path.join(__dirname, 'peer.cjs'), '1'], {
    timeout: 5000,
    onRequest: () => [],
  });
  await client.request('initialize', {});
  assert.deepEqual(await client.stop({ allowedExitCodes: [0, 1] }), { code: 1, signal: null });
});
