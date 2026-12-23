use super::reduction::{Reduction, Section};
use super::{
    Event, EventKind, NameRole, ParseOptions, Sink, Span, collect, parse, parse_with, span_text,
};
use crate::lexer;

#[derive(Default)]
struct Events(Vec<Event>);

impl Sink for Events {
    fn event(&mut self, event: Event) {
        self.0.push(event);
    }
}

fn events(source: &str) -> Vec<Event> {
    let mut sink = Events::default();
    parse_with(source, &mut sink).unwrap();
    let mut end = 0;
    for event in &sink.0 {
        let span: std::range::Range<u32> = event.span;
        assert!(end <= span.start);
        assert_eq!(
            span_text(source, span).is_empty(),
            event.kind == EventKind::Error
        );
        end = span.end;
    }
    sink.0
}

#[test]
fn expression_reductions_follow_go_precedence_and_associativity() {
    use crate::token::TokenKind::*;
    let source = "package p\nvar result = a - b - c + d * e << 2 == f || g && !h";
    let output = collect(source, ParseOptions { reductions: true }).unwrap();
    assert!(output.error.is_none());
    let operators: Vec<_> = output
        .sections()
        .flat_map(|(_, events)| events)
        .filter_map(|reduction| {
            let (Reduction::Unary(id) | Reduction::Binary(id)) = *reduction else {
                return None;
            };
            Some(output.tokens[id as usize].kind)
        })
        .collect();
    assert_eq!(
        operators,
        [Sub, Sub, Star, Shl, Add, Equal, Not, AndAnd, OrOr]
    );

    let syntax = collect(source, ParseOptions::default()).unwrap();
    assert!(syntax.error.is_none());
    assert!(syntax.sections().next().is_none());
    assert!(syntax.type_candidates.is_empty());
}

