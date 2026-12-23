// Stage complete upstream output before replacing references. Deviations are reviewed separately.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { argumentsFor, single, toolVersion, write } = require('./lib/files.cjs');
const profiles = require('../languages.json');

const help = [
  'mise run reference LANGUAGE parser|zed|textmate|semantic [--output DIR]',
  'Omit --output to update the checked-in references for this channel.',
  'parser: Dart, Go or Lua. Lua requires a C compiler.',
  'zed: --grammars DIR caches grammar sources. PHP can reuse a prepared PHP_ZED_CACHE.',
  'textmate: set VSCODE_APP to resources/app, except for Python, which accepts --grammars DIR.',
  'Set DART_GRAMMAR, TOML_GRAMMAR or GRAPHQL_GRAMMAR when applicable.',
  'semantic: Rust requires --server PATH. Other servers are provided by mise.',
].join('\n');

function run(program, ...args) { execFileSync(program, args, { stdio: 'inherit' }); }
function script(file, ...args) { run(process.execPath, path.join(__dirname, file), ...args); }
function cargo(bin, ...args) {
  run('cargo', 'run', '--quiet', '--locked', '--manifest-path', path.join(__dirname, 'Cargo.toml'),
    ...(bin === 'capture-zed' ? ['--features', 'zed'] : []), '--bin', bin, '--', ...args);
}

function files(directory) {
  return fs.readdirSync(directory, { recursive: true, withFileTypes: true }).filter(entry => entry.isFile())
    .map(entry => path.relative(directory, path.join(entry.parentPath, entry.name))).sort();
}

function semanticCapture(producer, server, need) {
  switch (producer) {
    case 'gopls':
      return require('./capture-go.cjs').capture.bind(null, need('go'), server);
    case 'tsgo':
      if (execFileSync(server, ['--version'], { encoding: 'utf8' }).trim() !== 'Version ' + toolVersion('npm:typescript', 'tsgo')) {
        throw new Error('unexpected TypeScript version');
      }
      return require('./capture-typescript.cjs').capture.bind(null, server);
    case 'pyrefly': {
      const { checkServer, snapshot } = require('./python/pyrefly.cjs');
      checkServer(server);
      return snapshot.bind(null, server);
    }
    case 'tombi':
    case 'luals': {
      const tool = producer === 'tombi' ? require('./capture-toml.cjs') : require('./capture-lua.cjs');
      tool.verifyServer(server);
      return tool.capture.bind(null, server);
    }
    case 'dart':
      return require('./capture-dart.cjs').capture.bind(null, server);
    default:
      throw new Error('unknown producer ' + producer);
  }
}

function managedServer(producer) {
  const binaries = { dart: 'dart', gopls: 'gopls', luals: 'lua-language-server', pyrefly: 'pyrefly', tombi: 'tombi', tsgo: 'tsc' };
  const binary = executable(binaries[producer]);
  return producer === 'dart' ? path.dirname(path.dirname(binary)) : binary;
}

function executable(name) {
  return fs.realpathSync(execFileSync('which', [name], { encoding: 'utf8' }).trim());
}

