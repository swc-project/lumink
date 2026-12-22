use lumink_parser_lua::{
    Error, Event, EventKind as E, LuaVersion, ParseOptions, Role, Sink, TokenKind as T, collect,
    parse, parse_with, parse_with_options, reduction::ReductionKind as R, span_text,
};

#[derive(Default)]
struct Events(Vec<Event>);

impl Sink for Events {
    fn event(&mut self, event: Event) {
        self.0.push(event);
    }
}

fn events(source: &str) -> Vec<Event> {
    let mut sink = Events::default();
    parse_with(source, &mut sink as &mut dyn Sink).unwrap();
    let mut end = 0;
    for event in &sink.0 {
        let text = span_text(source, event.span);
        if let E::Token(..) = event.kind {
            assert!(!text.is_empty());
            assert!(span_text(source, end..event.span.start).trim().is_empty());
            end = event.span.end;
        }
    }
    assert!(source[end as usize..].trim().is_empty());
    sink.0
}

#[test]
fn long_delimiters_escapes_and_unicode() {
    let source = "#!/bin/lua\r\n--[==[ ]] ]=]==]\nlocal 名字 = [=[😀]]]=]\nreturn 'a\\\r\nb\\z \n c', .2e+5, 0xA.Bp-2 --[=text";
    let tokens: Vec<_> = events(source)
        .into_iter()
        .filter_map(|event| match event.kind {
            E::Token(kind, _) => Some((kind, span_text(source, event.span))),
            E::Error(error) => panic!("{error:?}"),
            _ => None,
        })
        .collect();
    assert_eq!(
        tokens,
        [
            (T::Shebang, "#!/bin/lua"),
            (T::LongComment, "--[==[ ]] ]=]==]"),
            (T::Local, "local"),
            (T::Name, "名字"),
            (T::Assign, "="),
            (T::LongString, "[=[😀]]]=]"),
            (T::Return, "return"),
            (T::String, "'a\\\r\nb\\z \n c'"),
            (T::Comma, ","),
            (T::Number, ".2e+5"),
            (T::Comma, ","),
            (T::Number, "0xA.Bp-2"),
            (T::Comment, "--[=text")
        ]
    );
}

#[test]
fn comment_boundaries_survive_direct_scanning_and_two_token_lookahead() {
    #[derive(Default)]
    struct Boundaries {
        events: Vec<Event>,
        comments: Vec<(u32, bool)>,
    }

    impl Sink for Boundaries {
        fn event(&mut self, event: Event) {
            assert!(!matches!(
                event.kind,
                E::Token(T::Comment | T::LongComment, _)
            ));
            self.events.push(event);
        }

        fn comment(
            &mut self,
            kind: T,
            span: lumink_parser_lua::Span,
            previous_end: u32,
            last: bool,
        ) {
            self.comments.push((previous_end, last));
            self.events.push(Event {
                kind: E::Token(kind, Role::Plain),
                span,
                recovered: false,
            });
        }
    }

    let source = concat!(
        "-- start\r\n\n--[[two]]\n",
        "local -- name\n x = f -- first\n -- second\n ?. -- third\n ()",
        " --[=[unfinished",
    );
    let mut expected = Events::default();
    let mut actual = Boundaries::default();
    parse_with_options(
        source,
        ParseOptions {
            version: LuaVersion::LuaJit,
            reductions: false,
        },
        &mut expected,
    )
    .unwrap();
    parse_with_options(
        source,
        ParseOptions {
            version: LuaVersion::LuaJit,
            reductions: false,
        },
        &mut actual,
    )
    .unwrap();
    assert_eq!(actual.events, expected.0);
    let end = |s: &str| (source.find(s).unwrap() + s.len()) as u32;
    assert_eq!(
        actual.comments,
        [
            (0, false),
            (end("-- start"), true),
            (end("local"), true),
            (end("= f"), false),
            (end("-- first"), true),
            (end("?."), true),
            (end("()"), true),
        ]
    );
    assert!(actual.events.windows(2).any(|pair| matches!(
        pair[0].kind,
        E::Token(T::LongComment, _)
    ) && pair[1].kind
        == E::Error(Error::UnfinishedLiteral)
        && pair[0].span == pair[1].span));

    // Compare comment context with the complete physical token stream
    // across statement batches, including boundaries between reductions.
    let source = "local x = f -- one\n -- two\n (x) -- three\n".repeat(400);
    let mut expected = Vec::new();
    for (start, _) in source.match_indices("local") {
        let end = |text: &str| (start + source[start..].find(text).unwrap() + text.len()) as u32;
        expected.extend([
            (end("= f"), false),
            (end("-- one"), true),
            (end("(x)"), true),
        ]);
    }
    for reductions in [false, true] {
        let options = ParseOptions {
            reductions,
            ..Default::default()
        };
        let mut direct = Boundaries::default();
        parse_with_options(&source, options, &mut direct).unwrap();
        assert_eq!(direct.comments, expected);
        let mut replay = Boundaries::default();
        collect(&source, options).unwrap().replay(&mut replay);
        assert_eq!(replay.comments, expected);
    }
}

