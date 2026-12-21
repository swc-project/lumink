# Lua parser fixtures

`cargo test -p lumink-parser-lua` reads the checked-in files and
[manifest](manifest.tsv) directly. Only refreshing the fixtures requires
a C compiler and the upstream archives.

The fixtures come from the [official Lua test suite](https://www.lua.org/tests/).
The [license](LICENSE) preserves the notice in `all.lua`.

- `src/` contains unmodified scripts. A quoted argument to `load` is a string
  in the surrounding program.
- `recovery/` contains malformed chunks extracted from calls to `load` or
  test helpers. File names identify the upstream script and starting line.

## What the tests compare

The manifest pins each input by SHA-256. For accepted scripts the
[reference generator](../../../../../tests/reference/lua-parser/generate.py)
instruments Lua's scanner and parser and compiles each chunk without
executing it. The tests compare digests of the following records using
zero-based UTF-8 byte offsets.

- `tokens` records `start end kind` for physical tokens, including comments.
  The end is exclusive. Integers and floats share the `Number` kind.
- `names` records `role start` for each name. Lua identifies a variable or
  field before parsing its suffixes, so ordinary callees and named function
  targets use the role of their base variable or field.
- `operators` records `Unary start` or `Binary start` after the operands,
  checking precedence and associativity.

For malformed chunks the tests check token boundaries and verify that
the parser recognizes a subsequent local declaration and its use.
Compiler diagnostics may differ.

## Refreshing the reference

Set `LUA_SOURCE_ARCHIVE` and `LUA_TEST_ARCHIVE` to the local paths of the
[Lua source](https://www.lua.org/ftp/) and test suite archives pinned by the
generator. Run from the workspace root.

```sh
python3 tests/reference/lua-parser/generate.py "$LUA_SOURCE_ARCHIVE" "$LUA_TEST_ARCHIVE"
cargo test --locked -p lumink-parser-lua -p lumink-language-lua
```

Review fixture and manifest changes together. Preserve the original line
endings, trailing spaces and any missing final newline.
