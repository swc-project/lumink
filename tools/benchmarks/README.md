# Highlighting benchmarks

Run these commands from the workspace root. The first command uses `curl` to
populate `target/benchmark-inputs`. Subsequent runs verify and reuse the files.
The tests and benchmarks themselves are offline.

```sh
cargo run -p lumink-benchmarks --example fetch_corpus
cargo test -p lumink-benchmarks --features all-languages --test pipeline -- --include-ignored
cargo bench -p lumink-benchmarks --features all-languages --bench wall_time
```

## Inputs

[The manifest](corpus.tsv) pins one complete UTF-8 file per language and size
to its original repository, commit, path, byte length and SHA-256. Each phase
reads the same bytes, including line endings. The three Go samples come from the
[parser fixtures](../../parsers/go/tests/fixtures/go/src/strings/). The
Kubernetes manifest comes from `fixtures/yaml`. Both are checked in.

For Go alone, skip the download and run these commands directly.

```sh
cargo test -p lumink-benchmarks --features go --test pipeline -- --exact go
cargo bench -p lumink-benchmarks --features go --bench wall_time -- go/
```

| Size | Input bytes in KiB | Purpose |
| --- | --- | --- |
| small | 1 to under 4 | Short snippets and fixed per-call costs |
| medium | 6 to under 18 | Typical modules, manifests and documentation |
| large | 20 to under 100 | Throughput on substantial files |

Each file is a different workload. Compare revisions on the same file. A
single file in each band gives limited evidence about scaling.

The 45 files cover 15 languages and variants. The manifest and language
profiles are checked without downloading data. The opt-in corpus tests
exercise the adapter contracts with debug assertions, compare raw and ordered
tokens, and check staged composition against the public API and HTML.

## Measurement boundaries

| Name | Timed work |
| --- | --- |
| `collect/syntax_only/zed` | Source to raw captures via `Language::collect_tokens` |
| `collect/syntax_only/vscode` | Source to raw scope stacks via `Language::collect_vscode_tokens` |
| `collect/combined/zed` | Source to raw captures and semantic tokens |
| `collect/semantic_only` | Source to the semantic-only coloring stream via `Language::collect_tokens` |
| `compose/syntax_only/zed` | Ordered tokens to `StyledDocument` via `PreparedTheme::compose_document` |
| `highlight/syntax_only/zed` | Source through collection, ordering and composition via `Highlighter::highlight_document` |
| `e2e/syntax_only/zed` | Source through `highlight_document` and `render_html` to a complete HTML string |
| `highlight_html/syntax_only/zed` | Source to the same HTML via `Highlighter::highlight_html`, without storing styled spans |

The two semantic collection cases require a semantic-only coloring mode and
a nonempty semantic legend. Go, Lua, Rust and TOML qualify. Markdown and YAML
advertise the mode with an empty legend. The other adapters do not advertise
it. This gives 45 × 6 + 12 × 2 = 294 cases.

Collection excludes core ordering, theme preparation and rendering. The VS
Code case needs no theme. All styled output uses the built-in Zed GitHub Dark
theme and `SyntaxOnly`. The highlighter, prepared theme and the ordered tokens
for `compose` are created before timing. The wall time runner warms the
HTML tag cache during calibration. Gungraun includes tag preparation on
the first call. Each measurement runs independently.

## Wall time

The default features cover Markdown, JSON, JSONC and the four TypeScript-family variants.
Enable one or more additional language features or `all-languages`. Use a
substring filter to select cases. `--list` also works before fetching inputs.

```sh
cargo bench -p lumink-benchmarks --features all-languages --bench wall_time -- --list
cargo bench -p lumink-benchmarks --features rust --bench wall_time -- rust/large/
cargo bench -p lumink-benchmarks --features all-languages --bench wall_time -- collect/syntax_only/vscode
```

The tab-separated output reports input bytes, milliseconds per call and
decimal MB/s of source. After warming up, each case doubles its batch size
until a batch takes at least 3 ms and reports the median of nine fresh batches.
Each iteration drops its output inside the loop to bound memory use.

## CodSpeed

The `codspeed` feature builds one Criterion target for each language crate:
`go`, `graphql`, `lua`, `markdown`, `php`, `python`, `rust`, `toml`, `typescript`
and `yaml`. The `typescript` target measures the six TypeScript-family variants.
Each target times the same operations on the same samples as the wall time
runner. Criterion uses the architecture as a parameter, so the CodSpeed report
on GitHub shows the full case name, for example
`rust/large/highlight_html/syntax_only/zed[x86_64]` or
`rust/large/highlight_html/syntax_only/zed[aarch64]`. Local Criterion filters
use the slash-separated ID `<language>/<size>/<operation>/<arch>`.

The build script embeds the samples in the binaries, because CI builds them on
one machine and runs them on another. Fetch the inputs before the build.
Without CodSpeed, the targets run as ordinary Criterion benchmarks:

```sh
cargo run -p lumink-benchmarks --example fetch_corpus
cargo bench -p lumink-benchmarks --features codspeed --bench rust
```

The [CodSpeed workflow](../../.github/workflows/codspeed.yml) measures these
targets on CodSpeed Macro Runners for x86_64 and arm64. GitHub-hosted runners
fetch the inputs and build the benchmarks, so the Macro Runners only run them.
A pull request runs the workflow when it has the `Codspeed` label, and measures
only the targets that the change can affect. See
[codspeed-changes.mjs](../../.github/scripts/codspeed-changes.mjs) for the
rules. An hourly scheduled run on `main` refreshes the baseline of both
architectures when `main` has benchmark-affecting commits since the last
complete baseline. A manual run measures every target. CodSpeed must be enabled
for the repository, and the runner group of the organization must allow the
repository to use Macro Runners.

## CPU instructions and allocations

On Linux with Valgrind and `gungraun-runner` 0.20.1 installed, run the
same workload matrix under Callgrind and DHAT. The `embedded` target separately
measures Markdown with TOML and Rust guests on the three Cargo Book chapters.
The regular Markdown cases only highlight the host.

```sh
cargo bench -p lumink-benchmarks --features profile --bench gungraun -- --allow-aslr=yes
cargo bench -p lumink-benchmarks --features profile --bench embedded -- --allow-aslr=yes
```

Callgrind reports simulated instructions (`Ir`). DHAT reports allocated
bytes, block count and live bytes at peak. Gungraun drops returned values
outside the measured function. Use the same architecture, compiler and
profiler flags on both revisions. One run per revision suffices for a
deterministic instruction count.
