const fs = require('node:fs');
const path = require('node:path');
const { github, cachedFile, externalFile, resource, tree, sources } = require('./lib/sources.cjs');
const { capture, formatTsv } = require('./capture-vscode.cjs');
const { json, write } = require('./lib/files.cjs');
const pins = require('./pins/textmate.json');

const scopes = {
  dart: 'source.dart',
  go: 'source.go',
  graphql: 'source.graphql',
  lua: 'source.lua',
  md: 'text.html.markdown',
  php: 'text.html.php',
  py: 'source.python',
  pyi: 'source.python',
  rs: 'source.rust',
  toml: 'source.toml',
  ts: 'source.ts',
  tsx: 'source.tsx',
  js: 'source.js',
  jsx: 'source.js.jsx',
  json: 'source.json',
  jsonc: 'source.json.comments',
  yaml: 'source.yaml',
  yml: 'source.yaml',
};

function builtins(cache, language, root = process.env.VSCODE_APP) {
  const editor = github(pins.editor);
  if (root) {
    const revision = json(path.join(root, 'product.json')).commit;
    if (revision !== editor.revision) throw new Error('unexpected VS Code revision ' + revision);
    const extensions = path.join(root, 'extensions');
    const names = language === 'yaml' ? ['yaml'] : fs.readdirSync(extensions).sort();
    return names.map(name => path.join(extensions, name)).filter(dir => fs.existsSync(path.join(dir, 'package.json')));
  }

  // Discover contributing manifests once. Dependencies and injections are
  // resolved lazily, including those declared by a different extension.
  const index = cachedFile(cache, pins.editor, 'builtin-grammars.json', source => {
    const files = tree(source);
    const dirs = new Set();
    for (const file of files.keys()) {
      const dir = /^(extensions\/[^/]+)\/syntaxes\//u.exec(file)?.[1];
      if (dir && files.has(dir + '/package.json')) dirs.add(dir);
    }
    if (!dirs.size) throw new Error('no built-in grammars found');
    return Buffer.from(JSON.stringify([...dirs].sort()));
  });
  return json(index).filter(dir => language !== 'yaml' || dir === 'extensions/yaml').map(dir => {
    const read = file => resource(cache, pins.editor, path.posix.join(dir, file)).bytes;
    return { manifest: JSON.parse(read('package.json')), directory: dir, read };
  });
}

async function textmate(language, inputs, names, output, cache) {
  const grammar = [];
  const extension = language === 'python' ? [] : builtins(cache, language);
  if (language === 'python') {
    for (const name of pins.python.files) {
      grammar.push(cachedFile(cache, pins.python.source, 'extensions/python/syntaxes/' + name));
    }
  }
  const external = language + '-grammar';
  if (Object.hasOwn(sources.external, external)) grammar.push(externalFile(external));
  // Load just this extension so its injections cannot change unrelated reference suites.
  const extra = pins.extensions[language === 'sparql' ? 'turtle' : language];
  if (extra) {
    const files = extra.files.map(file => cachedFile(cache, extra.source, file));
    const manifest = files.find(file => path.basename(file) === 'package.json');
    if (manifest) extension.push(path.dirname(manifest));
    else grammar.push(...files);
  }
  const rootScope = pins.scopes[language];
  for (const scope of [rootScope, ...(pins.dependencies[language] ?? [])]) {
    const entry = pins.grammars.files[scope];
    if (!entry) continue;
    grammar.push(cachedFile(cache, pins.grammars.source, pins.grammars.directory + entry));
  }
  async function captureFile(name) {
    const scope = rootScope ?? scopes[path.extname(name).slice(1)];
    if (!scope) throw new Error('unknown TextMate root for ' + name);
    const result = await capture({ scope, input: path.join(inputs, name), extension, grammar });
    if (language === 'python' && result.provenance.missingScopes.length) {
      throw new Error('missing Python scopes: ' + result.provenance.missingScopes.join(', '));
    }
    write(path.join(output, name + '.tsv'), formatTsv(result));
  }
  for (const name of names) await captureFile(name);
}
module.exports = { builtins, textmate };
