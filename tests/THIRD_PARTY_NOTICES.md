# Language test inputs

Imported test inputs retain their upstream licenses.
Paths below are relative to the upstream project unless noted.

| Project | Source | License |
| --- | --- | --- |
| Dart SDK | `pkg/`, `sdk/` and `tests/language/` under `dart/inputs/upstream/` | [BSD-3-Clause](../parsers/dart/licenses/LICENSE-DART-BSD-3-Clause.txt) · [Authors](../parsers/dart/licenses/DART-AUTHORS.txt) · [Analyzer license](licenses/Dart-Analyzer-LICENSE.txt) |
| Go | `src/` and `test/` under `go/inputs/upstream/` (appended `.go` to `.src` and `.go2`), plus `src/container/heap/heap.go` and `src/slices/slices.go` | [BSD-3-Clause](licenses/Go-LICENSE.txt) · [Patent grant](licenses/Go-PATENTS.txt) |
| Apollo RS | `crates/apollo-parser/test_data/parser/ok/0032_supergraph.graphql` | [MIT](licenses/Apollo-RS-MIT.txt) |
| GraphQL.js | Fragment name from `src/language/__tests__/parser-test.ts` and schema extension from `src/utilities/__tests__/extendSchema-test.ts` | [MIT](../languages/graphql/licenses/graphql-js.license) |
| GitHub Pull Requests for VS Code | `src/github/queriesShared.gql` (renamed to `.graphql`) | [MIT](licenses/VSCode-Pull-Requests-MIT.txt) |
| Lua test suite | Scripts and malformed chunks extracted from `load` calls and test helpers under `lua/inputs/upstream/lua54/`. Recovery filenames identify the script and starting line. | [MIT](licenses/Lua-Tests-LICENSE.txt) |
| Lua | `testes/code.lua` | [MIT](licenses/Lua-MIT.txt) |
| tree-sitter-emmyluadoc | Individual inputs from `test/corpus/` under `lua/inputs/upstream/emmyluadoc/`, named after each test | [MIT](licenses/EmmyLuaDoc-MIT.txt) |
| Neovim | `runtime/lua/nvim/tutor.lua` · `runtime/lua/vim/treesitter/languagetree.lua` | [Neovim license](licenses/Neovim.txt) |
| Cargo | `doc/book/src/getting-started/first-steps.md` · `doc/book/src/reference/{workspaces,config}.md` | [MIT](licenses/MIT.txt) |
| PHP | `--FILE--` sections from `Zend/tests/` under `php/inputs/upstream/`, renamed from `.phpt` to `.php`. The original paths for `bug71297` and `regression_004` start with `generators/` and `grammar/` respectively. | [BSD-3-Clause](licenses/PHP-BSD-3-Clause.txt) |
| Laravel | `src/Illuminate/Support/{Number,Str}.php` | [MIT](licenses/Laravel-MIT.txt) |
| CPython | `Lib/signal.py` · `Lib/queue.py` · `Lib/dataclasses.py` | [PSF](../languages/python/CPYTHON-LICENSE.txt) |
| CPython PyREPL | `Lib/_pyrepl/trace.py` | [PSF](../languages/python/CPYTHON-LICENSE.txt) · [PyREPL](licenses/PyREPL.txt) |
| Rust | `library/core/src/iter/adapters/map_while.rs` · `tests/ui/` mirrored under `rust/inputs/upstream/` | [MIT](licenses/Rust-MIT.txt) |
| Syn | `src/{buffer,ty}.rs` | [MIT](licenses/MIT.txt) |
| rust-analyzer | `Cargo.toml` (renamed to `rust-analyzer.toml`) and `ra_ap_parser` inputs from `test_data/parser/{ok,inline/ok}/` | [MIT](licenses/MIT.txt) |
| Deno | `Cargo.toml` (renamed to `deno.toml`) | [MIT](licenses/Deno-MIT.txt) |
| toml-test | `tests/invalid/inline-table/duplicate-key-01.toml` and `tests/invalid/table/duplicate-key-02.toml` | [MIT](licenses/TOML-Test-MIT.txt) |
| Test262 | `test/language/statements/with/12.10-0-12.js` | [BSD](licenses/Test262-BSD.txt) |
| TypeScript | `tsc/testdata/tests/cases/{compiler,conformance}/` and `.dprint.jsonc`. Multi-file tests use the JavaScript input of `typedefCrossModule3`, `1.ts` of `importAttributes1` and `b.ts` of `importHelpersWithExportStarAs`. | [Apache-2.0](../languages/typescript/licenses/LICENSE) |
| Bun | `src/js/node/{dns.promises,_http_common,fs}.ts` · `src/runtime/bake/{bun-bake-react,bun-framework-react}/client.tsx` · `packages/bun-error/index.tsx` · `.vscode/launch.json` (renamed to `.jsonc`) | [MIT](licenses/MIT.txt) · [Node.js and Joyent notices for the Node.js ports](licenses/Node-MIT.txt) |
| Prettier | `src/common/{get-file-info,ast-path}.js` · `src/language-js/comments/handle-comments.js` | [MIT](licenses/Prettier-MIT.txt) |
| Material UI | `packages/mui-material/src/` · `DialogTitle`, `Modal`, `Autocomplete` (renamed from `.js` to `.jsx`) | [MIT](licenses/Material-UI-MIT.txt) |
| VS Code | `extensions/{coffeescript,markdown-language-features}/package.json` (renamed to `coffeescript.json` and `markdown-language-features.json`) · `.vscode/tasks.json` · `.vscode/launch.json` (renamed to `.jsonc`) · `.github/workflows/pr.yml` | [MIT](licenses/VSCode-MIT.txt) |
| Biome | `.github/workflows/pull_request_js.yml` | [MIT](licenses/Biome-MIT.txt) |
| Kubernetes CSI hostpath driver | `csi-hostpath-plugin.yaml` from Kubernetes `test/e2e/testing-manifests/storage-csi/hostpath/hostpath/` | [Apache-2.0](../LICENSE-APACHE) |
| YAML Test Suite | `P2AD/in.yaml` | [MIT](licenses/YAML-Test-Suite-MIT.txt) |
