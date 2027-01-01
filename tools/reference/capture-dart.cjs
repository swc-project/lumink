const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { Client } = require('./lib/lsp.cjs');
const { decode } = require('./lib/semantic.cjs');
const { semantic } = require('./lib/snapshot.cjs');
const { toolVersion } = require('./lib/files.cjs');

async function capture(sdk, file, output) {
  assert.equal(fs.readFileSync(path.join(sdk, 'version'), 'utf8').trim(), toolVersion('vars.dart'));
  const source = fs.readFileSync(file);
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-dart-'));
  const document = path.join(root, path.basename(file));
  fs.writeFileSync(document, source);
  const uri = pathToFileURL(document).href;
  const client = new Client([
    path.join(sdk, 'bin/dartaotruntime'), path.join(sdk, 'bin/snapshots/analysis_server_aot.dart.snapshot'),
    '--protocol=lsp', '--dart-sdk=' + sdk, '--cache=' + path.join(root, '.cache'),
  ], { cwd: root, env: { ...process.env, HOME: root, DART_SUPPRESS_ANALYTICS: 'true' } });
  try {
    const init = await client.request('initialize', {
      processId: null, rootUri: pathToFileURL(root).href,
      capabilities: { textDocument: { semanticTokens: {
        requests: { full: true }, formats: ['relative'],
        tokenTypes: 'namespace class enum interface struct typeParameter type parameter variable property enumMember function method macro keyword modifier comment string number regexp operator decorator label'.split(' '),
        tokenModifiers: 'declaration definition readonly static deprecated abstract async modification documentation defaultLibrary'.split(' '),
        multilineTokenSupport: true, overlappingTokenSupport: false,
      } } },
    });
    const capabilities = init.result.capabilities;
    assert.equal(capabilities.positionEncoding ?? 'utf-16', 'utf-16');
    const legend = capabilities.semanticTokensProvider.legend;
    client.notify('initialized', {});
    client.notify('textDocument/didOpen', { textDocument: { uri, languageId: 'dart', version: 1, text: source.toString() } });
    const full = await client.request('textDocument/semanticTokens/full', { textDocument: { uri } });
    // Preserve the empty string segment the analyzer emits before a line-initial interpolation.
    decode(source.toString(), full.result.data, legend, 'utf-16', { multiline: true, allowEmpty: true });
    await client.stop();
    semantic(output, source, legend, full.result);
  } finally {
    if (!client.exit) await client.stop();
    fs.rmSync(root, { recursive: true, force: true });
  }
}

module.exports = { capture };
