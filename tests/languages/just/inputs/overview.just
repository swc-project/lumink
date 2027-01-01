set shell := ["bash", "-eu", "-c"]
export OUT := justfile_directory() / "proofs"
book := env("BOOK", "Café.pdf")
dpi := if env("QUALITY", "draft") == "print" { "300" } else { "96" }

# Render one page without rasterizing the whole book.
@proof $page="1": prepare
    pdftoppm -png -singlefile -f "$page" -r {{ dpi }} \
        {{ quote(book) }} "$OUT/page-$page"

[private]
prepare:
    @mkdir -p "$OUT"

alias p := proof
