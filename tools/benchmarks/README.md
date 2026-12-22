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

The [CodSpeed workflow](../../.github/workflows/codspeed.yml) runs both
instruments so their results appear in one report. The `profile-perf` job
estimates CPU cost on a GitHub-hosted x86_64 runner. Walltime measures elapsed
time on dedicated x86_64 and arm64 Macro Runners. GitHub-hosted runners fetch
the inputs and compile the binaries for both instruments.

| Trigger | CPU simulation | Walltime |
| --- | --- | --- |
| Pull request | Affected targets | Affected targets with the `Codspeed` label |
| Push to `main` | All targets | — |
| Hourly on `main` when a refresh is needed | All targets | All targets |
| Manual CodSpeed run | All targets | All targets |

For a pull request, the [target selector](../../.github/scripts/codspeed-changes.mjs)
compares GitHub's test merge commit with its first parent and follows workspace
dependencies. [CodSpeed](https://codspeed.io/docs/features/understanding-the-metrics#baseline-report-selection)
compares the test merge against the latest report on the target branch. That
report can predate the first parent.

CodSpeed keeps separate reports for different workflow runs on the same
commit. A complete baseline requires a single run with successful CPU simulation,
x86_64 walltime and arm64 walltime. The [hourly check](../../.github/scripts/codspeed-baseline.mjs)
skips all measurements if no changes since the last complete scheduled or manual
run affect benchmarks. Walltime builds run alongside simulation. The paid Macro
Runners start only after both builds and simulation succeed.

CodSpeed must be enabled for the repository, and the organization must allow
access to the Macro Runners.

## Paired wall time

To verify a change on the same machine, manually run
[Paired Wall Time](../../.github/workflows/paired-walltime.yml) with a `base`
and a `head` branch, tag or full commit SHA. The workflow compares exactly
those two revisions. Both builds use the head revision's Rust toolchain and
embed their own verified samples. Each architecture runs both versions in one
job. Only cases present in both builds with matching input hashes are compared.

The default `targets` value of `affected` uses the CodSpeed selector. Use
`all` or a comma-separated target list to override it. For example, set
`targets` to `typescript` and `filter` to `json/large/compose` for one case.
Use an explicit target for an identical-revision check. Six rounds of all
294 cases require about three hours per architecture just for warm-up and
sampling.

Each pair runs back to back, alternating which revision goes first over an
even number of rounds (default 6). The job summary reports a change when all
rounds agree on direction and the median head/base ratio of Criterion median
times differs from 1 by at least 2%. The `paired-walltime-<arch>` artifact
contains all measurements in `results.json` and the summary in `summary.md`.
Performance changes alone do not fail the job.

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
