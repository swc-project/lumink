# GraphQL parser benchmarks

The [release runner](main.rs) compares Lumink’s `Graphql` highlighter with
a typed AST and Apollo’s Rowan CST. All three use the same capture and
scope rules. For a breakdown of VS Code scope costs, see the
[synthetic SDL profile](PROFILE.md).

## Run locally

Run from the workspace root with a compatible Cargo lockfile and cached
dependencies. If the worktree has no lockfile, set
`CARGO_RESOLVER_LOCKFILE_PATH` to the main checkout’s `Cargo.lock`.

```sh
INSTA_UPDATE=no cargo test --frozen -p lumink-language-graphql
```

The [comparison script](run.sh) also needs a local directory containing
`fixtures/*.graphql` and the arena parser’s release build in `target/release`.
Pass that directory as `bench`. The cached parser and workspace libraries must
use the same compiler. The script follows the workspace toolchain by default.
Set `RUSTUP_TOOLCHAIN=1.100.0` for a parser built with Rust 1.100.0.

```sh
bench=/tmp/graphql-parser-bench.CQWSng
runner=tools/benchmarks/graphql-events/run.sh
bash "$runner" "$bench" --check
bash "$runner" "$bench" > target/compare/measurements.tsv
bash "$runner" "$bench" --audit languages/graphql/tests/inputs
bash "$runner" "$bench" --audit ~/.cargo/registry/src/*/apollo-parser-0.8.8/test_data/parser/err
```

## Measurement boundaries

The runner checks capture IDs and byte ranges, ordered scope stacks,
styled spans, HTML and ANSI before timing. `--check` stops there.
Rendering, theme preparation and input generation stay outside the timer.

| Mode | Timed work |
| --- | --- |
| `parse` | Checksum of event ranges and roles plus error count, typed AST or CST |
| `zed` / `vscode` | `tokenize_with_syntax` through ordered captures or complete scope runs |
| `style-zed` / `style-vscode` | `Highlighter::highlight_document` through theme composition with GitHub Dark or a nine-selector TextMate theme |

Use the tokenization and styling rows to compare equivalent outputs.
Parse-only results differ in structure, lifetime and diagnostic work.

- **Events** sends UTF-8 byte ranges and grammar roles directly to the selected sink.
- **Fresh arena** and **reset arena** use parser 0.0.10 and allocator 0.163.0.
  The first drops the arena after each document. The second resets and reuses
  it. The [AST adapter](ast.rs) reads punctuation, keywords and comments
  omitted from the tree directly from the source.
- **Apollo** uses parser 0.8.8. The [test adapter](../../../languages/graphql/tests/events/apollo.rs)
  walks the green tree for both highlighting modes. Apollo and Rowan are
  development dependencies.

## Release results

Each sample covers a group of sorted documents, including output destruction.
The runner warms up each variant, calibrates a 100 ms batch and rotates the
starting variant over nine rounds. The TSV includes quartiles and batch counts.

| Group | Documents | UTF-8 bytes |
| --- | ---: | ---: |
| query | 4 executable documents | 1,173 |
| sdl | 10 schema documents | 3,013 |
| mixed | 8 valid Lumink fixtures | 7,525 |
| synthetic | 1 generated schema with 2,000 type definitions | 259,560 |

On Apple M6, macOS 27.2.1, Rust 1.100.0 and LLVM 23.1.5, the native
highlighter achieved **4.34–4.70×** Apollo’s throughput for styled Zed
and **2.43–3.15×** for styled VS Code. The release build used optimization
level 3 and the system allocator. Cells show **median µs per group / MiB/s**.