#[test]
fn suffixes_bind_inside_prefixes_before_multiplication() {
    let source = "package p\nvar x = -*obj.F[T](i)[j] * <-ch + k";
    let output = collect(source, ParseOptions { reductions: true }).unwrap();
    assert!(output.error.is_none());
    let operations: Vec<_> = output
        .sections()
        .flat_map(|(_, events)| events)
        .filter_map(|event| match *event {
            Reduction::Selector(_) => Some("."),
            Reduction::Index { .. } => Some("[]"),
            Reduction::Call(_) => Some("()"),
            Reduction::Unary(id) | Reduction::Binary(id) => {
                Some(crate::span_text(source, output.tokens[id as usize].span))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        operations,
        [".", "[]", "()", "[]", "*", "-", "<-", "*", "+"]
    );
}

#[test]
fn only_grammar_input_contains_virtual_semicolons() {
    use crate::token::TokenKind::Semicolon;
    for tail in [
        "x",
        "12",
        "1e3",
        "5i",
        "'字'",
        "\"s\"",
        "break",
        "continue",
        "fallthrough",
        "return",
        "++",
        "--",
        ")",
        "]",
        "}",
    ] {
        for suffix in [
            "",
            " // trailing",
            " /* end */\r\n",
            " /* split\ncomment */ x +",
        ] {
            let source = format!("{tail}{suffix}");
            let (tokens, input) = lexer::scan(&source);
            assert_eq!(input[1].kind, Semicolon, "{source}");
            assert!(tokens.iter().all(|token| token.kind != Semicolon));
        }
    }
    let (_, input) = lexer::scan("x /* inline */ +\n y");
    assert_eq!(
        input.iter().filter(|item| item.kind == Semicolon).count(),
        1
    );
}

#[test]
fn punctuation_and_comments_preserve_statement_boundaries() {
    let source = "f(xs...) /* inline */ /*\n*/ // end\r\n\n x := g(.5).字段[0]; /*\n*/ h()";
    let (tokens, input) = lexer::scan(source);
    let grammar = input
        .iter()
        .map(|item| {
            if item.id == crate::TokenId::MAX {
                assert_eq!(item.kind, crate::token::TokenKind::Semicolon);
                return "\n";
            }
            let token = tokens[item.id as usize];
            assert_eq!(item.kind, token.kind);
            span_text(source, token.span)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        grammar,
        [
            "f", "(", "xs", "...", ")", "\n", "x", ":=", "g", "(", ".5", ")", ".", "字段", "[",
            "0", "]", ";", "h", "(", ")", "\n"
        ]
    );
}

#[test]
fn unterminated_comment_keeps_the_preceding_statement_complete() {
    use crate::token::TokenKind::*;

    let source = "x++ /* open\n y()";
    let (tokens, input) = lexer::scan(source);
    assert_eq!(
        input.iter().map(|item| item.kind).collect::<Vec<_>>(),
        [
            Ident, Inc, Semicolon, Invalid, Ident, ParenLeft, ParenRight, Semicolon
        ]
    );
    assert_eq!(tokens[2].kind, Comment);
    assert!(tokens[2].recovered);
    assert_eq!(span_text(source, tokens[2].span), "/* open");
}

#[test]
fn indentation_preserves_semicolons_and_invalid_control_bytes() {
    use crate::token::TokenKind::*;

    let source = "x\r\n \t \n\t\t y +\n \t字\n\t \x0b\x0c\0z\n\t ";
    let (tokens, input) = lexer::scan(source);
    assert_eq!(
        input.iter().map(|item| item.kind).collect::<Vec<_>>(),
        [
            Ident, Semicolon, Ident, Add, Ident, Semicolon, Invalid, Invalid, Invalid, Ident,
            Semicolon,
        ]
    );
    assert_eq!(
        tokens
            .iter()
            .map(|t| span_text(source, t.span))
            .collect::<Vec<_>>(),
        ["x", "y", "+", "字", "\x0b", "\x0c", "\0", "z"]
    );
}

#[test]
fn callback_and_buffer_agree_on_physical_tokens_across_declarations() {
    let source = "\u{feff}package 示例 /* \n */ import \"fmt\"\r\n\
        type Box[T any] struct { 值 T }\n\
        func (b Box[T]) Show() { fmt.Println(b.值) } // 🙂";
    let mut sink = Events::default();
    parse_with(source, &mut sink as &mut dyn Sink).unwrap();
    let mut callback = Vec::new();
    parse(source, |event| callback.push(event)).unwrap();
    assert_eq!(sink.0, callback);
    assert_eq!(callback[0].span, Span::from(3..10));
    assert_eq!(callback[1].kind, EventKind::Ident(NameRole::Package));
    assert_eq!(span_text(source, callback[1].span), "示例");
    assert_eq!(callback[4].kind, EventKind::ImportPath);
    assert_eq!(callback.last().unwrap().kind, EventKind::Comment);
    for reductions in [false, true] {
        let output = collect(source, ParseOptions { reductions }).unwrap();
        assert_eq!(output.error, None);
        assert_eq!(output.sections().next().is_some(), reductions);
        assert!(
            output
                .tokens
                .iter()
                .map(crate::Token::event)
                .eq(callback.iter().copied())
        );
    }
}

#[test]
fn stray_closers_before_a_block_preserve_the_header_and_body() {
    for keyword in ["if", "for", "switch"] {
        let body = if keyword == "switch" {
            "case true: run()"
        } else {
            "run()"
        };
        let source = format!("package p\nfunc f() {{ {keyword} ready())] {{ {body} }} }}");
        let output = collect(&source, ParseOptions { reductions: true }).unwrap();
        assert_eq!(output.error, Some(source.find(")]").unwrap() as u32));
        let mut skipped = Vec::new();
        let mut calls = Vec::new();
        for token in output.tokens {
            let text = span_text(&source, token.span);
            if token.recovered {
                skipped.push(text);
            }
            if token.role == Some(NameRole::Call) {
                calls.push(text);
            }
        }
        assert_eq!(skipped, [")", "]"]);
        assert_eq!(calls, ["ready", "run"]);
    }
}

#[test]
fn invalid_syntax_discards_incomplete_reductions_but_preserves_tokens() {
    let source = "package 名\nvar p = new(T)\nfunc f( {\nvar y = 0x1.fp+2i";
    let output = collect(source, ParseOptions { reductions: true }).unwrap();
    let offset = output.error.unwrap();
    let declarations = output
        .sections()
        .filter_map(|(section, _)| match section {
            Section::Package(_) => None,
            Section::Var(names) => {
                Some(span_text(source, output.tokens[names.first as usize].span))
            }
            _ => panic!("uncommitted section {section:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(declarations, ["p", "y"]);
    assert!(!output.type_candidates.is_empty());
    let damaged = output
        .tokens
        .iter()
        .filter(|token| token.recovered)
        .map(|token| span_text(source, token.span))
        .collect::<Vec<_>>();
    assert_eq!(damaged, ["func", "f", "(", "{"]);
    let last = output.tokens.last().unwrap();
    assert_eq!(last.event().kind, EventKind::Imaginary);
    assert_eq!(span_text(source, last.span), "0x1.fp+2i");
    let mut errors = Vec::new();
    parse(source, |event| {
        if event.kind == EventKind::Error {
            errors.push(event.span);
        }
    })
    .unwrap();
    assert_eq!(errors, [crate::Span::from(offset..offset)]);
}

#[test]
fn malformed_lexemes_keep_utf8_boundaries_and_resume_parsing() {
    let prefix = "package 示例\nvar 世界 = ";
    for bad in [
        "/* unfinished",
        "\"字",
        "`字",
        "0x",
        "1e+",
        "0b102",
        "'ab'",
        "🙂",
        r#""\uD800""#,
        r#""\你""#,
        "'",
    ] {
        let source = format!("{prefix}{bad}\nfunc 正常() {{}}");
        let mut events = vec![];
        parse(&source, |e| events.push(e)).unwrap();
        let mut end = 0;
        for event in &events {
            assert!(event.span.start >= end);
            end = event.span.end;
            assert_eq!(
                span_text(&source, event.span).is_empty(),
                event.kind == EventKind::Error
            );
        }
        let output = collect(&source, ParseOptions { reductions: true }).unwrap();
        assert_eq!(output.error, Some(prefix.len() as u32), "{bad:?}");
        assert!(
            output
                .tokens
                .iter()
                .any(|t| t.recovered && span_text(&source, t.span) == bad)
        );
        assert!(
            events
                .iter()
                .any(|e| e.kind == EventKind::Ident(NameRole::Function)
                    && span_text(&source, e.span) == "正常")
        );
        assert!(
            output
                .tokens
                .iter()
                .map(crate::Token::event)
                .eq(events.into_iter().filter(|e| e.kind != EventKind::Error))
        );
    }
}

#[test]
fn terminal_tables_match_every_go_spelling_and_prefix() {
    use crate::token::{Keyword, Operator, TokenGroup, TokenKind};

    for (i, &kind) in TokenKind::ALL.iter().enumerate() {
        assert_eq!(kind as usize, i);
        match kind.group() {
            TokenGroup::Literal(lit) => assert_eq!(TokenKind::from(lit), kind),
            TokenGroup::Keyword(kw) => assert_eq!(TokenKind::from(kw), kind),
            TokenGroup::Operator(op) => assert_eq!(TokenKind::from(op), kind),
            TokenGroup::Invalid | TokenGroup::Comment => {}
        }
    }
    for (i, &role) in NameRole::ALL.iter().enumerate() {
        assert_eq!(role as usize, i);
    }
    for &(word, keyword) in Keyword::SPELLINGS {
        let word = str::from_utf8(word).unwrap();
        for suffix in ["", " ", "0", "_", "文", "٣"] {
            let source = format!("{word}{suffix}");
            let (tokens, _) = lexer::scan(&source);
            let expected = if suffix.trim().is_empty() {
                keyword.into()
            } else {
                TokenKind::Ident
            };
            assert_eq!(tokens.len(), 1);
            assert_eq!(tokens[0].kind, expected, "{source}");
            assert_eq!(span_text(&source, tokens[0].span), source.trim_end());
        }
    }
    for &(bytes, operator) in Operator::SPELLINGS {
        let spelling = str::from_utf8(bytes).unwrap();
        for suffix in ["", " ", "文"] {
            let source = format!("{spelling}{suffix}");
            let (tokens, _) = lexer::scan(&source);
            assert_eq!(tokens[0].kind, operator.into(), "{source}");
            assert_eq!(span_text(&source, tokens[0].span), spelling);
        }
    }
    let (tokens, _) = lexer::scan("... .25 .. / /= //");
    use TokenKind::*;
    assert_eq!(
        tokens.iter().map(|t| t.kind).collect::<Vec<_>>(),
        [Ellipsis, Float, Dot, Dot, Quo, QuoAssign, Comment]
    );
}

#[test]
fn identifiers_and_line_comments_cross_vector_boundaries() {
    use crate::token::TokenKind::*;

    for len in 0..=48 {
        let prefix = "x".repeat(len);
        let name = format!("{prefix}文٣_A9");
        let comment = format!("//{prefix}🙂");
        for tail in ["", "\n", "\r\n"] {
            let source = format!("{name}{comment}{tail}");
            let (tokens, input) = lexer::scan(&source);
            assert_eq!(tokens.len(), 2);
            assert_eq!(tokens[0].kind, Ident);
            assert_eq!(span_text(&source, tokens[0].span), name);
            assert_eq!(tokens[1].kind, Comment);
            assert_eq!(
                span_text(&source, tokens[1].span),
                source[name.len()..].trim_end_matches('\n')
            );
            assert_eq!(input.len(), 2);
            assert_eq!(input[1].kind, Semicolon);
        }
        let source = format!("{prefix}🙂longIdentifierAfterInvalidRune");
        let (tokens, _) = lexer::scan(&source);
        let index = usize::from(len > 0);
        assert_eq!(tokens[index].kind, Invalid);
        assert_eq!(span_text(&source, tokens[index].span), "🙂");
        assert_eq!(tokens[index + 1].kind, Ident);
    }
}

#[test]
fn sections_preserve_source_order_and_keep_nested_declarations_in_their_body() {
    let source = r#"package p
func read() T {
    var local = next
    return local
}
var (next = T(1); last = next)
type T int
func (t T) empty() {}
"#;
    let output = collect(source, ParseOptions { reductions: true }).unwrap();
    assert_eq!(output.error, None);
    let sections = output
        .sections()
        .map(|(section, events)| {
            let (kind, name) = match section {
                Section::Package(id) => ("package", id),
                Section::Signature { name, method } => {
                    (if method { "method" } else { "func" }, name)
                }
                Section::Body(id) => ("body", id),
                Section::Var(names) => ("var", names.first),
                Section::Type(id) => ("type", id),
                _ => panic!("unexpected section {section:?}"),
            };
            (
                kind,
                span_text(source, output.tokens[name as usize].span),
                events.is_empty(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        sections,
        [
            ("package", "p", true),
            ("func", "read", false),
            ("body", "read", false),
            ("var", "next", false),
            ("var", "last", false),
            ("type", "T", false),
            ("method", "empty", false),
            ("body", "empty", true),
        ]
    );
    let body = output.sections().nth(2).unwrap().1;
    assert!(
        body.iter()
            .any(|event| matches!(event, Reduction::Values { .. }))
    );
    assert!(
        !body
            .iter()
            .any(|event| matches!(event, Reduction::Signature))
    );
}

#[test]
fn incomplete_groups_and_functions_cannot_publish_partial_sections() {
    let source = "package p\nvar (x = 1; y = )\nfunc bad() { if (\nfunc good() {}";
    let output = collect(source, ParseOptions { reductions: true }).unwrap();
    assert!(output.error.is_some());
    let sections: Vec<_> = output.sections().collect();
    assert!(matches!(
        &sections[..],
        [
            (Section::Package(_), []),
            (
                Section::Signature { .. },
                [Reduction::Signature, Reduction::EndSignature { .. }]
            ),
            (Section::Body(_), [])
        ]
    ));
}

#[test]
fn comments_control_semicolon_insertion_without_synthetic_spans() {
    let source = "\u{feff}package 示例 /* 跨\n行 */ var 世界 = 1 /* 一行 */ +\r\n 2; // 🙂\r\nvar s = `a\nb`";
    let tokens = events(source);
    let texts: Vec<_> = tokens.iter().map(|e| span_text(source, e.span)).collect();
    assert_eq!(
        texts,
        [
            "package",
            "示例",
            "/* 跨\n行 */",
            "var",
            "世界",
            "=",
            "1",
            "/* 一行 */",
            "+",
            "2",
            ";",
            "// 🙂\r",
            "var",
            "s",
            "=",
            "`a\nb`"
        ]
    );
    assert_eq!(tokens[0].span, Span::from(3..10));
    assert_eq!(tokens[1].kind, EventKind::Ident(NameRole::Package));
    assert_eq!(tokens[4].kind, EventKind::Ident(NameRole::Assignment));
    let mut closure = Vec::new();
    parse(source, |event| closure.push(event)).unwrap();
    assert_eq!(tokens, closure);
}

#[test]
fn declarations_calls_and_control_headers_have_structural_roles() {
    let source = r#"package sample
type Pair[A, B any] struct { Left A; Right B }
func (p *Pair[A, B]) Read() A { return p.Left }
func Choose[T ~int | ~float64](x T) T { return x }
func use(xs []int, i int) {
    if x := xs[i]; x > 0 { _ = Choose[int](x) }
    pair := Pair[int, string]{Left: 3, Right: "字"}
    _ = pair.Read()
    _ = xs[i:len(xs):cap(xs)]
}"#;
    let mut names = Vec::new();
    for event in events(source) {
        assert_ne!(event.kind, EventKind::Error);
        if let EventKind::Ident(role) = event.kind {
            names.push((span_text(source, event.span), role));
        }
    }
    for expected in [
        ("Pair", NameRole::TypeDefinition),
        ("A", NameRole::TypeParameter),
        ("Left", NameRole::Field),
        ("p", NameRole::Receiver),
        ("Read", NameRole::Method),
        ("Left", NameRole::Property),
        ("Choose", NameRole::Function),
        ("Choose", NameRole::Call),
        ("i", NameRole::Variable),
        ("Left", NameRole::Key),
        ("Read", NameRole::MethodCall),
    ] {
        assert!(names.contains(&expected), "{expected:?}");
    }
}

#[test]
fn type_parameter_and_array_ambiguity_follows_the_trailing_comma() {
    let source = "package p\nconst N, M = 2, 3\ntype Array [N * M]int\ntype Generic[P *M,] []P";
    let tokens = events(source);
    assert!(!tokens.iter().any(|e| e.kind == EventKind::Error));
    let params: Vec<_> = tokens
        .iter()
        .filter(|e| e.kind == EventKind::Ident(NameRole::TypeParameter))
        .map(|e| span_text(source, e.span))
        .collect();
    assert_eq!(params, ["P"]);
}

#[test]
fn incomplete_syntax_reports_an_ordered_error_and_keeps_later_tokens() {
    for text in [
        "package p\nfunc f( {\nvar 世界 = 42",
        "package p\nfunc f() { x[1:",
        "package p\nfunc f(",
    ] {
        let tokens = events(text);
        assert_eq!(
            tokens.iter().filter(|e| e.kind == EventKind::Error).count(),
            1
        );
        assert_eq!(tokens.last().unwrap().span.end as usize, text.len());
    }
    let nested = format!(
        "package p\nvar x = {}1{}",
        "(".repeat(10000),
        ")".repeat(10000)
    );
    assert!(events(&nested).iter().any(|e| e.kind == EventKind::Error));
}

#[test]
fn every_utf8_prefix_of_a_generic_function_terminates() {
    let source = "package 示例\nfunc F[T any](xs []T) T { /*🙂*/ x := xs[0]; if true { println(\"字\") }; return x }";
    for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
        let prefix = &source[..end];
        events(prefix);
    }
}

#[test]
fn type_arguments_preserve_inner_roles_and_elided_literals_keep_keys() {
    let source = r#"package example
const N = 3
func Make[T any]() T { var x T; return x }
var a = Make[struct { Field [N]int }]()
func f() Point { return {X: a.Field[0]} }
"#;
    let stream = events(source);
    assert!(!stream.iter().any(|e| e.kind == EventKind::Error));
    for (needle, role) in [
        ("Field [", NameRole::Field),
        ("N]int", NameRole::Variable),
        ("X:", NameRole::Key),
        ("Field[", NameRole::Property),
    ] {
        let start = source.find(needle).unwrap() as u32;
        assert!(
            stream
                .iter()
                .any(|e| e.span.start == start && e.kind == EventKind::Ident(role)),
            "{needle}"
        );
    }
}

#[test]
fn calling_a_literal_returning_an_instance_keeps_the_enclosing_body() {
    let source = r#"package p
type Box[T any] struct{ V T }
func f[T any](v T) {
    func(x T) Box[T] { return Box[T]{V: x} }(v)
}"#;
    let output = collect(source, ParseOptions { reductions: true }).unwrap();
    assert_eq!(output.error, None);
    let (Section::Body(id), _) = output.sections().last().unwrap() else {
        panic!("missing enclosing function body");
    };
    assert_eq!(span_text(source, output.tokens[id as usize].span), "f");
}
