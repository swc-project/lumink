"""Compare shared inputs with the official Lua parser without running them."""

import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
INPUTS = HERE.parents[3] / "tests/languages/lua/inputs"
SYMBOLS = dict(zip(
    "+ - * / // .. = == >= <= ~= << >> < > % ^ # & | ~ [ ] ( ) { } ; : :: , . ...".split(),
    ("Plus Minus Mul Div IDiv Concat Assign Eq Ge Le Ne Shl Shr Lt Gt Mod Pow Len "
     "BitAnd BitOr BitXor LeftBracket RightBracket LeftParen RightParen LeftBrace "
     "RightBrace Semicolon Colon DbColon Comma Dot Dots").split(),
))
SYMBOLS["elseif"] = "ElseIf"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def inject(text, anchor, replacement, count=1):
    if text.count(anchor) != count:
        raise ValueError(f"unexpected number of occurrences of {anchor!r}")
    return text.replace(anchor, replacement)


def instrument(root):
    """Add observation points without changing the Lua grammar or scanner."""
    lex = root / "llex.c"
    parser = root / "lparser.c"
    declarations = "#include <stdio.h>\nextern size_t current_offset;\n"
    prefix, scanner = lex.read_text().split("static int llex (")
    text = declarations + r"""
extern char *source;
extern size_t length;
static size_t start;
static size_t offset(LexState *ls) {
  return ls->current == EOZ ? length : length - ls->z->n - 1;
}
static int scan (""" + scanner
    text = inject(text, "for (;;) {\n    switch (ls->current) {",
                  "for (;;) {\n    start = offset(ls);\n    switch (ls->current) {")
    for anchor, kind in [
        ("read_long_string(ls, NULL, sep);", "LongComment"),
        ("next(ls);  /* skip until end of line (or end of file) */", "Comment"),
    ]:
        record = f'printf("token %zu %zu {kind}\\n", start, offset(ls));'
        text = inject(text, anchor, anchor + "\n  " + record)
    text = inject(text, "void luaX_next (", '#include "trace.h"\n\nvoid luaX_next (')
    # llex may have run in luaX_lookahead. Only publish its start on consumption.
    text = inject(text, "/* read next token */", "\n  current_offset = start;")
    lex.write_text(prefix + text)

    text = declarations + parser.read_text()
    for anchor, role in [
        ("          new_localvar(ls, str_checkname(ls));", "Parameter"),
        ("    new_localvar(ls, str_checkname(ls));", "LoopVariable"),
        ("  varname = str_checkname(ls);  /* first variable name */", "LoopVariable"),
        ("  new_localvar(ls, str_checkname(ls));  /* new local variable */", "LocalFunction"),
        ("    vidx = new_localvar(ls, str_checkname(ls));", "Local"),
        ("  TString *varname = str_checkname(ls);", "Variable"),
        ("    const char *attr = getstr(str_checkname(ls));", "Attribute"),
        ("      labelstat(ls, str_checkname(ls), line);", "Label"),
        ("  TString *name = str_checkname(ls);  /* label's name */", "Goto"),
        ("        codename(ls, &key);", "Method"),
    ]:
        record = f'printf("name {role} %zu\\n", current_offset);'
        text = inject(text, "\n" + anchor, f"\n  {record}\n{anchor}")
    # recfield has an unbraced if. The lookahead '=' is already lexed.
    text = inject(text, "\n    codename(ls, &key);",
                  r''' {
    printf("name TableKey %zu\n", current_offset);
    codename(ls, &key);
  }''')
    # fieldsel also handles the final colon of a method definition.
    text = inject(text, "  luaX_next(ls);  /* skip the dot or colon */",
                  r'''  int method = ls->t.token == ':';
  luaX_next(ls);
  printf("name %s %zu\n", method ? "MethodFunction" : "Field", current_offset);''')
    text = inject(text, "luaX_next(ls);  /* skip operator */",
                  "size_t op_start = current_offset;\n    luaX_next(ls);", count=2)
    for instruction, kind in [("luaK_prefix", "Unary"), ("luaK_posfix", "Binary")]:
        anchor = "    " + instruction + "("
        text = inject(text, anchor, f'    printf("op {kind} %zu\\n", op_start);\n' + anchor)
    parser.write_text(text)


def build(root, path):
    with tarfile.open(path) as lua:
        for member in lua:
            name = Path(member.name)
            if name.parent.name == "src" and len(name.parts) == 3 and name.suffix in {".c", ".h"}:
                (root / name.name).write_bytes(lua.extractfile(member).read())
    instrument(root)
    exe = root / "trace"
    units = sorted(p for p in root.glob("*.c") if p.name not in {"lua.c", "luac.c"})
    subprocess.run([os.getenv("CC", "cc"), "-std=c99", "-I", root, "-I", HERE,
                    HERE / "main.c", *units, "-lm", "-o", exe], check=True)
    return exe


def reference(exe, path, data):
    if path.startswith("upstream/lua55/") or path in {
        "dialects/dialect-51.lua", "dialects/dialect-52.lua",
        "dialects/dialect-53.lua", "dialects/dialect-55.lua", "dialects/dialect-jit.lua",
    }:
        return ["dialect", "-", "-", "-"]
    result = subprocess.run([exe, str(len(data))], input=data, stdout=subprocess.PIPE)
    if result.returncode == 1:
        return ["recovery", "-", "-", "-"]
    result.check_returncode()
    streams = {"token": [], "name": [], "op": []}
    for row in result.stdout.decode().splitlines():
        group, record = row.split(" ", 1)
        if group == "token":
            span, kind = record.rsplit(" ", 1)
            if kind in SYMBOLS:
                kind = SYMBOLS[kind]
            elif kind.islower():
                kind = kind.capitalize()
            record = f"{span} {kind}"
        streams[group].append(record + "\n")
    return ["valid", *(digest("".join(stream).encode()) for stream in streams.values())]


def generate(lua_path):
    rows = ["path\tsuite\ttokens\tnames\toperators"]
    with tempfile.TemporaryDirectory() as tmp:
        exe = build(Path(tmp), lua_path)
        for file in sorted(INPUTS.rglob("*.lua")):
            path = file.relative_to(INPUTS).as_posix()
            rows.append("\t".join([path, *reference(exe, path, file.read_bytes())]))
    print("\n".join(rows))


if __name__ == "__main__":
    generate(sys.argv[1])
