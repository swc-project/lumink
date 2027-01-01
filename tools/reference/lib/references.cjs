const fs = require('node:fs');
const path = require('node:path');
const { files, write } = require('./files.cjs');

// Compare the entire channel, including obsolete outputs. Unexpected files
// require review and are never deleted by the generator.
function reconcile(stage, destination, expected, update) {
  const generated = files(stage);
  if (generated.length !== expected.size || generated.some(file => !expected.has(file))) {
    throw new Error('generated references do not match inputs');
  }
  const existing = new Set(fs.existsSync(destination) ? files(destination) : []);
  const obsolete = [...existing].filter(file => !expected.has(file));
  if (obsolete.length) throw new Error('unexpected references in ' + destination + ': ' + obsolete.join(', '));
  const changed = generated.filter(file => !existing.has(file)
    || !fs.readFileSync(path.join(stage, file)).equals(fs.readFileSync(path.join(destination, file))));
  if (!update && changed.length) {
    throw new Error('missing or changed references in ' + destination + ': ' + changed.join(', '));
  }
  for (const file of changed) write(path.join(destination, file), fs.readFileSync(path.join(stage, file)));
  return changed.length;
}

module.exports = { reconcile };
