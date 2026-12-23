// Explicit native TypeScript Go LSP capture; normal Cargo tests are offline.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { Client, Frames } = require('./lib/lsp.cjs');

const tokenTypes = 'namespace class enum interface typeParameter type parameter variable property enumMember function method'.split(' ');
const tokenModifiers = 'declaration readonly static async defaultLibrary local'.split(' ');
const ids = { '.ts': 'typescript', '.tsx': 'typescriptreact', '.js': 'javascript', '.jsx': 'javascriptreact', '.json': 'json', '.jsonc': 'jsonc' };

async function capture(binary, file, destination) {
  const source = fs.readFileSync(file, 'utf8');
  const language = ids[path.extname(file)];
  assert.ok(language, 'unsupported source extension');
  const runtime = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-script-lsp-'));
  // tsgo infers script kind from the filename and accepts comments in .json.
  const document = path.join(runtime, path.basename(file).replace(/\.jsonc$/u, '.json'));
  fs.writeFileSync(document, source);
  fs.writeFileSync(path.join(runtime, 'tsconfig.json'), JSON.stringify({
    compilerOptions: { noLib: true, noResolve: true, noEmit: true, strict: true, target: 'ESNext', module: 'ESNext', jsx: 'preserve', allowJs: true, checkJs: true, types: [] },
    typeAcquisition: { enable: false }, files: [path.basename(document)],
  }));
  const client = new Client([binary, '--lsp', '--stdio'], {
    cwd: runtime,
    onRequest(request) { if (request.method === 'workspace/configuration') return request.params.items.map(() => ({})); },
  });
  try {
    const initialization = await client.requestFrame('initialize', {
      processId: process.pid, rootUri: pathToFileURL(runtime).href,
      capabilities: { textDocument: { semanticTokens: {
        requests: { full: true }, tokenTypes, tokenModifiers, formats: ['relative'],
        overlappingTokenSupport: true, multilineTokenSupport: false,
      } } },
    });
    const capabilities = initialization.message.result.capabilities;
    const legend = capabilities.semanticTokensProvider.legend;
    assert.deepEqual(legend, { tokenTypes, tokenModifiers });
    assert.ok(!capabilities.positionEncoding || capabilities.positionEncoding === 'utf-16');
    client.notify('initialized', {});
    const uri = pathToFileURL(document).href;
    const opened = { uri, languageId: language, version: 1, text: source };
    client.notify('textDocument/didOpen', { textDocument: opened });
    const full = await client.requestFrame('textDocument/semanticTokens/full', { textDocument: { uri } });
    const data = full.message.result === null ? [] : full.message.result?.data;
    assert.ok(Array.isArray(data));
    // Native preview can report context cancellation after acknowledging
    // shutdown and receiving exit. Keep that outcome distinct from token data.
    const exit = await client.stop({ allowedExitCodes: [0, 1] });
    const stderr = Buffer.concat(client.stderr).toString('utf8');
    if (exit.code === 1) assert.match(stderr, /context canceled/u);
    const streams = {};
    for (const direction of ['sent', 'received']) {
      const messages = streams[direction] = [];
      const frames = new Frames(frame => messages.push(frame.message));
      frames.push(Buffer.concat(client[direction]));
      frames.finish();
    }
    for (const frame of [initialization, full]) {
      assert.deepEqual(streams.sent.find(message => message.id === frame.request.id), frame.request);
      assert.deepEqual(streams.received.find(message => message.id === frame.request.id && !message.method), frame.message);
    }
    require('./lib/snapshot.cjs').semantic(destination, Buffer.from(source), legend, full.message.result);
    console.log(path.basename(file) + ': ' + (data.length / 5) + ' tokens');
  } finally {
    try { if (!client.exit) await client.stop({ allowedExitCodes: [0, 1] }); }
    finally { fs.rmSync(runtime, { recursive: true, force: true }); }
  }
}

module.exports = { capture };
