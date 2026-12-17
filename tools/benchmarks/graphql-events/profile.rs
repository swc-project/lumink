//! Independent Callgrind boundaries for the synthetic GraphQL workload.

#[path = "../../../languages/graphql/tests/events/adapter.rs"]
mod adapter;
mod workload;

use adapter::{Adapter, ReferenceParser};

use std::hint::black_box;

use gungraun::{
    Callgrind, Dhat, DhatMetric, EventKind as Counter, LibraryBenchmarkConfig, library_benchmark,
    library_benchmark_group, main,
};
use lumink_core::{
    HighlightedDocument, Highlighter, Language, Mode, PreparedTheme, Style, StyledDocument,
    SyntaxMode, Theme, TokenizedDocument, VscodeSelector, tokenize_with_syntax,
};
use lumink_language_graphql::{
    Graphql, GraphqlError,
    parser::{self, Event, EventKind, EventSink},
};

// Only the projection control needs a recording. The full pipeline uses
// Graphql directly and never reads this buffer.
struct Replay(Vec<Event>);

impl ReferenceParser for &Replay {
    fn parse(&mut self, _: &str, sink: &mut impl EventSink) -> Result<(), GraphqlError> {
        for &event in &self.0 {
            sink.emit(event);
        }
        Ok(())
    }
}

struct Input {
    source: &'static str,
    trace: Replay,
    tokens: TokenizedDocument<'static>,
    theme: PreparedTheme<'static>,
    highlighter: Highlighter<Graphql>,
}

fn scopes(
    source: &'static str,
    mut language: impl Language<Error = GraphqlError>,
) -> TokenizedDocument<'static> {
    tokenize_with_syntax(&mut language, source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap()
}

// Each case runs in its own process. Set up and verify the controls before
// Gungraun instruments the selected function.
fn input() -> &'static mut Input {
    let source = workload::synthetic_sdl().leak();
    let theme = workload::vscode_theme();
    let mut events = Vec::new();
    parser::parse(source, &mut |event: Event| {
        assert!(!matches!(event.kind, EventKind::Error(_)));
        events.push(event);
    })
    .unwrap();
    let trace = Replay(events);
    let tokens = scopes(source, Graphql);
    let replayed = scopes(source, Adapter(&trace));
    assert!(
        tokens
            .vscode_syntax()
            .unwrap()
            .runs()
            .eq(replayed.vscode_syntax().unwrap().runs())
    );
    let prepared = theme.prepare(Graphql.metadata());
    let mut highlighter = Highlighter::new(Graphql, &theme).unwrap();
    assert_eq!(
        highlighter
            .highlight_document(source)
            .unwrap()
            .styled()
            .spans(),
        prepared.compose_document(&tokens).unwrap().spans()
    );
    Box::leak(Box::new(Input {
        source,
        trace,
        tokens,
        theme: prepared,
        highlighter,
    }))
}

#[library_benchmark]
#[bench::sdl(input())]
fn parse(data: &Input) -> usize {
    workload::parse_events(black_box(data.source))
}

#[library_benchmark]
#[bench::sdl(input())]
fn replay_scopes(data: &Input) -> TokenizedDocument<'static> {
    scopes(black_box(data.source), Adapter(black_box(&data.trace)))
}

#[library_benchmark]
#[bench::sdl(input())]
fn parse_scopes(data: &Input) -> TokenizedDocument<'static> {
    scopes(black_box(data.source), Graphql)
}

#[library_benchmark]
#[bench::sdl(input())]
fn compose(data: &Input) -> StyledDocument<'static> {
    data.theme
        .compose_document(black_box(&data.tokens))
        .unwrap()
}

#[library_benchmark]
#[bench::sdl(input())]
fn highlight(data: &mut Input) -> HighlightedDocument<'static> {
    data.highlighter
        .highlight_document(black_box(data.source))
        .unwrap()
}

library_benchmark_group!(
    name = synthetic,
    benchmarks = [parse, replay_scopes, parse_scopes, compose, highlight]
);

main!(
    config = LibraryBenchmarkConfig::default()
        .tool(
            Callgrind::with_args(["--cache-sim=yes", "--branch-sim=yes"]).format([
                Counter::Ir,
                Counter::Dr,
                Counter::Dw,
                Counter::Bc,
                Counter::Bcm
            ])
        )
        .tool(Dhat::default().format([DhatMetric::TotalBytes, DhatMetric::TotalBlocks])),
    library_benchmark_groups = [synthetic]
);
