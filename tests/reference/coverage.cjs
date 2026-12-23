const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { argumentsFor, files, grammarFor, hasSemanticReference, json, sha256, single } = require('./lib/files.cjs');
const { runtime } = require('./capture-lua.cjs');
const profiles = require('../languages.json');

const dimensions = ['tokens', 'nodes', 'pairs', 'zed', 'textmate', 'semantic'];

function variant(language, file) {
  if (language === 'lua') return runtime(file);
  if (['typescript', 'json', 'python'].includes(language)) return path.extname(file);
  return language;
}

function highlights(root, file, semantic) {
  const digest = sha256(fs.readFileSync(path.join(root, 'inputs', file)));
  function read(channel, ext) {
    return path.join(root, 'references', channel, file + ext);
  }
  function scopes(channel) {
    const ref = read(channel, '.tsv');
    const [header, ...lines] = fs.readFileSync(ref, 'utf8').trimEnd().split('\n');
    if (JSON.parse(header.slice(2)).source.sha256 !== digest) throw new Error('stale ' + ref);
    return new Set(lines.flatMap(line => line.split('\t').slice(2)));
  }
  const result = { zed: scopes('zed'), textmate: scopes('textmate'), semantic: new Set() };
  if (semantic) {
    const ref = read('semantic', '.json');
    const record = json(ref);
    if (record.sourceHash !== digest) throw new Error('stale ' + ref);
    const data = record.result?.data ?? [];
    for (let i = 3; i < data.length; i += 5) result.semantic.add(record.legend.tokenTypes[data[i]]);
  }
  return result;
}

// Count files, so repeated occurrences in one file cannot hide its sole contribution.
function summarize(records) {
  const counts = {};
  const hits = {};
  const unique = Object.fromEntries(records.map(r => [r.file, {}]));
  for (const key of dimensions) {
    const frequency = new Map();
    const byFile = records.map(r => new Set(r[key]));
    for (const features of byFile) {
      for (const value of features) frequency.set(value, (frequency.get(value) ?? 0) + 1);
    }
    counts[key] = frequency.size;
    hits[key] = Object.fromEntries([...frequency.keys()].sort().map(name => [name, frequency.get(name)]));
    for (const [i, r] of records.entries()) {
      unique[r.file][key] = [...byFile[i]].filter(value => frequency.get(value) === 1).sort();
    }
  }
  const kinds = new Set();
  for (const vocabulary of new Set(records.map(r => r.kinds))) {
    for (const kind of vocabulary) kinds.add(kind);
  }
  const missing = [...kinds].filter(kind => !Object.hasOwn(hits.nodes, kind)).sort();
  const recovered = records.filter(r => r.recovered).map(r => r.file);
  return { files: records.length, ...counts, missing, recovered, hits, unique };
}

function measure(language, grammars) {
  const root = path.join(__dirname, '../languages', language);
  const profile = profiles[language];
  const inputs = path.join(root, 'inputs');
  const records = [];
  for (const [grammar, names] of Map.groupBy(files(inputs), f => grammarFor(language, f))) {
    execFileSync(process.execPath, [path.join(__dirname, 'prepare-zed.cjs'), '--language', grammar, '--output', grammars],
      { stdio: ['ignore', 2, 2] });
    const data = JSON.parse(execFileSync('cargo', [
      'run', '--quiet', '--locked', '--manifest-path', path.join(__dirname, 'Cargo.toml'),
      '--features', 'zed', '--bin', 'capture-zed', '--', '--language', grammar,
      '--grammars', grammars, '--coverage', ...names.map(n => path.join(inputs, n)),
    ], { maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', 'pipe', 'inherit'] }));
    if (names.length !== data.files.length) throw new Error('incomplete coverage for ' + grammar);
    for (const [i, file] of names.entries()) {
      const labels = highlights(root, file, hasSemanticReference(profile, file));
      records.push({ file, kinds: data.kinds, ...data.files[i], ...labels });
    }
  }
  const report = summarize(records);
  const variants = Map.groupBy(records, r => variant(language, r.file));
  if (variants.size > 1) {
    report.variants = Object.fromEntries(Array.from(variants, ([name, group]) => [name, summarize(group)]));
  }
  return report;
}

function main(args) {
  if (args.includes('--help')) {
    console.log('mise run coverage [LANGUAGE] [--grammars DIR] [--json]');
    return;
  }
  const selected = args[0]?.startsWith('-') ? undefined : args.shift();
  if (selected && !Object.hasOwn(profiles, selected)) throw new Error('unknown language ' + selected);
  const options = argumentsFor(args, { values: ['grammars'], flags: ['json'] });
  if (options.sources.length) throw new Error('pass at most one language');
  const grammars = path.resolve(single(options, 'grammars', path.join(__dirname, '../../target/reference-grammars')));
  const report = {};
  if (!options.json) console.log(['suite', 'files', ...dimensions, 'recovered'].join('\t'));
  function show(name, stats) {
    console.log([name, stats.files, ...dimensions.map(key => stats[key]), stats.recovered.length].join('\t'));
  }
  for (const language of selected ? [selected] : Object.keys(profiles)) {
    const stats = measure(language, grammars);
    report[language] = stats;
    if (options.json) continue;
    show(language, stats);
    for (const [name, group] of Object.entries(stats.variants ?? {})) show('  ' + name, group);
  }
  if (options.json) console.log(JSON.stringify(report, null, 2));
}

if (require.main === module) main(process.argv.slice(2));
module.exports = { summarize, variant };
