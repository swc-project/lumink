# Lumink

Syntax highlighting with optional semantic coloring.

## Choosing a highlighting mode

```rust
use lumink::{Highlighter, Mode, Theme, go::Go, themes};

let theme = Theme::from_bytes(themes::github_dark())?;
let syntax = Highlighter::new(Go, &theme)?;
let combined = Highlighter::with_mode(Go, &theme, Mode::Combined)?;
```

`SyntaxOnly` is the default. It skips semantic analysis. `Combined` adds
semantic colors to the syntax selected by the theme. `SemanticOnly` uses just
the semantic tokens on languages that support this mode. Use `tokenize_semantic`
to request tokens for an editor independently of the display mode.

To migrate existing calls, replace `Highlighter::new(language, theme, mode)`
with `Highlighter::with_mode(language, theme, mode)` and `Mode::Standalone`
with `Mode::SemanticOnly`. Language adapters now pass the mode to
`collect_vscode_tokens` and return `TokenStreams::Zed`, `TokenStreams::Vscode`
or `TokenStreams::SemanticOnly`.

### Language adapter checks

Run the corpus with `cargo test --workspace` in the default debug profile.
With debug assertions enabled, Lumink checks the adapter's token ranges,
IDs, modifiers, syntax, and embedded regions. Release builds trust the adapter
and still sort streams for composition. Invalid output can cause incorrect
highlighting or a panic.

The [benchmark guide](tools/benchmarks/README.md) covers the additional
real-world corpus, its debug checks and the timing commands.

## Terminal preview

From a checkout, highlight an input file such as `Cargo.toml`:

```sh
cargo run -p lumink-preview -- Cargo.toml
```

Add `--semantic` to enable combined highlighting, including in registered Markdown code blocks.
