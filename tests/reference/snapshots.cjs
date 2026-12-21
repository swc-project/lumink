const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { argumentsFor, single, write } = require('./lib/files.cjs');

const reference = __dirname;
const manifests = path.join(reference, 'Cargo.toml');
const suffixes = {
  go: ['go'],
  graphql: ['graphql'],
  json: ['json', 'jsonc'],
  lua: ['lua'],
  markdown: ['md'],
  php: ['php'],
  python: ['py', 'pyi'],
  rust: ['rs'],
  toml: ['toml'],
  typescript: ['js', 'jsx', 'ts', 'tsx'],
  yaml: ['yaml', 'yml'],
};

const zedGroups = {
  go: [['', ''], ['zed', 'zed']],
  python: [['zed', '']],
  typescript: [['modern', 'modern'], ['roles', 'roles']],
};

const tsgo = {
  current: {
    version: '7.1.0-dev',
    revision: '042e0fb9574980bd67964165df295e629f834fe3',
  },
  published: {
    version: '7.0.0-dev.20260707.2',
    package: '@typescript/native-preview-darwin-arm64',
  },
};

function help() {
  return [
    'Usage: node tests/reference/snapshots.cjs LANGUAGE PRODUCER [options]',
    '',
    'Capture upstream output for files in languages/LANGUAGE/tests/inputs.',
    'Use --output DIR to write to DIR/PRODUCER for review.',
    '',
    'textmate: install dependencies with npm ci --prefix tests/reference --ignore-scripts.',
    '  Set VSCODE_APP to the VS Code resources/app directory. For TOML or GraphQL,',
    '  set TOML_GRAMMAR or GRAPHQL_GRAMMAR to the pinned grammar file.',
    'zed: use --grammars DIR for a reusable grammar cache.',
    '  For PHP run tests/reference/php/prepare.py first.',
    'gopls: pass --go PATH and --server PATH.',
    'luals, rust-analyzer, tombi: pass --server PATH to the pinned producer.',
    'graphql-js: pass --package DIR for the unpacked GraphQL.js package.',
    'tsgo: pass --server PATH and --published-server PATH.',
    '  Build tsc/cmd/tsc at ' + tsgo.current.revision + ' with Go 1.27.3.',
    '  For variants, use ' + tsgo.published.package + '@' + tsgo.published.version + '.',
    'textmate-colors: capture TypeScript textmate and tsgo first.',
    'Python: use pyrefly [--server PATH], textmate or zed [--grammars DIR].',
  ].join('\n');
}

