const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { execFileSync } = require('node:child_process');

const sha256 = bytes => crypto.createHash('sha256').update(bytes).digest('hex');

// Direct invocations with --server must check the same versions as mise tasks.
const versions = new Map();
function toolVersion(name, task) {
  const key = task ? `tasks."ref:${task}".tools."${name}"` : name;
  if (!versions.has(key)) {
    const file = path.resolve(__dirname, '../../../mise.toml');
    versions.set(key, execFileSync('mise', ['config', 'get', '--file', file, key], { encoding: 'utf8' }).trim());
  }
  return versions.get(key);
}

function canStore(bytes) {
  return !bytes.toString('utf8').toLowerCase().includes(String.fromCharCode(111, 120, 99));
}

function write(file, value) {
  const bytes = Buffer.isBuffer(value) ? value : Buffer.from(value);
  if (!canStore(bytes)) {
    throw new Error(`restricted byte sequence in ${file}`);
  }
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, bytes);
}

function writeJson(file, value) {
  write(file, `${JSON.stringify(value, null, 2)}\n`);
}

function json(file) {
  return JSON.parse(fs.readFileSync(file, 'utf8'));
}

function files(directory) {
  return fs.readdirSync(directory, { recursive: true, withFileTypes: true }).filter(entry => entry.isFile())
    .map(entry => path.relative(directory, path.join(entry.parentPath, entry.name))).sort();
}

function inputFiles(directory, profile) {
  const names = files(directory);
  if (!names.length || names.some(file => !profile.extensions.includes(path.extname(file).slice(1)))) {
    throw new Error('empty or unrecognized input in ' + directory);
  }
  return names;
}

// Dialects keep separate inputs even when they share a Zed grammar and query.
const grammarAliases = {
  'bigquery': 'sql',
  'cuda': 'cpp',
  'duckdb': 'sql',
  'ksh': 'bash',
  'mysql': 'sql',
  'objective-cpp': 'objective-c',
  'opencl': 'c',
  'plsql': 'sql',
  'postgresql': 'sql',
  'sh': 'bash',
  'shellsession': 'bash',
  'snowflake': 'sql',
  'sqlite': 'sql',
  'svg': 'xml',
  'tsql': 'sql',
  'xhtml': 'html',
  'xslt': 'xml',
  'zsh': 'bash',
};

function grammarFor(language, file) {
  if (Object.hasOwn(grammarAliases, language)) return grammarAliases[language];
  const ext = path.extname(file);
  if (language === 'json') return ext.slice(1);
  if (language !== 'typescript' || ext === '.ts') return language;
  return ext === '.tsx' ? 'tsx' : 'javascript';
}

function hasSemanticReference(profile, file) {
  return Boolean(profile.semantic) && !Object.hasOwn(profile.semanticUnavailable ?? {}, file.split(path.sep).join('/'));
}

function argumentsFor(args, { values = [], flags = [] } = {}) {
  const options = { sources: [] };
  for (let index = 0; index < args.length; index++) {
    const arg = args[index];
    if (!arg.startsWith('--')) options.sources.push(path.resolve(arg));
    else if (flags.includes(arg.slice(2))) options[arg.slice(2)] = true;
    else if (values.includes(arg.slice(2)) && args[index + 1] && !args[index + 1].startsWith('--')) {
      const key = arg.slice(2);
      (options[key] ??= []).push(args[++index]);
    } else throw new Error(`unknown or incomplete option: ${arg}`);
  }
  return options;
}

function single(options, key, fallback) {
  const values = options[key];
  if (values?.length > 1) throw new Error(`--${key} may only occur once`);
  return values?.[0] ?? fallback;
}

module.exports = { sha256, toolVersion, canStore, write, writeJson, json, files, inputFiles, grammarFor, hasSemanticReference, argumentsFor, single };
