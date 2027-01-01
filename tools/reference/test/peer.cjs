// Protocol transport fixture, never a language token oracle.
const { Frames } = require('../lib/lsp.cjs');

function send(message) {
  const body = Buffer.from(JSON.stringify(message));
  const frame = Buffer.concat([Buffer.from(`Content-Length: ${body.length}\r\n\r\n`), body]);
  // Split the header delimiter and the multi-byte body across writes.
  for (let index = 0; index < frame.length; index += 3) process.stdout.write(frame.subarray(index, index + 3));
}

let initialize;
const frames = new Frames(({ message }) => {
  if (message.method === 'initialize') {
    initialize = message.id;
    send({ jsonrpc: '2.0', id: 'settings', method: 'workspace/configuration', params: { items: [{ section: 'fixture' }] } });
  } else if (message.id === 'settings') {
    send({ jsonrpc: '2.0', method: 'fixture/ready', params: { text: '名称😀', configuration: message.result } });
    send({ jsonrpc: '2.0', id: initialize, result: { ready: true } });
  } else if (message.method === 'shutdown') {
    if (Object.hasOwn(message, 'params')) throw new Error('shutdown params must be omitted');
    send({ jsonrpc: '2.0', id: message.id, result: null });
  } else if (message.method === 'exit') {
    if (Object.hasOwn(message, 'params')) throw new Error('exit params must be omitted');
    process.stdin.destroy();
    process.exitCode = Number(process.argv[2] ?? 0);
  } else if (message.method === 'fixture/error') {
    send({ jsonrpc: '2.0', id: message.id, error: { code: -32602, message: 'fixture rejection' } });
  }
});
process.stdin.on('data', chunk => frames.push(chunk));
