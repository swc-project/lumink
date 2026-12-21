# Third-party notices

The test-only collector obtains Zed's query and its MIT-licensed Go grammar at the [recorded revisions](../../tests/reference/pins/zed.json). The [licenses](licenses) preserve the third-party notices. The Tree-sitter runtime is linked only by the reference tool.

The gopls semantic and format comparisons use the verified Go module and toolchain documented in the [Go collector](../../tests/reference/capture-go.cjs).
The small standard-library catalog records declaration facts from the pinned
Go release rather than copying implementation bodies.

The test-only VS Code references use the MIT-licensed official Go extension
grammar, sourced from `worlpaker/go-syntax` at
`c74e22eb9ef32958e3edd130ea750ce78d8b8241`, and the installed TextMate and
Oniguruma packages. Their versions, hashes and capture commands are recorded
in [TextMate collector](../../tests/reference/textmate.cjs).
No grammar or editor runtime is bundled into the adapter.

The independent `heap.go` and `slices.go` test inputs are unchanged Go 1.27.3
standard-library sources by The Go Authors. Their BSD-3-Clause license is retained
as [`LICENSE-GO-BSD-3-Clause.txt`](licenses/LICENSE-GO-BSD-3-Clause.txt).