async function main([language, channel, ...args], mode) {
  const profile = profiles[language];
  if (mode === '--mise' && channel === 'parser' && ['dart', 'go', 'lua'].includes(language)) {
    return run('mise', 'run', `ref:${language}-parser`, '--', language, ...args);
  }
  if (!Object.hasOwn(profiles, language) || !['textmate', 'zed', 'semantic'].includes(channel)
      || (channel === 'semantic' && !profile.semantic)) {
    throw new Error(help);
  }
  const parsed = argumentsFor(args, { values: ['output', 'server', 'go', 'grammars'] });
  if (parsed.sources.length) throw new Error('sources are discovered under inputs/');
  const option = key => single(parsed, key);
  if (mode === '--mise' && !(channel === 'semantic' && profile.semantic === 'rust-analyzer')) {
    const task = channel === 'semantic' ? (profile.semantic === 'tsgo' ? 'tsgo' : language) : channel;
    return run('mise', 'run', `ref:${task}`, '--', language, channel, ...args);
  }
  const need = key => {
    const file = option(key);
    if (file) return fs.realpathSync(file);
    if (mode !== '--managed') throw new Error('pass --' + key + ' PATH');
    return key === 'server' ? managedServer(profile.semantic) : executable(key);
  };
  const tests = path.resolve(__dirname, '../languages', language);
  const destination = path.resolve(option('output') ?? path.join(tests, 'references'), channel);
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-capture-'));
  const stage = path.join(scratch, channel);
  try {
    const inputs = path.join(tests, 'inputs');
    const names = files(inputs).filter(file =>
      channel !== 'semantic' || !Object.hasOwn(profile.semanticUnavailable ?? {}, file.split(path.sep).join('/')));
    if (!names.length || names.some(file => !profile.extensions.includes(path.extname(file).slice(1)))) {
      throw new Error('empty or unrecognized input in ' + inputs);
    }
    if (channel === 'textmate' && language === 'python') {
      await require('./python/textmate.cjs').textmate(inputs, names, stage, scratch, option('grammars'));
    } else if (channel === 'textmate') {
      await require('./textmate.cjs').textmate(language, inputs, names, stage);
    } else if (channel === 'zed') {
      const grammars = option('grammars') ?? path.join(scratch, 'grammars');
      const grammar = file => {
        const ext = path.extname(file);
        if (language === 'json') return ext.slice(1);
        if (language !== 'typescript' || ext === '.ts') return language;
        return ext === '.tsx' ? 'tsx' : 'javascript';
      };
      const byGrammar = Map.groupBy(names, grammar);
      for (const [name, batch] of byGrammar) {
        if (name !== 'php') {
          script('prepare-zed.cjs', '--language', name, '--output', grammars);
          // Compile the grammar once for the whole input tree, including nested upstream packages.
          cargo('capture-zed', '--language', name, '--grammars', grammars, '--inputs', inputs,
            '--output', stage, ...batch.map(file => path.join(inputs, file)));
          continue;
        }
        if (!process.env.PHP_ZED_CACHE) {
          process.env.PHP_ZED_CACHE = path.join(scratch, 'php');
          run('python3', path.join(__dirname, 'php/prepare.py'));
        }
        for (const [group, files] of Map.groupBy(batch, file => path.dirname(file))) {
          run('python3', path.join(__dirname, 'php/capture.py'), '--output', path.join(stage, group),
            ...files.map(file => path.join(inputs, file)));
        }
      }
    } else {
      const server = need('server');
      if (profile.semantic === 'rust-analyzer') {
        const groups = Map.groupBy(names, name => path.dirname(name));
        for (const group of groups.keys()) {
          cargo('capture-rust', '--server', server, '--fixtures', path.join(inputs, group), '--output', path.join(stage, group));
        }
      } else {
        const capture = semanticCapture(profile.semantic, server, need);
        for (const file of names) await capture(path.join(inputs, file), path.join(stage, file + '.json'));
      }
    }
    const ext = channel === 'semantic' ? '.json' : '.tsv';
    const generated = files(stage);
    const expected = new Set(names.map(name => name + ext));
    if (generated.length !== expected.size || generated.some(file => !expected.has(file))) {
      throw new Error('generated references do not match inputs');
    }
    for (const name of generated) write(path.join(destination, name), fs.readFileSync(path.join(stage, name)));
    console.log(language + '/' + channel + ': ' + generated.length + ' references');
  } finally {
    fs.rmSync(scratch, { recursive: true, force: true });
  }
}

const args = process.argv.slice(2);
const mode = ['--mise', '--managed'].includes(args[0]) ? args.shift() : undefined;
if (!args.length || args.includes('--help')) console.log(help);
else main(args, mode).catch(error => { console.error(error); process.exitCode = 1; });
