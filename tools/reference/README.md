# Reference workflow

`cargo test --workspace` reads committed inputs and snapshots offline.
Run `mise run setup` after checkout or a JavaScript lockfile change, then
`mise run check` for both toolchains. The reference crate has its own
workspace so ordinary Cargo tests do not resolve editor dependencies.

## Add or replace inputs

1. Check `mise run coverage css --json` for gaps and unique contributions.
   Put candidates in a temporary directory with their intended relative paths.
   A matching path previews a replacement. Each file is compared independently
   with the existing dialect, before any references are required.
2. Prefer short upstream cases that add missing tokens, named nodes or direct
   parent-child pairs. Inspect recovery separately. Keep focused regressions
   for ambiguities, Unicode, line endings and malformed input.
3. Copy selected files to `tests/languages/css/inputs/`. Keep upstream notices
   with the test corpus. Remove obsolete outputs for deleted or renamed inputs
   explicitly. Update only affected channels, then review the diff.

```sh
mise run coverage css --candidates target/candidates
mise run reference css --candidates target/candidates --output target/preview
mise run reference:update css
mise run reference css
mise run conformance
```

The default channels are Zed and TextMate. Request `parser` or `semantic`
separately when supported. Only `reference:update` writes checked-in results.
The conformance summary counts exact matches per input and differences per
record. Investigate unregistered or obsolete records before editing
`deviations/`. A reviewed difference needs a specific reason.

## Add a language

Register the adapter, extensions and semantic capability in the language
suite. Scanners share the registry in `tools/test-support`. Bind the Zed
query and TextMate root in `pins/`, reusing existing grammar sources for
dialects.

For a scanner, write one original `inputs/overview.<ext>` that exercises
interacting features of the dialect. Use the same input for the editor
comparisons and the `snippet` in `tools/benchmarks/corpus.tsv` so the benchmark
measures the behavior under test. See the [benchmark guide](../benchmarks/README.md).

## Update sources

- Keep tool and package versions with mise, Cargo or npm. Regenerate the
  corresponding lockfile with that manager.
- Change a Git revision once in `sources.json`. The optional suffix identifies
  a deliberately different upstream snapshot. On a cache miss, the generator
  reads GitHub through `gh`. No editor process is needed.
- For a standalone archive or file, run `mise run reference:lock NAME [FILE]`
  after reviewing its origin. The resulting digest belongs in `sources.lock`.
  Snapshot digests bind each channel to its exact input bytes.

Run `mise run reference scanners` to check the scanner suites.
Use `mise run reference --help` for optional tools and overrides.
