const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const { sha256, write } = require('../lib/files.cjs');

async function textmate(inputs, names, stage, scratch, grammars) {
  const { capture, formatTsv } = require('../capture-vscode.cjs');
  const pin = require('./textmate.pin.json');
  const grammar = [];
  for (const [name, hash] of Object.entries(pin.compactJsonSha256)) {
    const resource = `repos/microsoft/vscode/contents/extensions/python/syntaxes/${name}?ref=${pin.revision}`;
    const bytes = grammars ? fs.readFileSync(path.join(grammars, name))
      : execFileSync('gh', ['api', '-H', 'Accept: application/vnd.github.raw+json', resource]);
    // The editor ships the same grammar as compact JSON.
    const compact = JSON.stringify(JSON.parse(bytes));
    assert.equal(sha256(compact), hash, name);
    const file = path.join(scratch, name);
    write(file, compact);
    grammar.push(file);
  }
  for (const name of names) {
    const result = await capture({ scope: 'source.python', input: path.join(inputs, name), grammar, extension: [] });
    assert.deepEqual(result.provenance.missingScopes, [], name);
    write(path.join(stage, `${name}.tsv`), formatTsv(result));
  }
}

module.exports = { textmate };
