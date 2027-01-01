const fs = require('node:fs');
const path = require('node:path');
const { capture, formatTsv } = require('./capture-vscode.cjs');
const { sha256, write } = require('./lib/files.cjs');

const scopes = {
  css: 'source.css',
  dart: 'source.dart',
  go: 'source.go',
  graphql: 'source.graphql',
  lua: 'source.lua',
  md: 'text.html.markdown',
  php: 'text.html.php',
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
const grammarHashes = {
  dart: 'c3493d9bed2b338e16b05f4c241e8aa2626c3edf0e3625ef5f06edbfe4a1f518',
  graphql: '163350abd98686f1a0c8abfd1c882f2356d480872701a18eab7a1aeb49f694f1',
  toml: '535d51829eee1b852589f501344d88348aa0b8a630285406f004cc51de656a33',
};

async function textmate(language, inputs, names, output) {
  const extras = grammarHashes[language];
  const grammar = [];
  if (extras) {
    const file = process.env[language.toUpperCase() + '_GRAMMAR'];
    if (!file || sha256(fs.readFileSync(file)) !== extras) {
      throw new Error('set ' + language.toUpperCase() + '_GRAMMAR to the pinned grammar file');
    }
    grammar.push(file);
  }
  const root = process.env.VSCODE_APP;
  if (!root) throw new Error('set VSCODE_APP to the Visual Studio Code application resources directory');
  const revision = JSON.parse(fs.readFileSync(path.join(root, 'product.json'))).commit;
  const expectedRevision = '5333c1dd678257d8b3d71cbd683e0923ad2d3d0d';
  if (revision !== expectedRevision) throw new Error('unexpected VS Code revision ' + revision);
  const extensions = path.join(root, 'extensions');
  const extension = language === 'yaml'
    ? [path.join(extensions, 'yaml')]
    : fs.readdirSync(extensions).sort().map(name => path.join(extensions, name))
      .filter(dir => fs.existsSync(path.join(dir, 'package.json')));
  async function captureFile(name) {
    const scope = scopes[path.extname(name).slice(1)];
    if (!scope) throw new Error('unknown TextMate root for ' + name);
    const result = await capture({ scope, input: path.join(inputs, name), extension, grammar });
    write(path.join(output, name + '.tsv'), formatTsv(result));
  }
  for (const name of names) await captureFile(name);
}
module.exports = { textmate };
