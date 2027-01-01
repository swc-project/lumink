// Explicit reference setup. Only pinned source files are downloaded; runtime
// libraries and normal tests do not run this command or depend on GitHub CLI.
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { isDeepStrictEqual } = require('node:util');
const { sha256, write, writeJson, json, argumentsFor, single } = require('./lib/files.cjs');

const { github, archive, downloadArchive, tree, contents } = require('./lib/sources.cjs');
const definitions = require('./pins/zed.json');
function definitionFor(pin) {
  const { grammar, archive: name, highlights, injections, ...paths } = pin;
  if (Boolean(grammar) === Boolean(name)) throw new Error('expected one grammar source');
  const { repo: queryRepo, revision: queryRevision } = github(highlights);
  return { ...(name ? archive(name) : github(grammar)), ...paths, queryRepo, queryRevision };
}

function cacheMatches(directory, previous, definition) {
  if (!previous?.files || !previous.files[definition.src + '/parser.c']) return false;
  const { files, ...cached } = previous;
  if (!isDeepStrictEqual(cached, definition)) return false;
  if (Object.keys(definition.queries).some(kind => !files['queries/' + kind + '.scm'])) return false;
  return Object.entries(files).every(([file, hash]) => {
    const local = path.join(directory, file);
    return fs.existsSync(local) && sha256(fs.readFileSync(local)) === hash;
  });
}

function grammarFiles(definition) {
  if (!definition.crate) {
    const blobs = tree(definition);
    return { entries: [...blobs.keys()], read: file => contents(definition, file, blobs.get(file)) };
  }
  // A published crate can outlive its upstream source revision.
  const input = downloadArchive(definition);
  if (sha256(input) !== definition.checksum) throw new Error('published grammar crate checksum mismatch');
  const prefix = definition.crate + '-' + definition.version + '/';
  const names = execFileSync('tar', ['-tzf', '-'], { input, encoding: 'utf8' }).trim().split('\n');
  const entries = names.filter(name => name.startsWith(prefix) && !name.endsWith('/')).map(name => name.slice(prefix.length));
  return {
    entries,
    read: file => execFileSync('tar', ['-xzOf', '-', prefix + file], { input, maxBuffer: 100 * 1024 * 1024 }),
  };
}

function main() {
  const options = argumentsFor(process.argv.slice(2), { values: ['output', 'language'] });
  const output = single(options, 'output');
  if (!output || options.sources.length) throw new Error('usage: prepare-zed.cjs --output DIR [--language NAME]');
  const lock = fs.readFileSync(path.join(__dirname, 'Cargo.lock'), 'utf8');
  const runtime = lock.match(/^name = "tree-sitter"\nversion = "[^"]+"\nsource = "git\+[^"]+#([a-f0-9]{40})"/m)?.[1];
  if (!runtime) throw new Error('source manifest needs runtime and languages');
  const root = path.resolve(output);
  const manifestPath = path.join(root, 'manifest.json');
  const manifest = fs.existsSync(manifestPath) ? json(manifestPath) : { runtime, languages: {} };
  if (manifest.runtime !== runtime) throw new Error('source runtime differs from cache manifest');
  const names = options.language ?? Object.keys(definitions);
  const selected = new Set(names.flatMap(name => [name, ...Object.values(definitions[name]?.injections ?? {})]));
  for (const name of selected) {
    if (!Object.hasOwn(definitions, name)) throw new Error(`unknown language ${name}`);
    const definition = definitionFor(definitions[name]);
    const previous = manifest.languages[name];
    if (cacheMatches(path.join(root, name), previous, definition)) {
      console.log(`${name}: verified cached sources`);
      continue;
    }
    const files = {};
    const { entries, read } = grammarFiles(definition);
    const directories = [definition.src + '/', definition.extra].filter(Boolean);
    const paths = entries.filter(file =>
      directories.some(dir => file.startsWith(dir)) && /\.(?:c|cc|h)$/u.test(file)).sort();
    if (!paths.includes(`${definition.src}/parser.c`)) throw new Error('grammar has no generated parser');
    for (const file of paths) {
      const bytes = read(file);
      write(path.join(root, name, file), bytes);
      files[file] = sha256(bytes);
    }
    for (const [kind, file] of Object.entries(definition.queries)) {
      const bytes = contents(github(definitions[name].highlights), file);
      const destination = `queries/${kind}.scm`;
      write(path.join(root, name, destination), bytes);
      files[destination] = sha256(bytes);
    }
    manifest.languages[name] = { ...definition, files };
    writeJson(manifestPath, manifest);
    console.log(`${name}: pinned C grammar and queries recorded`);
  }
}

if (require.main === module) main();
module.exports = { definitionFor, cacheMatches };
