// Independent Go/gopls capture. Lumink and its parser are never loaded here.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { pathToFileURL } = require('node:url');
const { Client } = require('./lib/lsp.cjs');
const { decode } = require('./lib/semantic.cjs');
const { toolVersion, write } = require('./lib/files.cjs');

const types = 'namespace type typeParameter parameter property variable function method macro keyword comment string number operator label'.split(' ');
const modifiers = 'definition readonly defaultLibrary static array bool chan format interface map number pointer signature slice string struct shadowing'.split(' ');
const modulePath = 'example.invalid/lumink-oracle';
const moduleText = `module ${modulePath}\n\ngo 1.27.0\n`;

function jsonStream(text) {
  const values = [];
  let depth = 0, start = 0, quoted = false, escaped = false;
  for (let index = 0; index < text.length; index++) {
    const char = text[index];
    if (!depth) {
      if (/\s/u.test(char)) continue;
      if (char !== '{') throw new Error('expected a JSON object in Go command output');
      start = index;
    }
    if (quoted) {
      if (escaped) escaped = false;
      else if (char === '\\') escaped = true;
      else if (char === '"') quoted = false;
    } else if (char === '"') quoted = true;
    else if (char === '{' || char === '[') depth++;
    else if (char === '}' || char === ']') {
      if (!--depth) values.push(JSON.parse(text.slice(start, index + 1)));
    }
  }
  if (depth || quoted) throw new Error('truncated Go command JSON');
  return values;
}

function validateVersion(version) {
  assert.equal(version.Version, 'v' + toolVersion('go:golang.org/x/tools/gopls', 'go'));
  assert.equal(version.GoVersion, 'go' + toolVersion('tools.go'));
  assert.equal(version.Path, 'golang.org/x/tools/gopls');
  assert.equal(version.Main.Path, version.Path);
  assert.equal(version.Main.Version, version.Version);
  assert.match(version.Main.Sum, /^h1:/u);
  assert.ok([version.Main, ...(version.Deps ?? [])].every(module => !module.Replace), 'server has module replacements');
}

async function capture(go, gopls, sourcePath, destination) {
  const runtime = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-go-lsp-'));
  const project = path.join(runtime, 'project');
  const bytes = fs.readFileSync(sourcePath);
  const source = bytes.toString('utf8');
  const document = path.join(project, path.basename(sourcePath));
  write(document, bytes);
  write(path.join(project, 'go.mod'), moduleText);
  const forced = {
    GOENV: 'off', GOWORK: 'off', GOTOOLCHAIN: 'local', GOTELEMETRY: 'off', GOPROXY: 'off', GOSUMDB: 'off',
    GOPACKAGESDRIVER: 'off', GOAUTH: 'off', GOFLAGS: '', GOEXPERIMENT: '', CGO_ENABLED: '0',
    GOROOT: path.dirname(path.dirname(go)), GOPATH: path.join(runtime, 'gopath'),
    GOCACHE: path.join(runtime, 'build-cache'), GOMODCACHE: path.join(runtime, 'module-cache'), GOPLSCACHE: path.join(runtime, 'server-cache'),
  };
  const env = { ...Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('GO'))), ...forced };
  env.PATH = `${path.dirname(go)}${path.delimiter}${env.PATH ?? ''}`;
  const run = (binary, args) => execFileSync(binary, args, { cwd: project, env, encoding: 'utf8', timeout: 180000, maxBuffer: 50 * 1024 * 1024 });
  let client;
  try {
    const goVersion = run(go, ['version']).trim();
    assert.ok(goVersion.startsWith(`go version go${toolVersion('tools.go')} `));
    const version = JSON.parse(run(gopls, ['version', '-json']));
    validateVersion(version);

    const modules = jsonStream(run(go, ['list', '-m', '-json', 'all']));
    assert.equal(modules.length, 1);
    assert.equal(modules[0].Path, modulePath);
    assert.equal(modules[0].Main, true);
    assert.ok(!modules[0].Replace);
    // Recovery cases can be incomplete. Ask the server even when the package would not build.
    const settings = { semanticTokens: true, semanticTokenTypes: {}, semanticTokenModifiers: {}, env: forced };
    client = new Client([gopls, 'serve'], {
      cwd: project, env, timeout: 180000,
      onRequest: message => message.method === 'workspace/configuration' ? message.params.items.map(() => settings) : undefined,
    });
    const initialize = await client.requestFrame('initialize', {
      processId: null, clientInfo: { name: 'lumink-independent-oracle', version: '1' },
      rootUri: pathToFileURL(project).href, workspaceFolders: [{ uri: pathToFileURL(project).href, name: 'oracle' }],
      initializationOptions: settings,
      capabilities: {
        general: { positionEncodings: ['utf-16'] }, workspace: { configuration: true, workspaceFolders: true },
        textDocument: { semanticTokens: {
          dynamicRegistration: false, requests: { full: true, range: true }, tokenTypes: types, tokenModifiers: modifiers,
          formats: ['relative'], overlappingTokenSupport: false, multilineTokenSupport: false,
        } },
      },
    });
    const initialized = initialize.message.result;
    assert.equal(initialized.serverInfo.name, 'gopls');
    const serverVersion = JSON.parse(initialized.serverInfo.version);
    validateVersion(serverVersion);
    assert.deepEqual(serverVersion, version);
    const provider = initialized.capabilities.semanticTokensProvider;
    assert.ok(provider.full && provider.range);
    assert.deepEqual(provider.legend.tokenTypes.toSorted(), types.toSorted());
    assert.deepEqual(provider.legend.tokenModifiers.toSorted(), modifiers.toSorted());
    const encoding = initialized.capabilities.positionEncoding ?? 'utf-16';
    assert.equal(encoding, 'utf-16');
    client.notify('initialized', {});
    client.notify('textDocument/didOpen', { textDocument: { uri: pathToFileURL(document).href, languageId: 'go', version: 1, text: source } });
    const response = await client.requestFrame('textDocument/semanticTokens/full', { textDocument: { uri: pathToFileURL(document).href } });
    const tokens = decode(source, response.message.result.data, provider.legend, encoding).map(token => ({ ...token, modifiers: token.modifiers.toSorted() }));
    await client.stop();
    require('./lib/snapshot.cjs').semantic(destination, bytes, provider.legend, response.message.result);
    console.log(`${path.basename(sourcePath)}: ${tokens.length} complete gopls tokens`);
  } finally {
    try { if (client && !client.exit) await client.stop(); }
    finally { fs.rmSync(runtime, { recursive: true, force: true }); }
  }
}

module.exports = { jsonStream, capture };
