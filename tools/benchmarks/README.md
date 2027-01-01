# Highlighting benchmarks

The runners embed the correctness inputs selected in `corpus.tsv` and enable
all languages by default. From the workspace root, list cases or filter by a
substring of the case name.

```sh
cargo bench -p lumink-benchmarks --bench wall_time -- --list
cargo bench -p lumink-benchmarks --bench wall_time -- rust/large/
cargo bench -p lumink-benchmarks --no-default-features --features go --bench wall_time -- go/
```

Choose representative checked-in inputs in `corpus.tsv`. A scanner needs
a snippet. Dedicated adapters use small, medium and large samples. Keep
one-off files and generated stress inputs out of the correctness corpus.
Paths are relative to the workspace root. The stress case repeats the
shortest registered sample before timing.

```sh
mise run bench --input css target/large.css collect/syntax_only/zed
mise run bench --stress css --list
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
both revisions. The paired workflow matches identical input bytes before
sharding. Each pair alternates run order on the same machine.

Run a CodSpeed target locally with Criterion.

```sh
cargo bench -p lumink-benchmarks --no-default-features --features codspeed,rust --bench rust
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
