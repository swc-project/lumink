//! Same-process wall-clock comparison. Run the adjacent script from the workspace root.
#![forbid(unsafe_code)]

#[path = "../../../languages/graphql/tests/events/adapter.rs"]
mod adapter;
#[path = "../../../languages/graphql/tests/events/apollo.rs"]
mod apollo;
mod ast;
mod audit;
mod workload;

use std::{
    env, fs,
    hint::black_box,
    path::Path,
    time::{Duration, Instant},
};

use adapter::Adapter;
use apollo::Apollo;
use ast::Arena;
use lumink::graphql::{
    Graphql, GraphqlError,
    parser::{self, Event, EventKind},
};
use lumink::{
    Highlighter, Language, Mode, Style, SyntaxMode, Theme, VscodeSelector, render_ansi,
    render_html, themes, tokenize_with_syntax,
};
use reference::Allocator;
use workload::parse_events;

fn parse_tree(source: &str) -> usize {
    let tree = apollo_parser::Parser::new(source).parse();
    black_box(&tree).errors().len()
}

fn parse_ast(source: &str, arena: &Allocator) -> usize {
    let parsed = reference::Parser::new(arena, source).parse();
    black_box(&parsed).errors().len()
}

fn test_themes() -> [Theme<'static>; 2] {
    let zed = Theme::from_bytes(themes::github_dark()).unwrap();
    [zed, workload::vscode_theme()]
}

fn check(name: &str, source: &str, themes: &[Theme<'_>]) {
    let valid = name != "recovery.graphql";
    if valid {
        let errors = (
            parse_events(source),
            parse_ast(source, &Allocator::default()),
            parse_tree(source),
        );
        assert_eq!(errors, (0, 0, 0), "{name} parse errors (events, AST, CST)");
    }
    let mut reset = Adapter(Arena(Some(Allocator::default())));
    for theme in themes {
        let expected = Highlighter::new(Adapter(Apollo), theme)
            .unwrap()
            .highlight_document(source)
            .unwrap();
        let baseline = expected.tokens();
        let compare = |label, language: &mut dyn Language<Error = GraphqlError>| {
            let document = Highlighter::new(language, theme)
                .unwrap()
                .highlight_document(source)
                .unwrap();
            let actual = document.tokens();
            assert_eq!(baseline.semantic_tokens(), actual.semantic_tokens());
            if let Some(captures) = baseline.captures() {
                let actual = actual.captures().unwrap();
                for (i, pair) in captures.iter().zip(actual).enumerate() {
                    assert_eq!(pair.0, pair.1, "{name} {label} capture {i}");
                }
                assert_eq!(captures.len(), actual.len(), "{name} {label}");
            } else {
                let mut runs = baseline.vscode_syntax().unwrap().runs();
                for (i, run) in actual.vscode_syntax().unwrap().runs().enumerate() {
                    assert_eq!(runs.next(), Some(run), "{name} {label} run {i}");
                }
                assert_eq!(runs.next(), None, "{name} {label}");
            }
            assert_eq!(
                expected.styled().spans(),
                document.styled().spans(),
                "{name} {label}"
            );
            assert_eq!(
                render_ansi(expected.styled()),
                render_ansi(document.styled()),
                "{name} {label}"
            );
            assert_eq!(
                render_html(expected.styled()),
                render_html(document.styled()),
                "{name} {label}"
            );
        };
        compare("events", &mut Graphql);
        if valid {
            compare("AST", &mut Adapter(Arena(None)));
            compare("reset", &mut reset);
        }
    }
}

type Work = Box<dyn FnMut(&str)>;
const NAMES: [&str; 4] = ["events", "arena", "reset", "apollo"];

fn parse_jobs() -> [Work; 4] {
    let mut arena = Allocator::default();
    [
        Box::new(|s| {
            black_box(parse_events(s));
        }),
        Box::new(|s| {
            black_box(parse_ast(s, &Allocator::default()));
        }),
        Box::new(move |s| {
            black_box(parse_ast(s, &arena));
            arena.reset();
        }),
        Box::new(|s| {
            black_box(parse_tree(s));
        }),
    ]
}

fn projection_jobs(theme: &Theme<'_>, styled: bool) -> [Work; 4] {
    fn job(
        mut language: impl Language<Error = GraphqlError> + 'static,
        theme: &Theme<'_>,
        styled: bool,
    ) -> Work {
        let syntax = theme.syntax_mode();
        if styled {
            let mut highlighter = Highlighter::new(language, theme).unwrap();
            return Box::new(move |s| {
                let doc = highlighter.highlight_document(s).unwrap();
                black_box(&doc);
            });
        }
        Box::new(move |s| {
            let doc = tokenize_with_syntax(&mut language, s, Mode::SyntaxOnly, syntax).unwrap();
            black_box(&doc);
        })
    }
    [
        job(Graphql, theme, styled),
        job(Adapter(Arena(None)), theme, styled),
        job(Adapter(Arena(Some(Allocator::default()))), theme, styled),
        job(Adapter(Apollo), theme, styled),
    ]
}

fn batch(work: &mut Work, docs: &[String]) {
    for doc in docs {
        work(black_box(doc.as_str()));
    }
}

const ROUNDS: usize = 9;
fn measure(group: &str, docs: &[String], [zed, vscode]: &[Theme<'_>; 2]) {
    assert!(!docs.is_empty());
    let bytes: usize = docs.iter().map(String::len).sum();
    eprintln!("{group} {} docs {bytes} bytes", docs.len());
    for (mode, mut jobs) in [
        ("parse", parse_jobs()),
        ("zed", projection_jobs(zed, false)),
        ("vscode", projection_jobs(vscode, false)),
        ("style-zed", projection_jobs(zed, true)),
        ("style-vscode", projection_jobs(vscode, true)),
    ] {
        let counts = jobs.each_mut().map(|job| {
            batch(job, docs);
            let now = Instant::now();
            let mut n = 0;
            while now.elapsed() < Duration::from_millis(100) {
                batch(job, docs);
                n += 1;
            }
            n.max(1)
        });
        let mut values = [[0.0; 4]; ROUNDS];
        for (round, sample) in values.iter_mut().enumerate() {
            for offset in 0..jobs.len() {
                let i = (round + offset) % jobs.len();
                let now = Instant::now();
                for _ in 0..counts[i] {
                    batch(&mut jobs[i], docs);
                }
                sample[i] = now.elapsed().as_secs_f64() * 1e6 / counts[i] as f64;
            }
        }
        for (i, name) in NAMES.iter().enumerate() {
            let mut timings = values.map(|row| row[i]);
            timings.sort_by(f64::total_cmp);
            let median = timings[ROUNDS / 2];
            let rate = bytes as f64 * 1e6 / (median * 1048576.);
            println!(
                "{group}\t{mode}\t{name}\t{bytes}\t{median:.3}\t{rate:.2}\t{:.3}\t{:.3}\t{}",
                timings[2], timings[6], counts[i]
            );
        }
    }
}

fn inputs(path: &Path) -> Vec<(String, String)> {
    let mut inputs = Vec::new();
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "graphql") {
            inputs.push((
                path.file_name().unwrap().to_str().unwrap().to_owned(),
                fs::read_to_string(&path).unwrap(),
            ));
        }
    }
    inputs.sort_by(|a, b| a.0.cmp(&b.0));
    inputs
}

