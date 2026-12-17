# Profiling GraphQL highlighting

The [Gungraun benchmark](profile.rs) and [release runner](README.md)
share a [generated schema and theme](workload.rs). The schema contains
2,000 type definitions in 259,560 UTF-8 bytes.

## Run on Linux ARM64

Use Valgrind, Gungraun and a matching `gungraun-runner` 0.20.1 with
the workspace dependencies cached. Run from the repository root.

```sh
export CARGO_PROFILE_BENCH_DEBUG=line-tables-only
export CARGO_PROFILE_BENCH_STRIP=none
export RUSTFLAGS='-C dwarf-version=4'
cargo bench --frozen -p lumink-benchmarks --features graphql-events-profile \
  --bench graphql_events -- --allow-aslr=yes --output-format=json
```

For comparisons, use the same toolchain, architecture, workload and flags
on both builds. Run each deterministic case once with ASLR allowed.
Callgrind counts simulated instructions, memory accesses and branches.
DHAT reports allocated bytes and blocks. Use the release runner for elapsed time.

## Measurement boundaries

| Case | Input | Measured work |
| --- | --- | --- |
| `parse` | Source | Parse and checksum event ranges and roles |
| `replay_scopes` | Recorded events | Replay events, project layers and assemble ordered scope runs |
| `parse_scopes` | Source | Stream directly through `tokenize_with_syntax` |
| `compose` | Scope runs | Apply a prepared VS Code theme |
| `highlight` | Source | Call `Highlighter::highlight_document` through theme composition |

Setup verifies replayed scope runs and composed spans against the direct
paths. Only the replay case reads the event recording. Gungraun drops
returned documents outside the measured region. Each case uses a different
sink or call boundary, so subtracting counts cannot isolate parser cost.

## Interpreting small timing differences

A 3.3% increase in synthetic VS Code scope time depended on static slice
placement. In a controlled replay, three frequent transitions competed for
two slots in the [scope cache](../../../crates/lumink-core/src/syntax/builder.rs).
Moving one slice reduced assembly time by 33 µs while preserving every
scope run. Linking two copies of identical code also produced differences
of roughly 4–5% in either direction.

When a timing change appears only in scope construction, check replay and
allocation counts first. Share the scope table across parser variants and
reverse their link order to check whether the difference follows the parser.
