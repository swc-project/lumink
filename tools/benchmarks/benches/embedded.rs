//! Fence-count growth and the cost of opting into child-language collection.

use std::{fmt::Write, hint::black_box};

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{
    ColorPatch, EmbeddedDocument, EmbeddedHighlighter, HighlightedDocument, Highlighter, Mode,
    StylePatch, Theme,
};
use lumink_language_markdown::Markdown;
use lumink_language_typescript::TypeScript;

struct Input {
    source: &'static str,
    plain: Highlighter<Markdown>,
    embedded: EmbeddedHighlighter<'static>,
}

// Keep the profiled wrappers small. With fat LTO, inlining the dispatch loop
// into Gungraun's toggle symbol can omit work at indirect call boundaries.
#[inline(never)]
fn highlight_plain(input: &mut Input) -> HighlightedDocument<'static> {
    input.plain.highlight(black_box(input.source)).unwrap()
}

#[inline(never)]
fn highlight_embedded(input: &mut Input) -> EmbeddedDocument<'static> {
    input.embedded.highlight(black_box(input.source)).unwrap()
}

fn input(count: usize) -> &'static mut Input {
    let mut source = String::from("# Fence collection\n\n");
    for index in 0..count {
        writeln!(source, "```typescript\nconst value{index} = (input: number) => input + 1;\nvalue{index}(42);\n```\n").unwrap();
    }
    let theme = Theme {
        styles: [
            "keyword",
            "number",
            "function",
            "type",
            "text.literal.markup",
        ]
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            (
                name,
                StylePatch {
                    foreground: ColorPatch::Set([index as u8, 128, 192, 255]),
                    ..StylePatch::default()
                },
            )
        })
        .collect(),
        ..Theme::default()
    };
    let mut embedded =
        EmbeddedHighlighter::new(Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap());
    embedded
        .register(Highlighter::with_mode(TypeScript::default(), &theme, Mode::Combined).unwrap())
        .unwrap();
    Box::leak(Box::new(Input {
        source: Box::leak(source.into_boxed_str()),
        plain: Highlighter::with_mode(Markdown, &theme, Mode::Combined).unwrap(),
        embedded,
    }))
}

#[library_benchmark]
#[bench::no_fences(input(0))]
#[bench::fences_1(input(1))]
#[bench::fences_16(input(16))]
#[bench::fences_64(input(64))]
#[bench::fences_256(input(256))]
fn single_language(input: &mut Input) -> HighlightedDocument<'static> {
    black_box(highlight_plain(input))
}

#[library_benchmark]
#[bench::no_fences(input(0))]
#[bench::fences_1(input(1))]
#[bench::fences_16(input(16))]
#[bench::fences_64(input(64))]
#[bench::fences_256(input(256))]
fn with_typescript(input: &mut Input) -> EmbeddedDocument<'static> {
    black_box(highlight_embedded(input))
}

library_benchmark_group!(
    name = fences,
    benchmarks = [single_language, with_typescript]
);
main!(
    config = LibraryBenchmarkConfig::default()
        .tool(Callgrind::with_args(["--branch-sim=no", "--cache-sim=no"]).format([EventKind::Ir]))
        .tool(Dhat::default().format([
            DhatMetric::TotalBytes,
            DhatMetric::TotalBlocks,
            DhatMetric::AtTGmaxBytes
        ])),
    library_benchmark_groups = [fences]
);
