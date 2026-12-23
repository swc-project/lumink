const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const { pathToFileURL } = require('node:url');
const { Client } = require('./lib/lsp.cjs');
const { decode, tokenTypes, tokenModifiers } = require('./lib/semantic.cjs');
const { sha256, write, writeJson } = require('./lib/files.cjs');

function runtime(sourcePath) {
  if (sourcePath.split(path.sep).includes('lua55')) return 'Lua 5.5';
  const name = path.basename(sourcePath, '.lua');
  if (name === 'dialect-jit') return 'LuaJIT';
  const dialect = /^dialect-5([1-5])$/u.exec(name);
  return dialect ? 'Lua 5.' + dialect[1] : 'Lua 5.4';
}

function configuration(runtime) {
  return {
    runtime: { version: runtime, unicodeName: false, fileEncoding: 'utf8', path: ['?.lua', '?/init.lua'], pathStrict: false, builtin: {}, plugin: '', enableLuaJITExtensions: false },
    semantic: { enable: true, annotation: true, variable: true, keyword: false },
    workspace: { library: [], checkThirdParty: false, userThirdParty: [], useGitIgnore: false },
    diagnostics: { enable: false },
  };
}

function validate(record, source, sourcePath) {
  const name = path.basename(sourcePath, '.lua');
  assert.equal(record.source_sha256, sha256(Buffer.from(source)));
  assert.equal(record.source, `${name}.lua`);
  assert.equal(record.runtime, runtime(sourcePath));
  assert.deepEqual(record.settings, configuration(runtime(sourcePath)));
  const opened = record.document_open_notification.params.textDocument;
  assert.equal(opened.text, source);
  assert.equal(record.semantic_request.params.textDocument.uri, opened.uri);
  for (const exchange of record.effective_configuration) {
    const key = exchange.request.params.arguments[0].key;
    const [, group, setting] = key.split('.');
    const expected = key === 'Lua.runtime.builtin' ? [] : record.settings[group][setting];
    assert.deepEqual(exchange.response.result, expected, `effective Lua setting ${key}`);
  }
  const initialization = record.initialize_response.result;
  assert.equal(initialization.serverInfo.version, '3.19.2');
  assert.equal(initialization.capabilities.semanticTokensProvider.full, true);
  const tokens = decode(source, record.semantic_response.result.data, initialization.capabilities.semanticTokensProvider.legend, record.position_encoding, { clampToLine: true });
  // Incomplete chunks can consist entirely of punctuation and keywords.
  assert.ok(tokens.length || sourcePath.split(path.sep).includes('recovery'), 'unexpected empty reference stream');
  return tokens.map(token => [record.source, token.start, token.end, token.type, token.modifiers.toSorted().join(',') || '-']);
}

function verifyServer(server) {
  assert.equal(execFileSync(server, ['--version'], { encoding: 'utf8' }).trim(), '3.19.2');
  const provenance = require('./pins/luals.json');
  const root = path.dirname(path.dirname(server));
  for (const group of ['implementation_sha256', 'builtin_templates_sha256']) {
    for (const [file, expected] of Object.entries(provenance[group])) assert.equal(sha256(fs.readFileSync(path.join(root, file))), expected, `LuaLS source fingerprint ${file}`);
  }
  const actual = fs.readdirSync(path.join(root, 'meta/template'), { recursive: true }).filter(file => file.endsWith('.lua')).map(file => `meta/template/${file}`).sort();
  assert.deepEqual(actual, Object.keys(provenance.builtin_templates_sha256).sort());
}

