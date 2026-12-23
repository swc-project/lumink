const { write, sha256 } = require('./files.cjs');

function semantic(file, source, legend, result, profile = {}) {
  const record = { sourceHash: sha256(source), positionEncoding: 'utf-16', ...profile, legend, result: result === null ? null : { data: result.data } };
  // Put each LSP tuple on one line, including diagnostic client profiles.
  const text = JSON.stringify(record, null, 2).replace(/^( *)"data": (\[[\d,\s]+\])/gmu, (_, indent, array) => {
    const data = JSON.parse(array);
    if (data.length % 5) throw new Error('incomplete semantic tuple');
    const rows = [];
    for (let i = 0; i < data.length; i += 5) rows.push(indent + '  ' + data.slice(i, i + 5).join(', '));
    return indent + '"data": [\n' + rows.join(',\n') + '\n' + indent + ']';
  });
  write(file, text + '\n');
}

module.exports = { semantic };
