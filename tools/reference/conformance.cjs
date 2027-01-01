const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { json } = require('./lib/files.cjs');
const profiles = require('../../tests/languages.json');

// Reuse the same exact comparisons and classifications as the Rust tests.
// Counts of inputs and of individual added/removed records have different units.
function summarize(reports) {
  const totals = {};
  for (const report of Object.values(reports)) {
    for (const [channel, { registered, ...counts }] of Object.entries(report)) {
      const total = totals[channel] ??= {};
      for (const [key, n] of Object.entries({ ...counts, ...registered })) total[key] = (total[key] ?? 0) + n;
    }
  }
  const columns = ['checked', 'exact', 'unregistered', 'obsolete', 'upstream-issue', 'improvement', 'limitation', 'pending'];
  return [
    ['channel', ...columns].join('\t'),
    ...Object.entries(totals).sort(([a], [b]) => a.localeCompare(b)).map(([channel, counts]) =>
      [channel, ...columns.map(key => counts[key] ?? 0)].join('\t')),
  ].join('\n');
}

function main(args) {
  if (args.length > 1 || (args.length && args[0] !== '--json')) throw new Error('usage: mise run conformance [--json]');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'lumink-conformance-'));
  try {
    const result = spawnSync('cargo', ['test', '--locked', '-p', 'lumink-tests', '--lib', '--quiet'], {
      env: { ...process.env, LUMINK_CONFORMANCE_DIR: dir }, stdio: ['ignore', 2, 2],
    });
    if (result.error) throw result.error;
    const reports = {};
    for (const language of Object.keys(profiles)) {
      const file = path.join(dir, language + '.json');
      if (fs.existsSync(file)) reports[language] = json(file);
      else if (!result.status) throw new Error('missing report: ' + language);
    }
    console.log(args.length ? JSON.stringify(reports, null, 2) : summarize(reports));
    process.exitCode = result.status ?? 1;
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

if (require.main === module) main(process.argv.slice(2));
module.exports = { summarize };
