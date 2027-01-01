// Stage complete upstream output before replacing references. Deviations are reviewed separately.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { argumentsFor, inputFiles, grammarFor, hasSemanticReference, single, toolVersion } = require('./lib/files.cjs');
const profiles = require('../../tests/languages.json');

const { reconcile } = require('./lib/references.cjs');
const { parsers, generate } = require('./parser.cjs');
const scanners = Object.keys(require('./pins/textmate.json').scopes);
const help = [
  'mise run reference LANGUAGE|scanners [zed|textmate|parser|semantic] [--check | --update | --output DIR]',
  'Defaults to checking both editor channels. Only --update writes checked-in references.',
  'Preview new inputs with --candidates DIR --output DIR before adding them to the corpus.',
  'Use --grammars DIR to override the cache under target/reference-grammars.',
  'Set VSCODE_APP to reuse matching editor resources, or let the tool fetch built-in grammars.',
  'Set DART_GRAMMAR, TOML_GRAMMAR or GRAPHQL_GRAMMAR for those TextMate channels.',
  'Rust semantic references require --server PATH. Other servers and parser archives use mise.',
].join('\n');

function run(program, ...args) { execFileSync(program, args, { stdio: 'inherit' }); }
function script(file, ...args) { run(process.execPath, path.join(__dirname, file), ...args); }
function cargo(bin, ...args) {
  run('cargo', 'run', '--quiet', '--locked', '--manifest-path', path.join(__dirname, 'Cargo.toml'),
    ...(bin === 'capture-zed' ? ['--features', 'zed'] : []), '--bin', bin, '--', ...args);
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

async function capture(language, channel, parsed, mode) {
  const profile = profiles[language];
  const option = key => single(parsed, key);
  const need = key => {
    const file = option(key);
    if (file) return fs.realpathSync(file);
    if (mode !== '--managed') throw new Error('pass --' + key + ' PATH');
    return key === 'server' ? managedServer(profile.semantic) : executable(key);
  };
  const tests = path.resolve(__dirname, '../../tests/languages', language);
  const destination = path.resolve(option('output') ?? path.join(tests, 'references'), channel);
  if (option('output') && destination.startsWith(path.dirname(tests) + path.sep)) {
    throw new Error('use --update to replace checked-in references');
  }
  const grammars = path.resolve(option('grammars') ?? path.join(__dirname, '../../target/reference-grammars'));
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-capture-'));
  const stage = path.join(scratch, channel);
  try {
    const inputs = path.resolve(option('candidates') ?? path.join(tests, 'inputs'));
    const names = inputFiles(inputs, profile).filter(file => channel !== 'semantic' || hasSemanticReference(profile, file));
    if (!names.length) throw new Error('no inputs for ' + channel);
    if (channel === 'parser') {
      generate(language, inputs, scratch, stage);
    } else if (channel === 'textmate') {
      await require('./textmate.cjs').textmate(language, inputs, names, stage, grammars);
    } else if (channel === 'zed') {
      for (const [name, batch] of Map.groupBy(names, file => grammarFor(language, file))) {
        script('prepare-zed.cjs', '--language', name, '--output', grammars);
        cargo('capture-zed', '--language', name, '--grammars', grammars, '--inputs', inputs,
          '--output', stage, ...batch.map(file => path.join(inputs, file)));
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
    const expected = channel === 'parser' ? new Set(['manifest.tsv']) : new Set(names.map(name => name + ext));
    const changed = reconcile(stage, destination, expected, parsed.update || Boolean(option('output')));
    console.log(language + '/' + channel + ': ' + expected.size + ' references, ' + changed + ' written');
  } finally {
    fs.rmSync(scratch, { recursive: true, force: true });
  }
}

async function main(args) {
  const mode = ['--mise', '--managed'].includes(args[0]) ? args.shift() : undefined;
  if (!args.length || args.includes('--help')) return console.log(help);
  const flags = ['check', 'update'];
  const preset = args[0].startsWith('--') && flags.includes(args[0].slice(2)) ? [args.shift()] : [];
  const selector = args.shift();
  const languages = selector === 'scanners' ? scanners : [selector];
  const channels = args[0] && !args[0].startsWith('--') ? [args.shift()] : ['zed', 'textmate'];
  args.unshift(...preset);
  const parsed = argumentsFor(args, { values: ['output', 'server', 'go', 'grammars', 'candidates'], flags });
  if (parsed.sources.length || [parsed.check, parsed.update, parsed.output].filter(Boolean).length > 1) throw new Error(help);
  if (languages.length > 1 && parsed.output) throw new Error('select one language for --output');
  if (parsed.candidates && !parsed.output) throw new Error('preview candidates with --output DIR');
  const profile = profiles[selector];
  if (selector !== 'scanners' && !Object.hasOwn(profiles, selector)) throw new Error(help);
  for (const channel of channels) {
    const semantic = channel === 'semantic' && profile?.semantic;
    const parser = channel === 'parser' && Object.hasOwn(parsers, selector);
    if (!semantic && !parser && !['textmate', 'zed'].includes(channel)) throw new Error(help);
    if (mode === '--mise' && (parser || (semantic && semantic !== 'rust-analyzer'))) {
      const task = parser ? selector + '-parser' : semantic === 'tsgo' ? 'tsgo' : selector;
      run('mise', 'run', 'ref:' + task, '--', selector, channel, ...args);
      continue;
    }
    for (const language of languages) await capture(language, channel, parsed, mode);
  }
}

if (require.main === module) main(process.argv.slice(2)).catch(error => { console.error(error.message); process.exitCode = 1; });