#[test]
fn operators_reduce_at_lua_binding_powers() {
    let source = "return -a^b^c..d..e+f*g, a-b-c, a^ -b, not a or b and c, a|b~c&d<<e";
    let output = collect(
        source,
        ParseOptions {
            reductions: true,
            ..Default::default()
        },
    )
    .unwrap();
    let reductions: Vec<_> = output
        .reductions()
        .filter(|e| matches!(e.kind, R::Atom(_) | R::Unary(_) | R::Binary(_)))
        .map(|e| span_text(source, e.span))
        .collect();
    assert_eq!(
        reductions.join(" "),
        "a b c ^ ^ - d e f g * + .. .. a b - c - a b - ^ a not b c and or a b c d e << & ~ |"
    );
}

#[test]
fn long_right_associative_chains_reduce_from_the_last_operator() {
    for op in ["..", "^"] {
        let source = format!("return {}x", format!("x{op}").repeat(10_000));
        let output = collect(
            &source,
            ParseOptions {
                reductions: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(events(&source) == output.events());
        assert!(
            output
                .events()
                .iter()
                .all(|e| !e.recovered && !matches!(e.kind, E::Error(_)))
        );
        let operators = output
            .reductions()
            .filter(|r| matches!(r.kind, R::Binary(_)))
            .map(|r| r.span.start as usize);
        assert!(operators.eq(source.rmatch_indices(op).map(|(start, _)| start)));
    }
}

#[test]
fn suffixes_and_assignment_targets_are_not_replayed() {
    let source = "a --first\n .b(x)[i].c, d = f(), { k --key\n = v }; t:m{}; (g) 'x'";
    let events = events(source);
    let names: Vec<_> = events
        .iter()
        .filter_map(|event| {
            if let E::Token(T::Name, role) = event.kind {
                Some((span_text(source, event.span), role))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        names,
        [
            ("a", Role::Variable),
            ("b", Role::FieldCallee),
            ("x", Role::Variable),
            ("i", Role::Variable),
            ("c", Role::Field),
            ("d", Role::Variable),
            ("f", Role::Callee),
            ("k", Role::TableKey),
            ("v", Role::Variable),
            ("t", Role::Variable),
            ("m", Role::Method),
            ("g", Role::Variable),
        ]
    );
    let parsed = collect(
        source,
        ParseOptions {
            reductions: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(parsed.events(), events);
    assert_eq!(
        parsed
            .reductions()
            .filter(|e| e.kind == R::CallStatement)
            .count(),
        2
    );
    assert_eq!(
        parsed
            .reductions()
            .filter(|e| matches!(e.kind, R::Call(_)))
            .count(),
        4
    );
    assert!(parsed.reductions().any(|e| e.kind
        == R::Assignment {
            targets: 2,
            values: 2
        }));
}

#[test]
fn global_is_contextual_only_in_lua_55() {
    assert_eq!(LuaVersion::default(), LuaVersion::Lua55);
    let source = "local global = print; global(); global = t.global; global -- name\n x = 1";
    for version in LuaVersion::ALL {
        let options = ParseOptions {
            version,
            reductions: false,
        };
        let output = collect(source, options).unwrap();
        let kinds: Vec<_> = output
            .events()
            .iter()
            .filter_map(|event| match event.kind {
                E::Token(kind, _) if span_text(source, event.span) == "global" => Some(kind),
                _ => None,
            })
            .collect();
        let declaration = if version == LuaVersion::Lua55 {
            T::Global
        } else {
            T::Name
        };
        assert_eq!(
            kinds,
            [T::Name, T::Name, T::Name, T::Name, declaration],
            "{version:?}"
        );
    }
}

#[test]
fn lua_55_attributes_declarations_and_named_varargs() {
    let source = r#"
global <const> *
global a, b<const> = 1, 2
local <const> x, y<close> = a, nil
global function collect(first, ...rest) return first, rest.n, ... end
"#;
    let output = collect(
        source,
        ParseOptions {
            reductions: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(output.events(), events(source));
    let names = output
        .events()
        .iter()
        .filter_map(|event| {
            assert!(
                !event.recovered && !matches!(event.kind, E::Error(_)),
                "{event:?}"
            );
            match event.kind {
                E::Token(T::Name, role) if role != Role::Attribute => {
                    Some((span_text(source, event.span), role))
                }
                _ => None,
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            ("a", Role::Global),
            ("b", Role::Global),
            ("x", Role::Local),
            ("y", Role::Local),
            ("a", Role::Variable),
            ("collect", Role::GlobalFunction),
            ("first", Role::Parameter),
            ("rest", Role::Parameter),
            ("first", Role::Variable),
            ("rest", Role::Variable),
            ("n", Role::Field),
        ]
    );
    let attributes = output
        .reductions()
        .filter_map(|step| match step.kind {
            R::Binding { attribute } | R::GlobalDefault { attribute } => {
                Some(attribute.map(|s| span_text(source, s)))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        attributes,
        [
            Some("const"),
            None,
            Some("const"),
            Some("const"),
            Some("close")
        ]
    );
}

#[test]
fn numbers_and_goto_follow_the_selected_dialect() {
    let source = "goto label; return 0b101ULL, 1LL, 2.0i, 0x1_ff";
    for version in LuaVersion::ALL {
        let mut tokens = vec![];
        parse_with_options(
            source,
            ParseOptions {
                version,
                reductions: false,
            },
            &mut |event: Event| {
                if let E::Token(kind, _) = event.kind {
                    tokens.push((kind, span_text(source, event.span)));
                }
            },
        )
        .unwrap();
        assert_eq!(tokens[0].0 == T::Name, version == LuaVersion::Lua51);
        let numbers: Vec<_> = tokens
            .iter()
            .filter(|(kind, _)| *kind == T::Number)
            .map(|(_, s)| *s)
            .collect();
        if version == LuaVersion::LuaJit {
            assert_eq!(numbers, ["0b101ULL", "1LL", "2.0i", "0x1_ff"]);
        } else {
            assert_eq!(numbers, ["0", "1", "2.0", "0x1"]);
        }
    }
}

#[test]
fn recovery_progresses_through_incomplete_input_and_depth_limits() {
    for fragment in [
        "local n = '😀\n",
        "local m =\n",
        "t.\n",
        "local function f(a,\n",
        "f(,)\n",
        "if x then\n",
        "local k = { [y] = \n",
    ] {
        let source = format!("{fragment}local kept = 1");
        let events = events(&source);
        assert!(
            events.iter().any(|e| matches!(e.kind, E::Error(_))),
            "{source}"
        );
        assert!(
            events
                .iter()
                .any(|e| e.kind == E::Token(T::Name, Role::Local)
                    && span_text(&source, e.span) == "kept"),
            "{source}"
        );
    }
    for open in ["(", "{", "function() return ", "not ", "f(", "t["] {
        let source = format!("return {}x", open.repeat(10_000));
        let events = events(&source);
        assert!(
            events
                .iter()
                .any(|e| e.kind == E::Error(Error::NestingLimit))
        );
        assert!(events.len() < source.len() * 4);
    }
    for source in ["--[==[abc]=]", "[=[", "return 'unfinished\\"] {
        assert!(
            events(source)
                .iter()
                .any(|e| e.kind == E::Error(Error::UnfinishedLiteral))
        );
    }
}

#[test]
fn a_real_long_closer_wins_over_apparent_statement_boundaries() {
    for prefix in ["", "--"] {
        let source = format!("{prefix}[==[\nlocal hidden = 1\n]==]\nlocal kept = 2");
        let names: Vec<_> = events(&source)
            .into_iter()
            .filter_map(|event| match event.kind {
                E::Token(T::Name, _) => Some(span_text(&source, event.span)),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["kept"]);
    }
}

#[test]
fn unfinished_brackets_do_not_rescan_the_suffix_or_mask_later_declarations() {
    for source in ["--[[broken\nprint('ok')", "local s=[=[broken\nprint 'ok'"] {
        assert!(
            events(source)
                .iter()
                .any(|e| e.kind == E::Token(T::Name, Role::Callee)
                    && span_text(source, e.span) == "print")
        );
    }
    let source = format!(
        "{}local kept = [==[ok]==]",
        "local lost = [=[text\n".repeat(10_000)
    );
    let events = events(&source);
    assert_eq!(
        events
            .iter()
            .filter(|e| e.kind == E::Error(Error::UnfinishedLiteral))
            .count(),
        10_000
    );
    assert!(
        events
            .iter()
            .any(|e| e.kind == E::Token(T::Name, Role::Local)
                && span_text(&source, e.span) == "kept")
    );
    assert!(
        events
            .iter()
            .any(|e| e.kind == E::Token(T::LongString, Role::Plain)
                && span_text(&source, e.span) == "[==[ok]==]")
    );
}

#[test]
fn jit_extensions_match_emmylua_token_boundaries() {
    use emmylua_parser::{LuaLanguageLevel, LuaParser, ParserConfig};

    for source in [
        "const x, y = 1_000, 0b1010; const function f(a) return a + x end",
        "while true do continue end; const.continue = 42; continue()",
        "x += 1; x -= 1; x *= 1; x /= 1; x %= 1; x ^= 1; x ..= y",
        "x |= 1; x &= 1; x <<= 1; x >>= 1; x ~>>= 1; x ~= 1",
        "return !x && y || z, a ~= b, c != d, x ~>> 2, a ?? b",
        "return a ? b ? c : d : e, a ? (b:call()) : c",
        "obj?.field = 1; return obj?.[key], a?.b?.:method(), a:bbb?.()",
        "local f = x -> x + 1; local g = |x, y| -> do return x + y end; return || -> 1",
    ] {
        let tree = LuaParser::parse(source, ParserConfig::with_level(LuaLanguageLevel::LuaJIT));
        assert!(
            !tree.has_syntax_errors(),
            "{source} {:?}",
            tree.get_errors()
        );
        let reference: Vec<_> = tree
            .get_red_root()
            .descendants_with_tokens()
            .filter_map(|el| el.into_token())
            .filter(|token| !token.text().trim().is_empty())
            .map(|token| {
                let range = token.text_range();
                (u32::from(range.start()), u32::from(range.end()))
            })
            .collect();
        let mut actual = Vec::new();
        parse_with_options(
            source,
            ParseOptions {
                version: LuaVersion::LuaJit,
                reductions: false,
            },
            &mut |event: Event| match event.kind {
                E::Token(..) => actual.push((event.span.start, event.span.end)),
                E::Error(e) => panic!("{source} {e:?} {:?}", event.span),
                _ => {}
            },
        )
        .unwrap();
        assert_eq!(actual, reference, "{source}");
    }
}

#[test]
fn jit_operators_and_conditional_colons_reduce_in_expression_order() {
    let source = "return !a && b || c ?? d ? x ? y : z : p ~>> 1 + q, a ~= b";
    let parsed = collect(
        source,
        ParseOptions {
            version: LuaVersion::LuaJit,
            reductions: true,
        },
    )
    .unwrap();
    assert!(
        parsed
            .events()
            .iter()
            .all(|e| !matches!(e.kind, E::Error(_)))
    );
    let reductions: Vec<_> = parsed
        .reductions()
        .filter(|e| {
            matches!(
                e.kind,
                R::Atom(_) | R::Unary(_) | R::Binary(_) | R::Conditional
            )
        })
        .map(|e| span_text(source, e.span))
        .collect();
    assert_eq!(
        reductions.join(" "),
        "a ! b && c || d ?? x y z ? p 1 q + ~>> ? a b ~="
    );
}

#[test]
fn lookahead_preserves_comments_before_array_calls_and_keys() {
    // A table tests for a named key before an array expression consumes
    // the same name. A following field can introduce a second call.
    let source = "return { f --one\n --[[two]] (), obj.run --three\n 's', k --four\n = v }";
    let names = events(source)
        .into_iter()
        .filter_map(|event| match event.kind {
            E::Token(T::Name | T::Comment | T::LongComment, role) => {
                Some((span_text(source, event.span), role))
            }
            E::Error(error) => panic!("{error:?}"),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            ("f", Role::Callee),
            ("--one", Role::Plain),
            ("--[[two]]", Role::Plain),
            ("obj", Role::Variable),
            ("run", Role::FieldCallee),
            ("--three", Role::Plain),
            ("k", Role::TableKey),
            ("--four", Role::Plain),
            ("v", Role::Variable),
        ]
    );
}

#[test]
fn safe_calls_preserve_trivia_and_distinguish_soft_keywords() {
    let source = "const 名 = f --one\n ?. --two\n (); 名?.g?.(); continue = 2; const(); continue;";
    let mut tokens = Vec::new();
    parse_with_options(
        source,
        ParseOptions {
            version: LuaVersion::LuaJit,
            reductions: false,
        },
        &mut |event: Event| match event.kind {
            E::Token(kind, role) => tokens.push((span_text(source, event.span), kind, role)),
            E::Error(e) => panic!("{e:?} {:?}", event.span),
            _ => {}
        },
    )
    .unwrap();
    let names = tokens
        .iter()
        .copied()
        .filter(|(_, kind, _)| {
            matches!(
                kind,
                T::Name | T::Const | T::Continue | T::Comment | T::Safe
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            ("const", T::Const, Role::Plain),
            ("名", T::Name, Role::Local),
            ("f", T::Name, Role::Callee),
            ("--one", T::Comment, Role::Plain),
            ("?.", T::Safe, Role::Plain),
            ("--two", T::Comment, Role::Plain),
            ("名", T::Name, Role::Variable),
            ("?.", T::Safe, Role::Plain),
            ("g", T::Name, Role::FieldCallee),
            ("?.", T::Safe, Role::Plain),
            ("continue", T::Name, Role::Variable),
            ("const", T::Name, Role::Callee),
            ("continue", T::Continue, Role::Plain),
        ]
    );
    parse("const = 1; continue(); return a ?? b", |event| {
        assert!(!matches!(
            event.kind,
            E::Token(T::Const | T::Continue | T::Coalesce, _)
        ));
    })
    .unwrap();
}

#[test]
fn jit_recovery_bounds_recursive_short_forms() {
    for prefix in ["a ? b : ", "x -> ", "|| -> ", "|x| -> do return "] {
        let source = format!("local r = {}v\nlocal kept = print", prefix.repeat(8000));
        let mut limit = false;
        let mut kept = false;
        parse_with_options(
            &source,
            ParseOptions {
                version: LuaVersion::LuaJit,
                reductions: false,
            },
            &mut |event: Event| {
                limit |= event.kind == E::Error(Error::NestingLimit);
                kept |= event.kind == E::Token(T::Name, Role::Local)
                    && span_text(&source, event.span) == "kept";
            },
        )
        .unwrap();
        assert!(limit && kept, "{prefix}");
    }
}

#[test]
fn keyword_lookup_compares_the_entire_name_at_any_distance_from_eof() {
    for (name, expected) in [
        ("if", T::If),
        ("return", T::Return),
        ("function", T::Function),
        ("rxxxxn", T::Name),
        ("functiOn", T::Name),
        ("function1", T::Name),
        ("long_identifier", T::Name),
    ] {
        for tail in ["", "…", " + something", "; -- trailing"] {
            let source = format!("{name}{tail}");
            let token = events(&source)
                .into_iter()
                .find(|event| matches!(event.kind, E::Token(..)))
                .unwrap();
            assert!(
                matches!(token.kind, E::Token(kind, _) if kind == expected),
                "{source}"
            );
            assert_eq!(span_text(&source, token.span), name);
        }
    }
}

#[test]
fn unicode_lookahead_preserves_keywords_and_utf8_boundaries() {
    let source = "if… then return名, localx, 名_1 end😀";
    let tokens = events(source)
        .into_iter()
        .filter_map(|e| match e.kind {
            E::Token(kind, _) => Some((kind, span_text(source, e.span))),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        [
            (T::If, "if"),
            (T::Invalid, "…"),
            (T::Then, "then"),
            (T::Name, "return名"),
            (T::Comma, ","),
            (T::Name, "localx"),
            (T::Comma, ","),
            (T::Name, "名_1"),
            (T::End, "end"),
            (T::Invalid, "😀"),
        ]
    );
}

#[test]
fn syntax_is_independent_of_reductions_and_replay_keeps_event_order() {
    use lumink_parser_lua::reduction::Reduction;

    #[derive(Debug, PartialEq)]
    enum Fact {
        Syntax(Event),
        Reduction(Reduction),
    }

    #[derive(Default)]
    struct Record(Vec<Fact>);

    impl Sink for Record {
        fn event(&mut self, event: Event) {
            self.0.push(Fact::Syntax(event));
        }

        fn reduction(&mut self, reduction: Reduction) {
            self.0.push(Fact::Reduction(reduction));
        }
    }

    let source = format!(
        "{}{}",
        "local a = f -- call\n ?. -- args\n (π); a.x = 1 -- note\n".repeat(180),
        "local broken =\nlocal function f(p) return f(p) end\n-- tail"
    );
    let mut syntax = Vec::new();
    for reductions in [false, true] {
        let options = ParseOptions {
            version: LuaVersion::LuaJit,
            reductions,
        };
        let file = collect(&source, options).unwrap();
        assert_eq!(file.reductions().len() != 0, reductions);
        let mut direct = Record::default();
        parse_with_options(&source, options, &mut direct).unwrap();
        let mut replay = Record::default();
        file.replay(&mut replay);
        assert_eq!(direct.0, replay.0);
        let mut raw = Vec::new();
        parse_with_options(&source, options, &mut |e| raw.push(e)).unwrap();
        assert_eq!(raw, file.events());
        raw.clear();
        file.replay(&mut |e| raw.push(e));
        assert_eq!(raw, file.events());
        if reductions {
            assert_eq!(file.events(), syntax);
        } else {
            syntax.extend_from_slice(file.events());
            assert!(direct.0.iter().all(|e| matches!(e, Fact::Syntax(_))));
        }
    }
}

#[test]
fn a_damaged_initializer_rolls_back_only_its_own_reductions() {
    let source = "local ok = f\nlocal print = a.b +\nlocal next = print\n";
    let file = collect(
        source,
        ParseOptions {
            reductions: true,
            ..Default::default()
        },
    )
    .unwrap();
    let recovered: Vec<_> = file
        .events()
        .iter()
        .filter(|event| event.recovered)
        .map(|event| span_text(source, event.span))
        .collect();
    assert_eq!(recovered, ["print", "a", "b"]);
    let bindings: Vec<_> = file
        .reductions()
        .filter(|r| matches!(r.kind, R::Binding { .. }))
        .map(|r| span_text(source, r.span))
        .collect();
    assert_eq!(bindings, ["ok", "next"]);
    assert!(
        !file
            .reductions()
            .any(|r| matches!(r.kind, R::Binary(_) | R::Atom(T::Invalid)))
    );
}
