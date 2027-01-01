// Decode complete reference streams without depending on Lumink classifications.
const tokenTypes = 'namespace type class enum interface struct typeParameter parameter variable property enumMember event function method macro keyword modifier comment string number regexp operator decorator'.split(' ');
const tokenModifiers = 'declaration definition readonly static deprecated abstract async modification documentation defaultLibrary'.split(' ');

function linePositions(source, encoding, clampToLine) {
  if (!['utf-8', 'utf-16', 'utf-32'].includes(encoding)) throw new Error(`unsupported encoding: ${encoding}`);
  const lines = [];
  let byte = 0;
  // Preserve source bytes and both CRLF characters. Protocol lines use CR/LF.
  for (const raw of source.match(/[^\r\n]*(?:\r\n|\r|\n|$)/gu)) {
    if (!raw && lines.length && !/[\r\n]$/u.test(source)) continue;
    const text = clampToLine ? raw.replace(/[\r\n]+$/u, '') : raw;
    const offsets = new Map([[0, byte]]);
    let units = 0;
    let end = byte;
    for (const char of text) {
      const bytes = Buffer.byteLength(char);
      units += encoding === 'utf-8' ? bytes : encoding === 'utf-16' ? char.length : 1;
      end += bytes;
      offsets.set(units, end);
    }
    lines.push({ offsets, units, end });
    byte += Buffer.byteLength(raw);
  }
  return lines;
}

function decode(source, data, legend, encoding, { clampToLine = false, multiline = false, allowEmpty = false } = {}) {
  if (!Array.isArray(data) || data.length % 5) throw new Error('expected complete five-value semantic tuples');
  const lines = linePositions(source, encoding, clampToLine);
  const absoluteUnits = new Map();
  const absoluteBytes = new Map();
  if (multiline) {
    let units = 0;
    let bytes = 0;
    absoluteUnits.set(0, 0);
    absoluteBytes.set(0, 0);
    for (const char of source) {
      const size = Buffer.byteLength(char);
      units += encoding === 'utf-8' ? size : encoding === 'utf-16' ? char.length : 1;
      bytes += size;
      absoluteUnits.set(bytes, units);
      absoluteBytes.set(units, bytes);
    }
  }
  const result = [];
  let line = 0;
  let column = 0;
  for (let index = 0; index < data.length; index += 5) {
    const tuple = data.slice(index, index + 5);
    if (tuple.some(n => !Number.isInteger(n) || n < 0 || n > 0xffffffff)) throw new Error(`invalid tuple at ${index}`);
    const [deltaLine, deltaColumn, length, kind, bits] = tuple;
    line += deltaLine;
    column = deltaLine ? deltaColumn : column + deltaColumn;
    const row = lines[line];
    const start = row?.offsets.get(column);
    const end = multiline ? absoluteBytes.get(absoluteUnits.get(start) + length)
      : clampToLine && row && column + length > row.units ? row.end : row?.offsets.get(column + length);
    if (start === undefined || end === undefined || end < start || (!allowEmpty && end === start)) throw new Error(`invalid source range at tuple ${index / 5}`);
    if (kind >= legend.tokenTypes.length || bits >= 2 ** legend.tokenModifiers.length) throw new Error('tuple exceeds advertised legend');
    result.push({ start, end, type: legend.tokenTypes[kind], modifiers: legend.tokenModifiers.filter((_, bit) => Math.floor(bits / 2 ** bit) % 2) });
  }
  return result;
}

module.exports = { decode, tokenTypes, tokenModifiers };
