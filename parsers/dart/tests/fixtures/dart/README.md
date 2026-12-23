# Dart SDK parser fixtures

These files retain their original paths and contents from the
[Dart SDK](https://github.com/dart-lang/sdk).
The [SDK license](../../../licenses/LICENSE-DART-BSD-3-Clause.txt),
[authors](../../../licenses/DART-AUTHORS.txt) and
[analyzer license](pkg/analyzer/LICENSE) accompany the sources.

## What the tests compare

The [parser tests](../../upstream.rs) read the checked-in [manifest](manifest.tsv)
without a Dart installation. Each row pins the source by SHA-256.
For files the SDK parser accepts, the [reference driver](../../../../../tests/reference/dart-parser/oracle.dart)
records tokens, declarations and the opening delimiters of type arguments,
type parameters and string interpolations. The tests compare digests of
these records using UTF-8 byte offsets with an exclusive end. Adjacent
string fragments and escapes count as one run.

For malformed files, the tests check source coverage, balanced groups and
recovery into a function appended after the error. Compiler diagnostics and
type checking are outside the scope of these tests.

## Refreshing the reference

Set `DART_SDK_SRC` to a clean SDK source checkout at the revision pinned by
the [generator](../../../../../tests/reference/dart-parser/generate.py).
Set `DART` if the executable is outside `PATH`. From the workspace root,
generate a candidate manifest and review the differences.

```sh
mkdir -p target
python3 tests/reference/dart-parser/generate.py "$DART_SDK_SRC" > target/dart-manifest.tsv
diff -u parsers/dart/tests/fixtures/dart/manifest.tsv target/dart-manifest.tsv
```

Keep any shared inputs in the [benchmark manifest](../../../../../tools/benchmarks/corpus.tsv)
in sync when updating fixtures.
