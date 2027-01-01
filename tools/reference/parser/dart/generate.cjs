const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { execFileSync } = require('node:child_process');
const { files, sha256, writeJson } = require('../../lib/files.cjs');

const directories = ['pkg/_fe_analyzer_shared/lib'];

function digest(rows) {
  return sha256(rows.map(row => row + '\n').join(''));
}

function sorted(rows) {
  rows.sort(([a, b, c], [x, y, z]) => a - x || b - y || (c < z ? -1 : c > z ? 1 : 0));
  return digest([...new Set(rows.map(row => row.join(' ')))]);
}

function fingerprints(section) {
  const [status, ...records] = section.trimEnd().split(/\r?\n/);
  if (!/^\d+$/.test(status)) throw new Error('missing parser status');
  if (Number(status)) return ['recovery', '-', '-', '-'];
  const leaves = [], names = [], groups = [];
  for (const record of records) {
    const [tag, from, to, kind] = record.split(' ');
    const start = Number(from), end = Number(to);
    if (tag === 'L') {
      // Escape spans split a literal in Lumink. Compare contiguous fragments as one run.
      const last = leaves.at(-1);
      if (kind === 'string' && last?.[1] === start && last[2] === kind) last[1] = end;
      else leaves.push([start, end, kind]);
    } else if (tag === 'D') names.push([start, end]);
    else if (['A', 'T', 'I'].includes(tag)) groups.push([start, end, tag]);
    else throw new Error('unexpected Dart trace: ' + record);
  }
  return ['valid', digest(leaves.map(row => row.join(' '))), sorted(names), sorted(groups)];
}

function manifest(work, inputs) {
  const config = path.join(work, 'package_config.json');
  writeJson(config, { configVersion: 2, packages: [{
    name: '_fe_analyzer_shared', rootUri: pathToFileURL(path.join(work, 'pkg/_fe_analyzer_shared/')).href,
    packageUri: 'lib/', languageVersion: '3.13',
  }] });
  const names = files(inputs);
  const trace = execFileSync(process.env.DART ?? 'dart', [
    '--packages=' + config, path.join(__dirname, 'oracle.dart'), ...names.map(name => path.join(inputs, name)),
  ], { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, env: { ...process.env, DART_SUPPRESS_ANALYTICS: 'true' } });
  const sections = trace.split('FILE ').slice(1);
  if (sections.length !== names.length) throw new Error('incomplete Dart trace');
  const rows = ['path\tsuite\ttokens\tdeclarations\tstructure'];
  for (const [i, name] of names.entries()) rows.push([name, ...fingerprints(sections[i])].join('\t'));
  return rows.join('\n') + '\n';
}

module.exports = { directories, manifest, fingerprints };
