# Highlighting benchmarks

Run the commands from the workspace root. List the available cases before
downloading inputs. Use a substring of a case name to narrow a run.

```sh
cargo bench -p lumink-benchmarks --features all-languages --bench wall_time -- --list
cargo run -p lumink-benchmarks --example fetch_corpus
cargo bench -p lumink-benchmarks --features all-languages --bench wall_time -- rust/large/
```

Only `fetch_corpus` downloads missing inputs. The runners verify the source
bytes, including line endings, against `corpus.tsv`. To work offline with
a checked-in parser fixture, select the language directly.

```sh
cargo bench -p lumink-benchmarks --no-default-features --features go --bench wall_time -- go/
```

## Choosing a measurement

- `collect` measures raw language output before ordering and styling.
- `compose` reuses ordered tokens and a prepared theme.
- `highlight` collects tokens and produces a styled document.
- `e2e` includes rendering that document as HTML. `highlight_html` streams
  HTML directly, so the two cases expose the cost of retaining styled spans.

The wall time runner warms each case and drops its result inside the timed
loop. It reports the median time per call and source throughput in MB/s.

## Comparing revisions

Use the same inputs, architecture, toolchain, and profiler settings for
both revisions. The paired wall time workflow alternates the run order on
one machine and compares only cases with identical input bytes.

CodSpeed embeds the corpus at build time. Fetch the full corpus before
building any target with the `codspeed` feature.

```sh
cargo bench -p lumink-benchmarks --features codspeed --bench rust
```

On Linux, use Valgrind and `gungraun-runner` to measure instructions and
allocations. The `embedded` target includes child languages in Markdown
fences. The regular Markdown cases measure only the host.

```sh
cargo bench -p lumink-benchmarks --features profile --bench gungraun -- --allow-aslr=yes
cargo bench -p lumink-benchmarks --features profile --bench embedded -- --allow-aslr=yes
```

Gungraun excludes result destruction from the profile. Callgrind counts
simulated instructions, so one run per revision is enough for deterministic
inputs and execution paths.
