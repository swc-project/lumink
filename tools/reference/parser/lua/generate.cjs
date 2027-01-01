const fs = require('node:fs');
const path = require('node:path');
const { execFileSync, spawnSync } = require('node:child_process');
const { files, sha256, write } = require('../../lib/files.cjs');
const { runtime } = require('../../capture-lua.cjs');

const symbols = {
  '+': 'Plus', '-': 'Minus', '*': 'Mul', '/': 'Div', '//': 'IDiv', '..': 'Concat',
  '=': 'Assign', '==': 'Eq', '>=': 'Ge', '<=': 'Le', '~=': 'Ne', '<<': 'Shl', '>>': 'Shr',
  '<': 'Lt', '>': 'Gt', '%': 'Mod', '^': 'Pow', '#': 'Len', '&': 'BitAnd', '|': 'BitOr', '~': 'BitXor',
  '[': 'LeftBracket', ']': 'RightBracket', '(': 'LeftParen', ')': 'RightParen',
  '{': 'LeftBrace', '}': 'RightBrace', ';': 'Semicolon', ':': 'Colon', '::': 'DbColon',
  ',': 'Comma', '.': 'Dot', '...': 'Dots', elseif: 'ElseIf',
};

function inject(source, anchor, replacement, count = 1) {
  const parts = source.split(anchor);
  if (parts.length !== count + 1) throw new Error('unexpected Lua instrumentation site: ' + anchor);
  return parts.join(replacement);
}

const declarations = '#include <stdio.h>\nextern size_t current_offset;\n';

function instrumentLexer(source) {
  const start = source.indexOf('static int llex (');
  let text = inject(source.slice(start), 'static int llex (', declarations + [
    'extern char *source;', 'extern size_t length;', 'static size_t start;',
    'static size_t offset(LexState *ls) {',
    '  return ls->current == EOZ ? length : length - ls->z->n - 1;', '}',
    'static int scan (',
  ].join('\n'));
  text = inject(text, 'for (;;) {\n    switch (ls->current) {',
    'for (;;) {\n    start = offset(ls);\n    switch (ls->current) {');
  for (const [anchor, kind] of [
    ['read_long_string(ls, NULL, sep);', 'LongComment'],
    ['next(ls);  /* skip until end of line (or end of file) */', 'Comment'],
  ]) {
    text = inject(text, anchor, anchor + '\n  printf("token %zu %zu ' + kind + '\\n", start, offset(ls));');
  }
  text = inject(text, 'void luaX_next (', '#include "trace.h"\n\nvoid luaX_next (');
  // Lookahead may already have lexed the token. Publish its start only when consumed.
  return source.slice(0, start) + inject(text, '/* read next token */', '\n  current_offset = start;');
}

function instrumentParser(source) {
  let text = declarations + source;
  for (const [anchor, role] of [
    ['          new_localvar(ls, str_checkname(ls));', 'Parameter'],
    ['    new_localvar(ls, str_checkname(ls));', 'LoopVariable'],
    ['  varname = str_checkname(ls);  /* first variable name */', 'LoopVariable'],
    ['  new_localvar(ls, str_checkname(ls));  /* new local variable */', 'LocalFunction'],
    ['    vidx = new_localvar(ls, str_checkname(ls));', 'Local'],
    ['  TString *varname = str_checkname(ls);', 'Variable'],
    ['    const char *attr = getstr(str_checkname(ls));', 'Attribute'],
    ['      labelstat(ls, str_checkname(ls), line);', 'Label'],
    ["  TString *name = str_checkname(ls);  /* label's name */", 'Goto'],
    ['        codename(ls, &key);', 'Method'],
  ]) {
    text = inject(text, '\n' + anchor, '\n  printf("name ' + role + ' %zu\\n", current_offset);\n' + anchor);
  }
  // recfield uses an unbraced if. The lookahead '=' is already lexed.
  text = inject(text, '\n    codename(ls, &key);',
    ' {\n    printf("name TableKey %zu\\n", current_offset);\n    codename(ls, &key);\n  }');
  text = inject(text, '  luaX_next(ls);  /* skip the dot or colon */',
    "  int method = ls->t.token == ':';\n  luaX_next(ls);\n" +
    '  printf("name %s %zu\\n", method ? "MethodFunction" : "Field", current_offset);');
  text = inject(text, 'luaX_next(ls);  /* skip operator */',
    'size_t op_start = current_offset;\n    luaX_next(ls);', 2);
  for (const [anchor, kind] of [['    luaK_prefix(', 'Unary'], ['    luaK_posfix(', 'Binary']]) {
    text = inject(text, anchor, '    printf("op ' + kind + ' %zu\\n", op_start);\n' + anchor);
  }
  return text;
}

function build(root) {
  for (const [file, instrument] of [['llex.c', instrumentLexer], ['lparser.c', instrumentParser]]) {
    const input = path.join(root, file);
    write(input, instrument(fs.readFileSync(input, 'utf8')));
  }
  const exe = path.join(root, 'trace');
  const units = fs.readdirSync(root).filter(file => file.endsWith('.c') && !['lua.c', 'luac.c'].includes(file));
  execFileSync(process.env.CC ?? 'cc', ['-std=c99', '-I', root, '-I', __dirname,
    path.join(__dirname, 'main.c'), ...units.sort(), '-lm', '-o', exe], { cwd: root });
  return exe;
}

function fingerprints(trace) {
  const streams = { token: [], name: [], op: [] };
  for (const row of trace.split('\n')) {
    if (!row) continue;
    const [group, ...fields] = row.split(' ');
    if (group === 'token') {
      const kind = fields.pop();
      fields.push(symbols[kind] ?? kind[0].toUpperCase() + kind.slice(1));
    }
    streams[group].push(fields.join(' ') + '\n');
  }
  return Object.values(streams).map(rows => sha256(rows.join('')));
}

function reference(exe, inputs, file) {
  if (runtime(file) !== 'Lua 5.4') return ['dialect', '-', '-', '-'];
  const input = fs.readFileSync(path.join(inputs, file));
  const result = spawnSync(exe, [String(input.length)], { input, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
  if (result.status === 1) return ['recovery', '-', '-', '-'];
  if (result.status !== 0) throw result.error ?? new Error(file + ': ' + (result.signal ?? result.stderr));
  return ['valid', ...fingerprints(result.stdout)];
}

function manifest(work, inputs) {
  const exe = build(path.join(work, 'src'));
  const rows = ['path\tsuite\ttokens\tnames\toperators'];
  for (const file of files(inputs)) rows.push([file, ...reference(exe, inputs, file)].join('\t'));
  return rows.join('\n') + '\n';
}

module.exports = { directories: ['src'], manifest, fingerprints, inject };
