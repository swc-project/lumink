use super::*;
use crate::span_text;

#[test]
fn a_standalone_pipe_keeps_the_marker_out_of_its_description() {
    let source = "---| 说明\n---|compact more";
    let mut pieces = Vec::new();
    parse(source, |event| {
        if matches!(event.kind, E::ProseMarker | E::Description) {
            pieces.push((event.kind, span_text(source, event.span)));
        }
    })
    .unwrap();
    assert_eq!(
        pieces,
        [
            (E::ProseMarker, "|"),
            (E::Description, "说明"),
            (E::ProseMarker, "|compact"),
            (E::Description, "more"),
        ]
    );
}

#[test]
fn check_the_full_absolute_range_before_emitting() {
    let mut calls = 0;
    assert_eq!(
        parse_with_options(
            "---",
            ParseOptions {
                offset: u32::MAX - 2,
                reductions: false
            },
            &mut |_| calls += 1
        ),
        Err(SourceTooLarge)
    );
    assert_eq!(calls, 0);
    parse_with_options(
        "---",
        ParseOptions {
            offset: u32::MAX - 3,
            reductions: false,
        },
        &mut |e: Event| assert_eq!(e.span.end, u32::MAX),
    )
    .unwrap();
}

#[test]
fn roles_and_type_reductions_share_absolute_utf8_spans() {
    let text = "local 名字\n  ---@class 容器<T>: Parent<T>\r\n  ---@field public 运行? fun(值: T): table<string, T[]>";
    let offset = text.find("---").unwrap();
    let mut names = Vec::new();
    let mut stack = 0;
    parse_with_options(
        &text[offset..],
        ParseOptions {
            offset: offset as u32,
            reductions: true,
        },
        &mut |e: Event| {
            let word = span_text(text, e.span);
            match e.kind {
                E::Name(role) => names.push((word, role)),
                E::Type(ty) => match ty {
                    Type::Unknown | Type::Object | Type::Named => stack += 1,
                    Type::Array => assert!(stack >= 1),
                    Type::Function { returns: count, .. } | Type::Union(count) => {
                        stack -= count as i64 - 1
                    }
                    Type::Member(_) => {
                        assert!(stack >= 2);
                        stack -= 1;
                    }
                    Type::Apply(target) => {
                        if let To::Field(Key::Name(key)) = target {
                            assert_eq!(span_text(text, key), "运行");
                        }
                        assert!(stack >= 1);
                        stack -= 1;
                    }
                },
                _ => assert!(!word.is_empty()),
            }
        },
    )
    .unwrap();
    assert_eq!(stack, 0);
    assert_eq!(
        names,
        [
            ("容器", N::Class),
            ("T", N::Generic),
            ("Parent", N::Base),
            ("T", N::Type),
            ("运行", N::Field),
            ("值", N::FunctionParameter),
            ("T", N::Type),
            ("table", N::Type),
            ("string", N::Type),
            ("T", N::Type)
        ]
    );
}

#[test]
fn bound_nesting_but_not_width_and_recover_at_the_next_tag() {
    for (input, limited) in [
        ("(".repeat(10_000), true),
        ("fun(): ".repeat(10_000), true),
        ("table<A,".repeat(10_000), true),
        ("A|".repeat(10_000), false),
        ("keyof ".repeat(10_000), false),
    ] {
        let source = format!("---@type {input}T\n---@param 后续 boolean");
        let (mut hit, mut found) = (false, false);
        parse(&source, |event| {
            let text = span_text(&source, event.span);
            hit |= event.kind == E::NestingLimit;
            found |= event.kind == E::Name(N::Parameter) && text == "后续";
        })
        .unwrap();
        assert_eq!(limited, hit);
        assert!(found);
    }
}

#[test]
fn truncation_never_splits_a_character_or_leaves_a_type_on_the_stack() {
    for text in [
        "---@alias 模板<T> { [K in keyof T]?: T[K]|nil }\n---@param x fun(值: T): string",
        "---@alias A\n---| '😀'\n---| {a: number, fn: fun(...: string): (x: T, y: U)}",
        "--[==[@as fun(a: string): 表]==]",
        "---@cast obj.名 +Foo, -nil\n---@diagnostic disable-next-line: missing-name",
        "---@cast 服务 +fun(): (名: string, 回调: fun()), -nil",
        "---@param ... [integer, fun()]\n---@return fun(), [string, fun()]",
        "---@type `return 文字`\n---@field ['名'] table<string, { x: T }>",
    ] {
        for end in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
            let text = &text[..end];
            let mut stack = 0;
            parse_with_options(
                text,
                ParseOptions {
                    offset: 0,
                    reductions: true,
                },
                &mut |e: Event| {
                    span_text(text, e.span);
                    if let E::Type(ty) = e.kind {
                        match ty {
                            Type::Named | Type::Unknown | Type::Object => stack += 1,
                            Type::Array => assert!(stack > 0),
                            Type::Member(_) | Type::Apply(_) => stack -= 1,
                            Type::Function { returns: count, .. } | Type::Union(count) => {
                                stack -= count as i64 - 1
                            }
                        }
                        assert!(stack >= 0);
                    }
                },
            )
            .unwrap();
            assert_eq!(stack, 0, "{text}");
        }
    }
}

#[test]
fn distinguish_type_destinations_without_reparsing_the_comment() {
    let source = concat!(
        "---@class Task\n---@field ['run'] fun()\n---@operator call: Task\n",
        "---@param ... fun()\n---@return integer, fun()\n",
        "---@cast cb +fun(), -nil\n---@type [integer, fun()]",
    );
    let mut types = Vec::new();
    let mut syntax = Vec::new();
    parse_with_options(
        source,
        ParseOptions {
            reductions: true,
            ..Default::default()
        },
        &mut |event: Event| match event.kind {
            E::Type(ty) => types.push(ty),
            _ => syntax.push(event),
        },
    )
    .unwrap();
    let mut bare = Vec::new();
    parse(source, |event| bare.push(event)).unwrap();
    assert_eq!(bare, syntax);
    let targets: Vec<_> = types
        .iter()
        .filter_map(|ty| match ty {
            Type::Apply(target) => Some(*target),
            _ => None,
        })
        .collect();
    let [
        To::Discard, // Index type, consumed before the field value.
        To::Field(Key::Literal(key)),
        To::Call,
        To::Vararg,
        To::Return,
        To::Return,
        To::Cast(add, Cast::Add),
        To::Cast(remove, Cast::Remove),
        To::Local,
    ] = targets.as_slice()
    else {
        panic!("{targets:?}");
    };
    assert_eq!(span_text(source, *key), "'run'");
    assert_eq!(span_text(source, *add), "cb");
    assert_eq!(add, remove);
    assert!(types.contains(&Type::Member(Key::Position(2))));
}

#[test]
fn type_reductions_are_optional_and_cannot_leak_between_groups() {
    let source = "---@type fun(名: string): T[]";
    let mut buffer = Buffer::default();
    let mut syntax = Vec::new();
    parse(source, |e| syntax.push(e)).unwrap();
    assert!(!syntax.iter().any(|e| matches!(e.kind, E::Type(_))));
    let full = buffer
        .parse(
            source,
            ParseOptions {
                reductions: true,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(full.len() > syntax.len());
    assert!(
        full.iter()
            .filter(|e| !matches!(e.kind, E::Type(_)))
            .eq(&syntax)
    );
    let next = buffer.parse("--- plain", ParseOptions::default()).unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].span, (0..9).into());
}
