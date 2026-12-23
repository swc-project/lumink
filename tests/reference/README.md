# Offline references

`cargo test` reads checked-in references. Use mise to regenerate them.
Run `mise run reference --help` for channel-specific requirements.

Run `mise run coverage [language]` to count Tree-sitter leaf kinds, named
nodes, direct parent-child pairs and offline highlight labels. Use `--json`
for file counts per feature, missing named kinds and each file's unique
contributions. These counts cannot identify every semantic regression.

Preview changes before replacing a channel. Omit `--output` to write to the
repository. Review deviations separately.

```sh
mise run reference go parser --output target/go
diff -u tests/languages/go/references/parser/manifest.tsv target/go/parser/manifest.tsv
```

To upgrade a tool, check `mise latest <tool>`, update the exact version in
`mise.toml` or `.node-version`, then run `mise lock`. Parser sources can
advance independently of the SDK that runs the generator.
