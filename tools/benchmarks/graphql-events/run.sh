#!/bin/bash
# Compare a local, already built 0.0.10 arena parser with the workspace
# libraries. The cached rlib must use the same compiler as this runner.
set -euo pipefail
bench=${1:?Pass the existing release benchmark directory}
shift
target=target/compare
release=$target/release
deps=$release/build
cached=$bench/target/release/build

rustc --version --verbose >&2
cargo build --frozen --release --target-dir "$target" \
    -p lumink -p lumink-core -p lumink-language-graphql \
    --no-default-features --features graphql,builtin_themes
# The Apollo tree adapter and its dependencies live in the test target.
cargo test --no-run --frozen --release --target-dir "$target" \
    -p lumink-language-graphql --test events

# Cargo 1.100 puts each dependency in its own output directory.
paths=()
for dir in "$deps"/*/*/out "$cached"/*/*/out; do
    paths+=(-L "dependency=$dir")
done
apollo=("$deps"/apollo-parser/*/out/libapollo_parser-*.rlib)
rowan=("$deps"/rowan/*/out/librowan-*.rlib)
graphql=("$deps"/swc_next_graphql_parser/*/out/libswc_next_graphql_parser-*.rlib)
reference=("$cached"/*-graphql-parser/*/out/lib*_graphql_parser-*.rlib)
if [[ ${#reference[@]} != 1 || ! -f "${reference[0]}" ]] ||
    ! grep -qF 'graphql-parser-0.0.10/src/lib.rs' "$cached"/*-graphql-parser/*/out/*.d; then
    echo "Expected one cached 0.0.10 GraphQL parser in $cached" >&2
    exit 1
fi
# Only the measurements need to outlive this process.
out=$(mktemp -d "$target/run.XXXXXXXX")
trap 'rm -f "$out/graphql-compare" && rmdir "$out"' EXIT
rustc --edition 2024 -C opt-level=3 -C strip=symbols \
    --crate-name graphql_compare tools/benchmarks/graphql-events/main.rs \
    --extern lumink="$release/liblumink.rlib" \
    --extern lumink_core="$release/liblumink_core.rlib" \
    --extern lumink_language_graphql="$release/liblumink_language_graphql.rlib" \
    --extern apollo_parser="${apollo[0]}" \
    --extern rowan="${rowan[0]}" \
    --extern swc_next_graphql_parser="${graphql[0]}" \
    --extern reference="${reference[0]}" "${paths[@]}" -o "$out/graphql-compare"
"$out/graphql-compare" "$bench/fixtures" "$@"
