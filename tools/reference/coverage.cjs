const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { argumentsFor, inputFiles, grammarFor, hasSemanticReference, json, sha256, single } = require('./lib/files.cjs');
const { runtime } = require('./capture-lua.cjs');
const profiles = require('../../tests/languages.json');

const syntax = ['tokens', 'nodes', 'pairs'];
const dimensions = [...syntax, 'zed', 'textmate', 'stacks', 'semantic'];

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
  const stacks = new Set();
  function scopes(channel) {
    const ref = read(channel, '.tsv');
    const [header, ...lines] = fs.readFileSync(ref, 'utf8').trimEnd().split('\n');
    if (JSON.parse(header.slice(2)).source.sha256 !== digest) throw new Error('stale ' + ref);
    const scopes = new Set();
    for (const line of lines) {
      const labels = line.split('\t').slice(2);
      for (const label of labels) scopes.add(label);
      if (channel === 'textmate') stacks.add(labels.join(' '));
    }
    return scopes;
  }
  const result = { zed: scopes('zed'), textmate: scopes('textmate'), stacks, semantic: new Set() };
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

// Score each file independently against the existing dialect. An identically
// named file replaces its predecessor and can lose unique coverage.
function compareCandidates(language, existing, candidates) {
  const baselines = new Map();
  for (const [name, group] of Map.groupBy(existing, r => variant(language, r.file))) {
    baselines.set(name, summarize(group));
  }
  return candidates.map(record => {
    const baseline = baselines.get(variant(language, record.file));
    const added = {}, lost = {};
    for (const key of syntax) {
      const features = new Set(record[key]);
      added[key] = [...features].filter(value => !baseline || !Object.hasOwn(baseline.hits[key], value)).sort();
      lost[key] = (baseline?.unique[record.file]?.[key] ?? []).filter(value => !features.has(value));
    }
    return { file: record.file, bytes: record.bytes, recovered: record.recovered, added, lost };
  });
}

function measure(language, grammars, candidates) {
  const root = path.join(__dirname, '../../tests/languages', language);
  const profile = profiles[language];
  const inputs = path.join(root, 'inputs');
  function batch(directory, preview) {
    return inputFiles(directory, profile).map(file => ({ file, path: path.join(directory, file), preview }));
  }
  const sources = candidates && !fs.existsSync(inputs) ? [] : batch(inputs, false);
  if (candidates) sources.push(...batch(candidates, true));
  const records = [], proposed = [];
  for (const [grammar, names] of Map.groupBy(sources, r => grammarFor(language, r.file))) {
    execFileSync(process.execPath, [path.join(__dirname, 'prepare-zed.cjs'), '--language', grammar, '--output', grammars],
      { stdio: ['ignore', 2, 2] });
    const data = JSON.parse(execFileSync('cargo', [
      'run', '--quiet', '--locked', '--manifest-path', path.join(__dirname, 'Cargo.toml'),
      '--features', 'zed', '--bin', 'capture-zed', '--', '--language', grammar,
      '--grammars', grammars, '--coverage', ...names.map(n => n.path),
    ], { maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', 'pipe', 'inherit'] }));
    if (names.length !== data.files.length) throw new Error('incomplete coverage for ' + grammar);
    for (const [i, source] of names.entries()) {
      const { file, preview } = source;
      const record = { file, kinds: data.kinds, ...data.files[i] };
      if (preview) proposed.push({ ...record, bytes: fs.statSync(source.path).size });
      else if (candidates) records.push(record);
      else records.push({ ...record, ...highlights(root, file, hasSemanticReference(profile, file)) });
    }
  }
  if (candidates) return compareCandidates(language, records, proposed);
  const report = summarize(records);
  const variants = Map.groupBy(records, r => variant(language, r.file));
  if (variants.size > 1) {
    report.variants = Object.fromEntries(Array.from(variants, ([name, group]) => [name, summarize(group)]));
  }
  return report;
}

function main(args) {
  if (args.includes('--help')) {
    console.log('mise run coverage [LANGUAGE] [--candidates DIR] [--grammars DIR] [--json]');
    return;
  }
  const selected = args[0]?.startsWith('-') ? undefined : args.shift();
  if (selected && !Object.hasOwn(profiles, selected)) throw new Error('unknown language ' + selected);
  const options = argumentsFor(args, { values: ['grammars', 'candidates'], flags: ['json'] });
  if (options.sources.length) throw new Error('pass at most one language');
  const grammars = path.resolve(single(options, 'grammars', path.join(__dirname, '../../target/reference-grammars')));
  if (options.candidates) {
    if (!selected) throw new Error('select one language for --candidates');
    const proposed = measure(selected, grammars, path.resolve(single(options, 'candidates')));
    if (options.json) return console.log(JSON.stringify(proposed, null, 2));
    console.log('file\tbytes\t+tokens\t+nodes\t+pairs\t-tokens\t-nodes\t-pairs\trecovered');
    for (const { file, bytes, added, lost, recovered } of proposed) {
      const changes = [added, lost].flatMap(group => syntax.map(key => group[key].length));
      console.log([file, bytes, ...changes, recovered].join('\t'));
    }
    return;
  }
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
module.exports = { summarize, variant, compareCandidates };