fn main() {
    let root = env::args().nth(1).expect("fixture directory");
    if env::args().nth(2).as_deref() == Some("--audit") {
        let path = env::args().nth(3).expect("directory to audit");
        return audit::audit(Path::new(&path));
    }
    let themes = test_themes();
    assert_eq!(themes[0].syntax_mode(), SyntaxMode::Zed);
    assert_eq!(themes[1].syntax_mode(), SyntaxMode::Vscode);
    let mut query = Vec::new();
    let mut sdl = Vec::new();
    for (name, doc) in inputs(Path::new(&root)) {
        // Preserve the original common subset across the seven parsers.
        if matches!(name.as_str(), "s-enum.graphql" | "s-input_object.graphql") {
            continue;
        }
        check(&name, &doc, &themes);
        if matches!(
            name.as_str(),
            "s-interface_extension.graphql" | "s-schema.graphql" | "s-schema_extension.graphql"
        ) {
            continue;
        }
        if name.starts_with("q-") {
            query.push(doc);
        } else {
            sdl.push(doc);
        }
    }
    let mut mixed = Vec::new();
    for (name, doc) in inputs(Path::new("languages/graphql/tests/inputs")) {
        check(&name, &doc, &themes);
        if name != "recovery.graphql" {
            mixed.push(doc);
        }
    }
    let large = workload::synthetic_sdl();
    assert_eq!((query.len(), sdl.len(), mixed.len()), (4, 10, 8));
    check("synthetic", &large, &themes);
    eprintln!("Captures, scope runs, styled spans, ANSI and HTML match.");
    if env::args().any(|arg| arg == "--check") {
        return;
    }
    println!("group\tmode\tparser\tbytes\tmedian_us\tMiB/s\tp25_us\tp75_us\tbatches");
    measure("query", &query, &themes);
    measure("sdl", &sdl, &themes);
    measure("mixed", &mixed, &themes);
    measure("synthetic", &[large], &themes);
}