function run(program, ...args) { execFileSync(program, args, { stdio: 'inherit' }); }
function script(file, ...args) { run(process.execPath, path.join(reference, file), ...args); }
function cargo(bin, feature, ...args) {
  run('cargo', 'run', '--quiet', '--locked', '--manifest-path', manifests,
    ...(feature ? ['--features', feature] : []), '--bin', bin, '--', ...args);
}
function names(inputs, groups, language) {
  return groups.flatMap(group => fs.readdirSync(path.join(inputs, group), { withFileTypes: true })
    .filter(entry => entry.isFile() && suffixes[language].includes(path.extname(entry.name).slice(1)))
    .map(entry => path.join(group, entry.name))).sort();
}
function list(dir) {
  return fs.readdirSync(dir, { recursive: true, withFileTypes: true }).filter(entry => entry.isFile())
    .map(entry => path.relative(dir, path.join(entry.parentPath, entry.name))).sort();
}
async function main([language, producer, ...args]) {
  if (language === 'python' && producer !== 'zed') return script('python/snapshots.cjs', producer, ...args);
  if (!Object.hasOwn(suffixes, language)) throw new Error('expected a language directory under languages/');
  const parsed = argumentsFor(args, { values: ['output', 'server', 'go', 'grammars', 'package', 'published-server'] });
  if (parsed.sources.length) throw new Error('inputs are discovered under tests/inputs');
  const option = key => single(parsed, key);
  function need(key) {
    const value = option(key);
    if (!value) throw new Error('pass --' + key + ' PATH for ' + producer);
    return value;
  }
  const tests = path.resolve(reference, '../../languages', language, 'tests');
  const inputs = path.join(tests, 'inputs');
  const destination = path.resolve(option('output') ?? path.join(tests, 'snapshots'), producer);
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-snapshots-'));
  const stage = path.join(scratch, producer);
  fs.mkdirSync(stage);
  try {
    if (producer === 'textmate') {
      const groups = language === 'typescript' ? ['variants', 'syntax', 'modern'] : language === 'markdown' ? ['syntax'] : ['graphql', 'json', 'yaml'].includes(language) ? [''] : ['', 'syntax'];
      await require('./textmate.cjs').textmate(language, inputs, names(inputs, groups, language), stage);
    } else if (producer === 'textmate-colors' && language === 'typescript') {
      require('./typescript-colors.cjs')(tests, names(inputs, ['modern'], language), stage);
    } else if (producer === 'gopls' && language === 'go') {
      script('capture-go.cjs', '--go', need('go'), '--gopls', need('server'), '--output', stage);
    } else if (producer === 'luals' && language === 'lua') {
      script('capture-lua.cjs', '--server', need('server'), '--output', stage);
    } else if (producer === 'tombi' && language === 'toml') {
      script('capture-toml.cjs', '--server', need('server'), '--output', stage);
    } else if (producer === 'rust-analyzer' && language === 'rust') {
      cargo('capture-rust', null, '--server', need('server'), '--output', stage);
    } else if (producer === 'graphql-js' && language === 'graphql') {
      script('capture-graphql-validation.cjs', need('package'), inputs, stage);
    } else if (producer === 'tsgo' && ['typescript', 'json'].includes(language)) {
      const { capture } = require('./capture-typescript.cjs');
      const current = language === 'typescript' && path.resolve(need('server'));
      const published = path.resolve(need('published-server'));
      const builds = [[published, tsgo.published.version]];
      if (current) builds.push([current, tsgo.current.version]);
      for (const [binary, version] of builds) {
        const actual = execFileSync(binary, ['--version'], { encoding: 'utf8' }).trim();
        if (actual !== 'Version ' + version) throw new Error('unexpected TypeScript build: ' + actual);
      }
      const groups = language === 'json' ? [''] : ['variants', 'modern', 'semantic', 'roles'];
      for (const name of names(inputs, groups, language)) {
        const binary = language === 'json' || name.startsWith('variants' + path.sep) ? published : current;
        await capture(binary, path.join(inputs, name), path.join(stage, name + '.json'));
      }
    } else if (producer === 'zed' && language === 'php') {
      run('python3', path.join(reference, 'php/capture.py'), '--output', stage,
        ...names(inputs, [''], language).map(name => path.join(inputs, name)));
    } else if (producer === 'zed') {
      const grammars = option('grammars') ?? path.join(scratch, 'grammars');
      script('prepare-zed.cjs', '--language', language, '--output', grammars);
      for (const [inputGroup, outputGroup] of zedGroups[language] ?? [['', '']]) {
        cargo('capture-zed', 'zed', '--language', language, '--grammars', grammars, '--output', path.join(stage, outputGroup),
          ...names(inputs, [inputGroup], language).map(name => path.join(inputs, name)));
      }
    } else {
      throw new Error('unknown producer ' + producer + ' for ' + language);
    }
    const generated = new Set(list(stage));
    if (!generated.size) throw new Error('no snapshots generated');
    fs.mkdirSync(destination, { recursive: true });
    for (const name of generated) {
      const file = path.join(destination, name);
      const bytes = fs.readFileSync(path.join(stage, name));
      if (!fs.existsSync(file) || !fs.readFileSync(file).equals(bytes)) write(file, bytes);
    }
    const snapshotName = language === 'python' ? /\.pyi?\.tsv$/u : /\.(json|tsv)$/u;
    for (const name of list(destination)) if (snapshotName.test(name) && !generated.has(name)) fs.unlinkSync(path.join(destination, name));
    console.log(language + '/' + producer + ': ' + generated.size + ' snapshots');
  } finally {
    fs.rmSync(scratch, { recursive: true, force: true });
  }
}
const args = process.argv.slice(2);
if (!args.length || args.includes('--help') || args.includes('-h')) {
  console.log(help());
} else main(args).catch(error => { console.error(error); process.exitCode = 1; });
