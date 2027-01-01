// Reference capture only: Cargo tests consume committed output from this script.
const fs = require('node:fs');
const { argumentsFor, single, sha256 } = require('./lib/files.cjs');
const { createRegistry, INITIAL } = require('./lib/textmate.cjs');

function options(args) {
  const parsed = argumentsFor(args, { values: ['scope', 'input', 'format', 'grammar', 'extension'] });
  const result = {
    scope: single(parsed, 'scope'), input: single(parsed, 'input'),
    format: single(parsed, 'format', 'json'),
    grammar: parsed.grammar ?? [], extension: parsed.extension ?? [],
  };
  if (parsed.sources.length || !result.scope || !result.input
      || !['json', 'tsv'].includes(result.format) || !(result.grammar.length + result.extension.length)) {
    throw new Error('usage: capture-vscode.cjs --scope SCOPE --input FILE [--grammar FILE ...] [--extension DIR ...] [--format json|tsv]; grammar or extension is required');
  }
  return result;
}

async function capture(config) {
  const sourceBytes = fs.readFileSync(config.input);
  const source = sourceBytes.toString('utf8');
  if (!Buffer.from(source, 'utf8').equals(sourceBytes)) throw new Error('input is not valid UTF-8');
  const { registry, provenance } = await createRegistry(config);
  try {
    const grammar = await registry.loadGrammar(config.scope);
    if (!grammar) throw new Error(`no grammar found for ${config.scope}`);
    const lines = source.split(/\r\n|\n|\r/);
    const terminators = source.match(/\r\n|\n|\r/g) ?? [];
    const tokens = [];
    let state = INITIAL;
    let lineByteStart = 0;
    for (let index = 0; index < lines.length; index++) {
      const line = lines[index];
      const result = grammar.tokenizeLine(line, state);
      if (result.stoppedEarly) throw new Error(`tokenization stopped on line ${index + 1}`);
      state = result.ruleStack;
      for (const token of result.tokens) {
        tokens.push({
          line: index + 1,
          startIndex: token.startIndex,
          endIndex: token.endIndex,
          byteStart: lineByteStart + Buffer.byteLength(line.slice(0, token.startIndex)),
          byteEnd: lineByteStart + Buffer.byteLength(line.slice(0, Math.min(line.length, token.endIndex))),
          scopes: token.scopes,
        });
      }
      lineByteStart += Buffer.byteLength(line) + Buffer.byteLength(terminators[index] ?? '');
    }

    const metadata = {
      rootScope: config.scope,
      source: { sha256: sha256(sourceBytes), byteLength: sourceBytes.length },
    };
    return { metadata, tokens, provenance: provenance() };
  } finally { registry.dispose(); }
}

function formatTsv({ metadata, tokens }) {
  const lines = [`# ${JSON.stringify(metadata)}`];
  for (const token of tokens) {
    if (token.byteStart < token.byteEnd) {
      lines.push(`${token.byteStart}\t${token.byteEnd}\t${token.scopes.join('\t')}`);
    }
  }
  return lines.join('\n') + '\n';
}

if (require.main === module) {
  const config = options(process.argv.slice(2));
  capture(config).then(({ metadata, tokens, provenance }) => {
    process.stderr.write(`${JSON.stringify(provenance)}\n`);
    if (config.format === 'tsv') {
      process.stdout.write(formatTsv({ metadata, tokens }));
    } else {
      process.stdout.write(`${JSON.stringify({ metadata, tokens }, null, 2)}\n`);
    }
  }).catch(error => {
    process.stderr.write(`${error.stack}\n`);
    process.exitCode = 1;
  });
}

module.exports = { capture, formatTsv };
