const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { pathToFileURL } = require('node:url');
const { Client } = require('./lib/lsp.cjs');
const { decode } = require('./lib/semantic.cjs');
const { toolVersion, write } = require('./lib/files.cjs');

async function capture(server, sourcePath, destination) {
  const bytes = fs.readFileSync(sourcePath);
  const source = bytes.toString('utf8');
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-toml-oracle-'));
  const rootUri = pathToFileURL(root).href;
  const document = path.join(root, 'sample.toml');
  const uri = pathToFileURL(document).href;
  const folders = [{ name: 'oracle', uri: rootUri }];
  write(document, bytes);
  const client = new Client([server, 'lsp', '--offline'], {
    cwd: root, onRequest: message => {
      if (message.method === 'workspace/configuration') return message.params.items.map(() => null);
      if (message.method === 'workspace/workspaceFolders') return folders;
    },
  });
  try {
    const initialization = await client.request('initialize', {
      processId: null, clientInfo: { name: 'lumink-toml-oracle', version: '1' }, rootUri, workspaceFolders: folders,
      capabilities: {
        general: { positionEncodings: ['utf-16'] }, workspace: { configuration: false },
        textDocument: { semanticTokens: {
          requests: { full: true }, formats: ['relative'], tokenModifiers: [],
          tokenTypes: ['string', 'number', 'operator', 'comment', 'keyword', 'table', 'key', 'boolean', 'offsetDateTime', 'localDateTime', 'localDate', 'localTime'],
          overlappingTokenSupport: false, multilineTokenSupport: true,
        } },
      },
      initializationOptions: { semanticTokens: { strings: { enabled: true }, comments: { enabled: true } } },
    });
    const capabilities = initialization.result.capabilities;
    assert.equal(capabilities.semanticTokensProvider.full, true);
    assert.equal(capabilities.positionEncoding ?? 'utf-16', 'utf-16');
    client.notify('initialized', {});
    client.notify('textDocument/didOpen', { textDocument: { uri, languageId: 'toml', version: 1, text: source } });
    await client.waitFor(message => message.method === 'textDocument/publishDiagnostics' && message.params.uri === uri);
    const effective = (await client.request('tombi/getTomlVersion', { uri }, 4)).result;
    const reply = await client.request('textDocument/semanticTokens/full', { textDocument: { uri } }, 2);
    assert.ok(reply.result, 'server returned no semantic result');
    const tokens = decode(source, reply.result.data, capabilities.semanticTokensProvider.legend, 'utf-16', { multiline: true });
    await client.stop();
    require('./lib/snapshot.cjs').semantic(destination, bytes, capabilities.semanticTokensProvider.legend, reply.result, {
      tomlVersion: effective.tomlVersion, versionSource: effective.source,
    });
    console.log(`${path.basename(sourcePath)}: ${tokens.length} tokens, TOML ${effective.tomlVersion}`);
  } finally {
    if (!client.exit) await client.stop();
    fs.rmSync(root, { recursive: true, force: true });
  }
}

function verifyServer(server) {
  const version = execFileSync(server, ['--version'], { encoding: 'utf8' }).trim();
  assert.ok(version.startsWith(`tombi ${toolVersion('tombi', 'toml')} `), `unexpected Tombi version: ${version}`);
}

module.exports = { capture, verifyServer };
