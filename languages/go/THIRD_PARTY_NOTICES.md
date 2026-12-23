# Third-party notices

The Go adapter uses selected standard library declarations. It bundles no
grammar or editor runtime.

The reference tools use gopls, Zed's Go query, the MIT-licensed Go grammar,
and Tree-sitter. For VS Code comparisons they use the official Go extension's
MIT-licensed grammar from `worlpaker/go-syntax`, TextMate, and Oniguruma.
The package includes the [third-party notices](licenses).

The `heap.go` and `slices.go` fixtures are unmodified Go standard library
sources by The Go Authors. Their [BSD-3-Clause license](licenses/LICENSE-GO-BSD-3-Clause.txt)
accompanies this package.