async function capture(server, sourcePath, destination) {
  const name = path.basename(sourcePath, '.lua');
  const source = fs.readFileSync(sourcePath, 'utf8');
  const settings = configuration(runtime(sourcePath));
  const temporary = fs.mkdtempSync(path.join(os.tmpdir(), `lumink-luals-${name}-`));
  const project = path.join(temporary, 'project');
  const document = path.join(project, `${name}.lua`);
  write(document, source);
  writeJson(path.join(project, '.luarc.json'), settings);
  const command = [server, '--locale=en-US', `--logpath=${temporary}/log`, `--metapath=${temporary}/meta`];
  const client = new Client(command, {
    cwd: project, timeout: 120000, env: Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('LLS_'))),
    onRequest: message => {
      if (message.method !== 'workspace/configuration') return;
      return message.params.items.map(item => {
        if (item.section === 'Lua') return settings;
        if (['files.associations', 'files.exclude'].includes(item.section)) return {};
        if (item.section === 'editor.semanticHighlighting.enabled') return true;
        if (item.section === 'editor.acceptSuggestionOnEnter') return 'off';
        throw new Error(`unexpected configuration section ${item.section}`);
      });
    },
  });
  try {
    const initializeParams = {
      processId: null, clientInfo: { name: 'lumink-independent-oracle-capture', version: '1' },
      rootUri: pathToFileURL(project).href, workspaceFolders: [{ uri: pathToFileURL(project).href, name: 'fixture' }],
      capabilities: {
        general: { positionEncodings: ['utf-16'] },
        workspace: { configuration: true, workspaceFolders: true, semanticTokens: { refreshSupport: true } },
        textDocument: { semanticTokens: {
          dynamicRegistration: false, requests: { range: true, full: true }, tokenTypes,
          tokenModifiers: [...tokenModifiers, 'global'], formats: ['relative'], overlappingTokenSupport: false, multilineTokenSupport: false,
        } },
      }, initializationOptions: { useSemanticByRange: false },
    };
    const initialization = await client.request('initialize', initializeParams);
    const capabilities = initialization.result.capabilities;
    const encoding = capabilities.positionEncoding ?? capabilities.offsetEncoding ?? 'utf-16';
    assert.equal(encoding, 'utf-16');
    client.notify('initialized', {});
    const opened = client.notify('textDocument/didOpen', { textDocument: { uri: pathToFileURL(document).href, languageId: 'lua', version: 1, text: source } });
    const effective = [];
    for (const [group, entries] of Object.entries(settings)) for (const key of Object.keys(entries)) {
      const frame = await client.requestFrame('workspace/executeCommand', { command: 'lua.getConfig', arguments: [{ uri: pathToFileURL(document).href, key: `Lua.${group}.${key}` }] });
      effective.push({ request: frame.request, response: frame.message });
    }
    const semantic = await client.requestFrame('textDocument/semanticTokens/full', { textDocument: { uri: pathToFileURL(document).href } });
    const configurationIds = new Set(client.messages.filter(row => row.direction === 'server' && row.message.method === 'workspace/configuration').map(row => row.message.id));
    const record = {
      format: 1, source: `${name}.lua`, source_sha256: sha256(Buffer.from(source)), runtime: runtime(sourcePath), position_encoding: encoding, settings,
      project_configuration: { files: [`${name}.lua`, '.luarc.json'], additional_libraries: [], builtin_libraries: 'LuaLS runtime defaults' },
      command, initialize_request: client.messages[0].message, initialize_response: initialization,
      document_open_notification: opened, effective_configuration: effective,
      semantic_request: semantic.request, semantic_response: semantic.message,
      configuration_exchanges: client.messages.filter(row => row.message.method === 'workspace/configuration' || (row.direction === 'client' && Object.hasOwn(row.message, 'result') && configurationIds.has(row.message.id))),
    };
    validate(record, source, sourcePath);
    await client.stop();
    assert.equal(Buffer.concat(client.stderr).length, 0, 'LuaLS wrote stderr');
    require('./lib/snapshot.cjs').semantic(destination, Buffer.from(source),
      initialization.result.capabilities.semanticTokensProvider.legend, semantic.message.result, {runtime: runtime(sourcePath)});
  } finally {
    try { if (!client.exit) await client.stop(); }
    finally { fs.rmSync(temporary, { recursive: true, force: true }); }
  }
}

module.exports = { capture, verifyServer };
