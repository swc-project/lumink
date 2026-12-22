"""Regenerate offline Lua fixtures from the two official 5.4.8 archives."""

import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

HERE = Path(__file__).resolve().parent
FIXTURES = HERE.parents[2] / "parsers/lua/tests/fixtures/lua"
LUA = "4f18ddae154e793e46eeab727c59ef1c0c0c2b744e7b94219710d76f530629ae"
TESTS = "9581d5a7c39ffbf29b8ccde2709083c380f7bbddbd968dcb15712d2f2e33f4e5"
FILES = (
    "attrib", "bitwise", "calls", "closure", "code", "constructs",
    "events", "goto", "literals", "locals", "utf8", "vararg",
)
# Literal chunks passed to load or a test helper. No escapes need decoding.
ERRORS = [
    ("constructs", 403, "for x do"),
    ("constructs", 404, "x:call"),
    ("errors", 53, "table.unpack({}, 1, n=2^30)"),
    ("errors", 61, "function a (... , ...) end"),
    ("errors", 66, "  local a = {4\n\n"),
    ("errors", 613, "while << do end"),
    ("errors", 630, "a = "),
    ("literals", 301, "a = (3,4)"),
    ("literals", 329, "a = 'non-ending string"),
    ("literals", 332, "a = [=x]"),
]
SYMBOLS = dict(zip(
    "+ - * / // .. = == >= <= ~= << >> < > % ^ # & | ~ [ ] ( ) { } ; : :: , . ...".split(),
    ("Plus Minus Mul Div IDiv Concat Assign Eq Ge Le Ne Shl Shr Lt Gt Mod Pow Len "
     "BitAnd BitOr BitXor LeftBracket RightBracket LeftParen RightParen LeftBrace "
     "RightBrace Semicolon Colon DbColon Comma Dot Dots").split(),
))
SYMBOLS["elseif"] = "ElseIf"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def archive(path, expected):
    if digest(Path(path).read_bytes()) != expected:
        raise ValueError(f"unexpected archive hash for {path}")
    return tarfile.open(path)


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
    with archive(path, LUA) as lua:
        for member in lua:
            name = Path(member.name)
            if name.parent == Path("lua-5.4.8/src") and name.suffix in {".c", ".h"}:
                (root / name.name).write_bytes(lua.extractfile(member).read())
    instrument(root)
    exe = root / "trace"
    units = sorted(p for p in root.glob("*.c") if p.name not in {"lua.c", "luac.c"})
    subprocess.run([os.getenv("CC", "cc"), "-std=c99", "-I", root, "-I", HERE,
                    HERE / "main.c", *units, "-lm", "-o", exe], check=True)
    return exe


def cases(suite):
    def read(name):
        return suite.extractfile(f"lua-5.4.8-tests/{name}.lua").read()

    for name in FILES:
        yield f"src/{name}.lua", read(name), "valid"
    for name, line, chunk in ERRORS:
        data = chunk.encode()
        tail = read(name).split(b"\n", line - 1)[-1]
        start = tail.find(data)
        if start < 0 or b"\n" in tail[:start]:
            raise ValueError(f"missing chunk at {name}:{line}")
        yield f"recovery/{name}-{line}.lua", tail[start:start + len(data)], "recovery"


def reference(exe, path, data, suite):
    result = subprocess.run([exe, str(len(data))], input=data, stdout=subprocess.PIPE)
    if result.returncode != int(suite == "recovery"):
        raise ValueError(f"unexpected compiler status {result.returncode} for {path}")
    if suite == "recovery":
        return ["-"] * 3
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
    print(path, *(f"{len(v)} {k}" for k, v in streams.items()))
    return [digest("".join(stream).encode()) for stream in streams.values()]


def generate(lua_path, tests_path):
    rows = ["path\tsuite\tsource\ttokens\tnames\toperators"]
    with tempfile.TemporaryDirectory() as tmp, archive(tests_path, TESTS) as suite:
        exe = build(Path(tmp), lua_path)
        for path, data, group in cases(suite):
            data.decode("utf-8")
            hashes = reference(exe, path, data, group)
            target = FIXTURES / path
            target.parent.mkdir(exist_ok=True, parents=True)
            target.write_bytes(data)
            rows.append("\t".join([path, group, digest(data), *hashes]))
    (FIXTURES / "manifest.tsv").write_text("\n".join(rows) + "\n")


if __name__ == "__main__":
    generate(*sys.argv[1:])