| Group | Mode | Events | Fresh arena | Reset arena | Apollo |
| --- | --- | ---: | ---: | ---: | ---: |
| query | parse | 1.565 / 714.69 | 3.351 / 333.87 | 3.273 / 341.77 | 20.904 / 53.51 |
| query | zed | 2.628 / 425.67 | 5.192 / 215.47 | 5.124 / 218.31 | 23.539 / 47.52 |
| query | vscode | 7.765 / 144.06 | 10.497 / 106.57 | 10.395 / 107.61 | 29.190 / 38.32 |
| query | style-zed | 5.892 / 189.86 | 8.568 / 130.56 | 8.449 / 132.40 | 27.064 / 41.33 |
| query | style-vscode | 15.014 / 74.51 | 17.837 / 62.72 | 17.828 / 62.75 | 36.510 / 30.64 |
| sdl | parse | 3.064 / 937.71 | 6.653 / 431.88 | 6.510 / 441.39 | 40.688 / 70.62 |
| sdl | zed | 5.396 / 532.56 | 10.862 / 264.54 | 10.660 / 269.55 | 48.952 / 58.70 |
| sdl | vscode | 15.649 / 183.61 | 21.779 / 131.94 | 21.639 / 132.79 | 61.671 / 46.59 |
| sdl | style-zed | 13.839 / 207.63 | 19.749 / 145.49 | 19.882 / 144.52 | 60.014 / 47.88 |
| sdl | style-vscode | 32.437 / 88.59 | 38.838 / 73.98 | 38.924 / 73.82 | 84.451 / 34.02 |
| mixed | parse | 10.190 / 704.24 | 22.632 / 317.09 | 22.602 / 317.51 | 143.902 / 49.87 |
| mixed | zed | 16.830 / 426.42 | 36.514 / 196.54 | 36.204 / 198.22 | 168.174 / 42.67 |
| mixed | vscode | 53.004 / 135.39 | 72.110 / 99.52 | 72.559 / 98.90 | 212.837 / 33.72 |
| mixed | style-zed | 36.295 / 197.72 | 54.840 / 130.86 | 54.577 / 131.49 | 170.441 / 42.11 |
| mixed | style-vscode | 89.923 / 79.81 | 108.011 / 66.44 | 107.524 / 66.74 | 222.166 / 32.30 |
| synthetic | parse | 268.427 / 922.17 | 523.796 / 472.58 | 517.366 / 478.45 | 2998.905 / 82.54 |
| synthetic | zed | 393.485 / 629.08 | 791.965 / 312.56 | 816.161 / 303.29 | 3743.772 / 66.12 |
| synthetic | vscode | 954.441 / 259.35 | 1373.822 / 180.18 | 1353.418 / 182.90 | 4210.917 / 58.78 |
| synthetic | style-zed | 887.132 / 279.03 | 1286.801 / 192.37 | 1279.034 / 193.53 | 4158.733 / 59.52 |
| synthetic | style-vscode | 1399.539 / 176.87 | 1783.608 / 138.78 | 1776.664 / 139.33 | 4402.826 / 56.22 |

## Recovery audit

`--audit` compares every `.graphql` file in one directory against Apollo.
It aligns captures and scope runs by starting byte and reports missing
rows, changed ranges and changed roles. It checks error presence separately.

Across 234 local inputs both parsers agreed on which documents had errors.
The 146 comparison fixtures matched on all 281,689 captures and 503,516
scope runs. Highlighting differed on 12 of 24 editing examples and 5 of
64 malformed Apollo fixtures. The five cases account for 63 differing
capture rows and 96 differing scope runs.

| Apollo fixture | Recovery behavior | Intact byte ranges |
| --- | --- | --- |
| 0034 | End the broken string at the line break and resume at the type definition. | `111..236` |
| 0035 | Reserve the closing brace for the outer argument object. | `83..116` |
| 0036 | Keep the unfinished URL together and preserve the type’s closing brace. | `111..112` |
| 0044 | Retain list brackets and the following directive at their source offsets. | `22..59`, `64..69` |
| 0067 | Group invalid type characters without consuming the following fields. | `26..28`, `36..47` |

The intact ranges matched all 58 captures and 87 scope runs from Apollo
on repaired inputs of the same byte length. The [recovery tests](../../../languages/graphql/tests/events.rs)
and [editing tests](../../../languages/graphql/tests/events/edits.rs) use this
method to check that later tokens keep their roles and original positions.
