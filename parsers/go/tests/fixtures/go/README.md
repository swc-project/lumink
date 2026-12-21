# Go parser fixtures

`cargo test -p lumink-parser-go` reads the checked-in files and
[manifest](manifest.tsv) directly. It needs no Go toolchain, Node.js, benchmark
cache or corpus download.

The 100 files under `src/` are byte-for-byte copies from
[golang/go at 0066243b4935ff7770fb5f9d519495a2cebe15ef](https://github.com/golang/go/tree/0066243b4935ff7770fb5f9d519495a2cebe15ef).
Their original paths, [license](LICENSE) and [patent grant](PATENTS) are preserved.

- 23 inputs follow [Go's TestErrors](https://github.com/golang/go/blob/0066243b4935ff7770fb5f9d519495a2cebe15ef/src/go/parser/error_test.go#L181-L199)
  and cover every top-level `.src` and `.go2` file in `src/go/parser/testdata`.
- 77 complete Go files exercise the grammar in real code. The selection keeps
  `go/parser/parser.go`, `go/token/tree.go`, `go/types/{expr,stmt}.go` and
  the three [strings benchmark inputs](src/strings/). The other 70 favor
  additional token kinds, AST nodes and parent-child combinations in short
  files across different packages. The manifest fixes the exact selection.

## What the tests compare

Every row pins the source SHA-256. For the 87 files accepted by `go/parser`
with object resolution disabled, three further digests cover the following
newline-delimited records. Positions are zero-based UTF-8 byte offsets.

- `go/scanner` emits `start end kind` for physical tokens, including comments
  and explicit semicolons. The end is exclusive. EOF and inserted semicolons
  have no source text and are omitted.
- `go/ast` supplies `kind offset` for the package name, import paths, top-level
  names and function bodies in source order. A body uses its function's name offset.
- Each binary expression contributes the offset of its operator in postorder
  to check precedence and associativity.

For the 13 malformed files the tests check token ranges and recovery into a
following function. The editor may tolerate errors that Go diagnoses. These
checks do not compare diagnostic messages or perform type checking.

## Refreshing the reference

To update the corpus, copy the selected paths from a single Go revision and
update the revision above. From the workspace root, use a Go toolchain built
from that revision to [regenerate the manifest](../../../../../tests/reference/go-parser/main.go).

```sh
fixtures=parsers/go/tests/fixtures/go
go run ./tests/reference/go-parser/main.go "$fixtures" > "$fixtures/manifest.tsv"
cargo test -p lumink-parser-go -p lumink-language-go
```

The generator reports the malformed inputs on stderr. Review changes to the
two suites and the digests before committing. Keep the paths, revisions, byte
lengths and hashes of the three shared samples in
[the benchmark manifest](../../../../../tools/benchmarks/corpus.tsv) in sync.
Recheck the [binding expectations](../../../../../languages/go/tests/conformance/expectations/strings.tsv)
if those bytes change.
