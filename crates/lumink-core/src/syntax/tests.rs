use super::*;
#[cfg(debug_assertions)]
use crate::InvalidOutput;

fn assert_runs(syntax: &VscodeSyntax, expected: &[(ByteRange, &[&str])]) {
    assert_eq!(syntax.runs().len(), expected.len());
    for ((range, stack), (expected_range, names)) in syntax.runs().zip(expected) {
        assert_eq!(range, *expected_range);
        assert_eq!(stack, *names);
    }
}

#[test]
fn open_layers_keep_parent_order_across_gaps_and_line_breaks() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.open_layer(0, &["root"]);
    builder.open_layer(0, &[]);
    builder.open_layer(0, &["string"]);
    builder.push_layer((0..1).into(), &["open"]);
    builder.open_layer(1, &["empty"]);
    builder.close_layer(1);
    builder.close_layer(5);
    builder.close_layer(5);
    builder.close_layer(5);
    assert_runs(
        &builder.finish("'\r\né").unwrap(),
        &[
            ((0..1).into(), &["root", "string", "open"]),
            ((3..5).into(), &["root", "string"]),
        ],
    );
}

#[test]
fn an_unfinished_layer_is_reported_before_assembly() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.open_layer(0, &["root"]);
    assert!(matches!(
        builder.finish("x"),
        Err(crate::InvalidOutput::VscodeLayer(0))
    ));
}

#[test]
fn adjacent_spans_keep_tuple_lengths_and_layer_order() {
    // Revisit the first slice after changing its length and its address.
    static NAMES: [&str; 65] = {
        let mut names = ["first"; 65];
        names[1] = "second";
        names[64] = "third";
        names
    };
    // Exercise dense and sparse runs.
    for (repeats, width) in [(1, 4), (16, 64), (16, 4096)] {
        let source = "x".repeat(width);
        let mut builder = VscodeSyntaxBuilder::new();
        builder.push_layer((0..4 * repeats).into(), &["root"]);
        for n in 0..repeats {
            let i = n * 4;
            builder.push_layer((i..i + 1).into(), &NAMES[..1]);
            builder.push_layer((i + 1..i + 3).into(), &["inner"]);
            builder.push_layer((i + 1..i + 2).into(), &NAMES[..2]);
            builder.push_layer((i + 2..i + 3).into(), &NAMES[64..]);
            builder.push_layer((i + 3..i + 4).into(), &NAMES[..1]);
        }
        let syntax = builder.finish(&source).unwrap();
        let mut runs = syntax
            .runs()
            .map(|(range, scopes)| (range, scopes.to_vec()));
        for n in 0..repeats {
            let i = n * 4;
            assert_eq!(
                runs.next(),
                Some(((i..i + 1).into(), vec!["root", "first"]))
            );
            assert_eq!(
                runs.next(),
                Some((
                    (i + 1..i + 2).into(),
                    vec!["root", "inner", "first", "second"]
                ))
            );
            assert_eq!(
                runs.next(),
                Some(((i + 2..i + 3).into(), vec!["root", "inner", "third"]))
            );
            assert_eq!(
                runs.next(),
                Some(((i + 3..i + 4).into(), vec!["root", "first"]))
            );
        }
        assert!(runs.next().is_none());
    }
}

#[test]
fn colliding_layer_edges_share_prefixes_across_slices_and_exact_runs() {
    // All names have the same short length. Exercise the probe limit and
    // the sibling table, including a tuple whose first scope takes its slot.
    const NAMES: [&str; 16] = [
        "aa", "ab", "ac", "ad", "ae", "af", "ag", "ah", "ai", "aj", "ak", "al", "am", "an", "ao",
        "ap",
    ];
    for exact in [false, true] {
        let mut builder = VscodeSyntaxBuilder::new();
        for (i, name) in NAMES.iter().enumerate() {
            let start = 4 * i as u32;
            let tuple = Box::leak(Box::new([*name, "xx"]));
            let other = Box::leak(name.to_string().into_boxed_str());
            let single = Box::leak(Box::new([&*other]));
            builder.push_layer((start..start + 1).into(), tuple);
            builder.push_layer((start + 1..start + 2).into(), single);
            builder.push_layer((start + 1..start + 2).into(), &["xx"]);
            builder.push_layer((start + 2..start + 3).into(), &tuple[..1]);
            builder.push_layer((start + 3..start + 4).into(), single);
        }
        if exact {
            builder.push_run((0..1).into(), &["aa", "xx"]);
        }
        let syntax = builder.finish(&"x".repeat(4 * NAMES.len())).unwrap();
        assert_eq!(syntax.nodes.len(), 2 * NAMES.len());
        assert_eq!(syntax.runs().len(), 4 * NAMES.len());
        for (i, (_, stack)) in syntax.runs().enumerate() {
            let expected = [NAMES[i / 4], "xx"];
            let depth = if i % 4 < 2 { 2 } else { 1 };
            assert_eq!(stack, &expected[..depth]);
        }
    }
}

#[test]
fn prefix_ids_survive_appending_deeper_paths() {
    let mut builder = VscodeSyntaxBuilder::new();
    let names = ["scope"; 16];
    let mut start = 0;
    for len in 1..=names.len() {
        for n in 1..=len {
            builder.push_run((start..start + 1).into(), &names[..n]);
            start += 1;
        }
    }
    let syntax = builder.finish(&"x".repeat(start as usize)).unwrap();
    assert_eq!(syntax.nodes.len(), names.len());
    for (_, id) in &syntax.ranges {
        assert_eq!(syntax.stack(*id).len(), *id);
    }
}

#[test]
fn siblings_are_interned_by_content_across_the_lookup_boundary() {
    let mut builder = VscodeSyntaxBuilder::new();
    let names = [
        "aa", "bb", "cc", "dd", "ee", "ff", "gg", "hh", "ii", "jj", "kk", "ll",
    ];
    for (i, name) in names.into_iter().enumerate() {
        builder.push_run((i as u32..i as u32 + 1).into(), &["root", name]);
    }
    for (i, name) in names.into_iter().rev().enumerate() {
        let other = Box::leak(name.to_owned().into_boxed_str());
        let start = (names.len() + i) as u32;
        builder.push_run((start..start + 1).into(), &["root", other]);
    }
    let syntax = builder.finish(&"x".repeat(2 * names.len())).unwrap();
    assert_eq!(syntax.nodes.len(), 1 + names.len());
    assert!(
        syntax
            .runs()
            .map(|(_, path)| path.leaf().unwrap())
            .eq(names.into_iter().chain(names.into_iter().rev()))
    );
}

#[test]
fn borrowed_stacks_follow_only_their_own_parents() {
    let mut builder = VscodeSyntaxBuilder::new();
    for (i, scopes) in [
        &["a"][..],
        &["a", "b"],
        &["a", "b", "c"],
        &["a", "b", "d"],
        &["a", "e"],
    ]
    .into_iter()
    .enumerate()
    {
        builder.push_run((i as u32..i as u32 + 1).into(), scopes);
    }
    let syntax = builder.finish("abcde").unwrap();
    let stacks = syntax.runs().map(|(_, s)| s).collect::<Vec<_>>();
    assert_eq!(stacks[0].parent(), None);
    assert_eq!(stacks[3].parent(), Some(stacks[1]));
    assert_eq!(stacks[4].parent(), Some(stacks[0]));
    assert_eq!(stacks[3].leaf(), Some("d"));
    assert!(stacks[3].contains("b"));
    assert!(!stacks[3].contains("c"));
    assert!(stacks[3].iter_rev().eq(["d", "b", "a"]));
    assert_eq!(stacks[3].len(), 3);
    assert!(!stacks[3].is_empty());
    let mut buffer = Vec::with_capacity(3);
    let ptr = buffer.as_ptr();
    stacks[3].write_to(&mut buffer);
    assert_eq!(buffer, ["a", "b", "d"]);
    stacks[0].write_to(&mut buffer);
    assert_eq!(buffer, ["a"]);
    assert_eq!(buffer.as_ptr(), ptr);
}

#[test]
fn styling_shared_prefixes_checks_parents_without_flattening() {
    use crate::{LanguageMetadata, Legend, Mode, PreparedTheme, Style, StylePatch, VscodeSelector};

    let metadata = LanguageMetadata::new(
        "test",
        &[],
        Legend {
            token_types: &[],
            token_modifiers: &[],
        },
        &[Mode::Combined],
    );
    let inherited = StylePatch {
        italic: Some(true),
        ..StylePatch::default()
    };
    let direct = StylePatch {
        bold: Some(true),
        ..StylePatch::default()
    };
    let theme = PreparedTheme::new_vscode(
        &metadata,
        Style::default(),
        &[
            (VscodeSelector::parse("meta").unwrap(), inherited),
            (VscodeSelector::parse("meta > string").unwrap(), direct),
        ],
    );
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run((0..1).into(), &["source", "meta", "string"]);
    builder.push_run((1..2).into(), &["source", "meta", "group", "string"]);
    let syntax = builder.finish("ab").unwrap();
    let styles = syntax.styles(&theme);
    assert_eq!(styles[syntax.ranges[0].1], Some(inherited.overlay(direct)));
    assert_eq!(styles[syntax.ranges[1].1], Some(inherited));
}

#[test]
fn equality_across_documents_compares_names_in_order() {
    let mut first = VscodeSyntaxBuilder::new();
    first.push_run((0..1).into(), &["a", "b"]);
    let first = first.finish("x").unwrap();
    let mut second = VscodeSyntaxBuilder::new();
    second.push_run((0..1).into(), &["b", "a"]);
    second.push_run((1..2).into(), &["a", "b"]);
    let second = second.finish("xy").unwrap();
    let stack = first.runs().next().unwrap().1;
    let mut runs = second.runs();
    assert_ne!(stack, runs.next().unwrap().1);
    assert_eq!(stack, runs.next().unwrap().1);
}

#[test]
fn deep_paths_keep_different_roots() {
    let mut builder = VscodeSyntaxBuilder::new();
    // Runs share a long suffix but have different outer layers.
    for (i, root) in [&["first"], &["second"], &["second"], &["first"]]
        .into_iter()
        .enumerate()
    {
        let range: ByteRange = (i as u32..i as u32 + 1).into();
        builder.push_layer(range, root);
        for _ in 0..128 {
            builder.push_layer(range, &["shared"]);
        }
        builder.push_layer(range, &["leaf"]);
    }
    let syntax = builder.finish("abcd").unwrap();
    let roots: Vec<_> = syntax
        .runs()
        .map(|(_, stack)| stack.iter_rev().last().unwrap())
        .collect();
    assert_eq!(roots, ["first", "second", "second", "first"]);
    assert_eq!(
        syntax
            .ranges
            .iter()
            .map(|r| r.1)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        2
    );
}

#[test]
fn large_tuple_vocabularies_keep_each_path() {
    static NAMES: [&str; 257] = ["scope"; 257];
    let source = "x".repeat(NAMES.len());
    let mut builder = VscodeSyntaxBuilder::new();
    for i in 0..NAMES.len() {
        builder.push_layer((i as u32..i as u32 + 1).into(), &NAMES[..=i]);
    }
    let syntax = builder.finish(&source).unwrap();
    assert_eq!(syntax.runs().len(), NAMES.len());
    for (i, (_, stack)) in syntax.runs().enumerate() {
        assert_eq!(stack, &NAMES[..=i]);
    }
}

#[test]
fn sparse_gaps_keep_exact_runs_and_line_breaks_at_utf8_boundaries() {
    let source = "é".repeat(1024) + "\r\nab\nç\r";
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer((0..source.len() as u32).into(), &["root"]);
    builder.push_layer((12..2052).into(), &["inner"]);
    builder.push_run((8..20).into(), &["custom"]);
    builder.push_run((1024..1030).into(), &["custom"]);
    let syntax = builder.finish(&source).unwrap();
    assert_runs(
        &syntax,
        &[
            ((0..8).into(), &["root"][..]),
            ((8..20).into(), &["custom"][..]),
            ((20..1024).into(), &["root", "inner"][..]),
            ((1024..1030).into(), &["custom"][..]),
            ((1030..2048).into(), &["root", "inner"][..]),
            ((2050..2052).into(), &["root", "inner"][..]),
            ((2053..2055).into(), &["root"][..]),
        ],
    );
}

#[test]
fn nested_layers_match_a_pointwise_scope_model() {
    for width in [256u32, 4096] {
        let mut source = "x".repeat(width as usize);
        source.replace_range(14..17, "\r\nx");
        let mut builder = VscodeSyntaxBuilder::new();
        static A: &[&str] = &["a", "repeat"];
        static B: &[&str] = &["b"];
        let mut model = Vec::new();
        for index in 0..200u32 {
            // Alternate shared endpoints and fully contained children.
            let range = ByteRange {
                start: index / 2,
                end: 230 - index.div_ceil(2),
            };
            let scopes = if index % 3 == 0 { A } else { B };
            builder.push_layer(range, scopes);
            model.push((range, scopes));
        }
        let syntax = builder.finish(&source).unwrap();
        let mut sample = syntax.runs().peekable();
        for offset in 0..width {
            if let Some((range, _)) = sample.peek()
                && range.end == offset
            {
                sample.next();
            }
            let actual = sample.peek().filter(|(r, _)| r.contains(&offset));
            if matches!(source.as_bytes()[offset as usize], b'\r' | b'\n') {
                assert!(actual.is_none());
            } else {
                let expected: Vec<_> = model
                    .iter()
                    .filter(|(range, _)| range.contains(&offset))
                    .flat_map(|(_, scopes)| scopes.iter().copied())
                    .collect();
                if expected.is_empty() {
                    assert!(actual.is_none());
                } else {
                    assert_eq!(actual.unwrap().1, expected.as_slice());
                }
            }
        }
    }
}

#[cfg(debug_assertions)]
#[test]
fn invalid_layer_order_and_crossings_are_reported_at_the_offending_layer() {
    for (outer, inner) in [(2..4, 0..1), (0..2, 0..3), (0..3, 2..4)] {
        let mut builder = VscodeSyntaxBuilder::new();
        builder.push_layer((0..5).into(), &["source"]);
        builder.push_layer(outer.into(), &["outer"]);
        builder.push_layer(inner.into(), &["inner"]);
        assert!(matches!(
            builder.finish("abcde"),
            Err(InvalidOutput::VscodeLayer(2))
        ));
    }
}

#[test]
fn exact_runs_cover_gaps_before_between_and_after_layers() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer((1..4).into(), &["left"]);
    builder.push_layer((2..4).into(), &["nested"]);
    builder.push_layer((5..8).into(), &["right"]);
    for range in [0..1, 2..6, 9..10] {
        builder.push_run(range.into(), &["exact"]);
    }
    assert_runs(
        &builder.finish("abcdefghij").unwrap(),
        &[
            ((0..1).into(), &["exact"][..]),
            ((1..2).into(), &["left"][..]),
            ((2..6).into(), &["exact"][..]),
            ((6..8).into(), &["right"][..]),
            ((9..10).into(), &["exact"][..]),
        ],
    );
}

#[test]
fn exact_runs_replace_covered_bytes_across_layer_boundaries() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run((1..3).into(), &["a"]);
    builder.push_layer((0..7).into(), &["source.yaml"]);
    builder.push_run_in_context((3..5).into(), 0, 1, || &["b"]);
    builder.push_layer((2..4).into(), &["nested"]);
    let integrated = builder.finish("abcdefg").unwrap();
    assert_runs(
        &integrated,
        &[
            ((0..1).into(), &["source.yaml"][..]),
            ((1..3).into(), &["a"][..]),
            ((3..5).into(), &["b"][..]),
            ((5..7).into(), &["source.yaml"][..]),
        ],
    );
}

#[test]
fn exact_run_resumes_inside_a_sibling_after_covering_a_subtree() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer((2..7).into(), &["left"]);
    builder.push_layer((3..6).into(), &["covered"]);
    builder.push_layer((4..5).into(), &["nested"]);
    builder.push_layer((7..14).into(), &["right"]);
    builder.push_layer((7..10).into(), &["leaf"]);
    builder.push_layer((10..12).into(), &["line-break"]);
    builder.push_run((3..8).into(), &["exact"]);

    assert_runs(
        &builder.finish("\r\nabcdefgh\r\nij").unwrap(),
        &[
            ((2..3).into(), &["left"][..]),
            ((3..8).into(), &["exact"]),
            ((8..10).into(), &["right", "leaf"]),
            ((12..14).into(), &["right"]),
        ],
    );
}

#[test]
fn indexed_layer_stacks_preserve_order_duplicates_and_exact_runs() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer((0..6).into(), &["source"]);
    builder.push_layer((0..2).into(), &["meta", "meta"]);
    builder.push_layer((1..2).into(), &["leaf"]);
    builder.push_layer((4..6).into(), &["meta", "meta"]);
    builder.push_run((6..7).into(), &["source", "meta", "meta"]);
    let syntax = builder.finish("ab\r\ncd!").unwrap();
    assert_runs(
        &syntax,
        &[
            ((0..1).into(), &["source", "meta", "meta"][..]),
            ((1..2).into(), &["source", "meta", "meta", "leaf"][..]),
            ((4..6).into(), &["source", "meta", "meta"][..]),
            ((6..7).into(), &["source", "meta", "meta"][..]),
        ],
    );
    assert_eq!(
        syntax
            .ranges
            .iter()
            .map(|r| r.1)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        2
    );
}

#[test]
fn exact_runs_and_layers_share_interned_stacks() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer((0..3).into(), &["root"]);
    builder.push_run_in_context((1..2).into(), 0, 0, || &["root"]);
    let result = builder.finish("abc").unwrap();
    assert_eq!(result.nodes.len(), 1);
    assert_eq!(result.runs().len(), 3);
}

#[test]
fn builder_reuses_parents_and_replaces_siblings_within_one_document() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run_in_context((0..1).into(), 0, 0, || &["parent"]);
    builder.push_run_in_context((1..2).into(), 1, 1, || &["parent", "child"]);
    builder.push_run((2..3).into(), &["separator"]);
    builder.push_run_in_context((3..4).into(), 0, 0, || panic!("parent was rebuilt"));
    builder.push_run_in_context((4..5).into(), 1, 2, || &["parent", "sibling"]);
    builder.push_run_in_context((5..6).into(), 1, 2, || panic!("sibling was rebuilt"));
    assert_runs(
        &builder.finish("abcdef").unwrap(),
        &[
            ((0..1).into(), &["parent"][..]),
            ((1..2).into(), &["parent", "child"][..]),
            ((2..3).into(), &["separator"][..]),
            ((3..4).into(), &["parent"][..]),
            ((4..5).into(), &["parent", "sibling"][..]),
            ((5..6).into(), &["parent", "sibling"][..]),
        ],
    );

    let mut other = VscodeSyntaxBuilder::new();
    other.push_run_in_context((0..1).into(), 0, 0, || &["new document"]);
    assert_runs(
        &other.finish("x").unwrap(),
        &[((0..1).into(), &["new document"])],
    );
}

#[test]
fn scoped_runs_resume_their_prefix_after_absolute_runs_and_siblings() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.enter_scopes(&["source", "parent"]);
    builder.push_scoped_run((0..1).into(), &["one"]);
    builder.enter_scopes(&["nested", "nested"]);
    builder.push_run((1..2).into(), &["absolute"]);
    builder.push_run_in_context((2..3).into(), 0, 7, || &["indent"]);
    builder.push_scoped_run((3..4).into(), &[]);
    builder.leave_scopes(2);
    builder.push_scoped_run((4..5).into(), &["two"]);
    builder.leave_scopes(2);
    builder.push_scoped_run((5..6).into(), &["other"]);
    assert_runs(
        &builder.finish("abcdef").unwrap(),
        &[
            ((0..1).into(), &["source", "parent", "one"]),
            ((1..2).into(), &["absolute"]),
            ((2..3).into(), &["indent"]),
            ((3..4).into(), &["source", "parent", "nested", "nested"]),
            ((4..5).into(), &["source", "parent", "two"]),
            ((5..6).into(), &["other"]),
        ],
    );
}

#[test]
fn builder_retains_deep_contexts_across_stack_table_growth() {
    let mut builder = VscodeSyntaxBuilder::new();
    let names = ["outer"; 96];
    let count = names.len() as u32;
    for index in 0..count {
        let depth = index as usize;
        builder.push_run_in_context((index..index + 1).into(), depth, depth, || &names[..=depth]);
    }
    for index in count..2 * count {
        let depth = (2 * count - 1 - index) as usize;
        builder.push_run_in_context((index..index + 1).into(), depth, depth, || {
            panic!("stack was rebuilt")
        });
    }
    let syntax = builder.finish(&"x".repeat(2 * names.len())).unwrap();
    assert_eq!(syntax.nodes.len(), names.len());
    for (index, (_, scopes)) in syntax.runs().enumerate() {
        assert_eq!(scopes, &names[..=index.min(2 * names.len() - 1 - index)]);
    }
}

#[test]
fn sparse_depths_and_large_context_keys_do_not_alias_cached_runs() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run_in_context((0..1).into(), 0, u32::MAX as usize, || &["first"]);
    builder.push_run_in_context((1..2).into(), usize::MAX, 0, || &["deep"]);
    if usize::BITS > 32 {
        builder.push_run_in_context((2..3).into(), 0, usize::MAX, || &["large"]);
    }
    let at = if usize::BITS > 32 { 3 } else { 2 };
    builder.push_run_in_context((at..at + 1).into(), 0, u32::MAX as usize, || &["first"]);
    let syntax = builder.finish(&"abcd"[..at as usize + 1]).unwrap();
    let names: Vec<_> = syntax
        .runs()
        .map(|(_, scopes)| scopes.leaf().unwrap())
        .collect();
    if usize::BITS > 32 {
        assert_eq!(names, ["first", "deep", "large", "first"]);
    } else {
        assert_eq!(names, ["first", "deep", "first"]);
    }
}

#[cfg(debug_assertions)]
#[test]
fn cached_runs_share_range_validation_with_explicit_runs() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run_in_context((0..1).into(), 0, 7, || &["name"]);
    builder.push_run((1..3).into(), &["separator"]);
    builder.push_run_in_context((2..4).into(), 0, 7, || panic!("context was rebuilt"));
    assert_eq!(
        builder.finish("abcd").unwrap_err(),
        InvalidOutput::VscodeOverlap(2)
    );
}

#[cfg(debug_assertions)]
#[test]
fn exact_runs_require_ordered_disjoint_utf8_ranges_and_nonempty_stacks() {
    let source = "éa\r\nxy";
    for (first, second, index) in [
        ((1..2).into(), None, 0),
        ((0..0).into(), None, 0),
        ((0..4).into(), None, 0),
        ((4..5).into(), None, 0),
        ((5..8).into(), None, 0),
        ((5..6).into(), Some((0..2).into()), 1),
    ] {
        let mut builder = VscodeSyntaxBuilder::new();
        builder.push_run(first, &["region"]);
        if let Some(second) = second {
            builder.push_run(second, &["region"]);
        }
        let result = builder.finish(source);
        assert_eq!(result.unwrap_err(), InvalidOutput::VscodeRun(index));
    }
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run((0..2).into(), &[]);
    let result = builder.finish(source);
    assert_eq!(result.unwrap_err(), InvalidOutput::VscodeRun(0));
}

#[test]
fn integer_layers_share_prefixes_with_nested_layers_and_exact_runs() {
    #[derive(Clone, Copy)]
    struct TestVocab;
    impl ScopeVocabulary for TestVocab {
        const NAMES: &'static [&'static str] = &["", "leaf", "other", "outer"];
        const GROUPS: &'static [&'static [u16]] = &[&[3, 1], &[2, 1], &[1, 3]];
    }
    type Seq = ScopeSequence<TestVocab>;
    // Five nonempty layers per block. Cross the 64-layer cache threshold.
    for blocks in [1u32, 12, 13, 1000] {
        let source = "abcd\r\n".repeat(blocks as usize);
        for exact in [false, true] {
            let mut ids = LayerBuilder::<Seq>::new();
            let mut old = VscodeSyntaxBuilder::new();
            if exact {
                ids.push_run((0..1).into(), &["outer", "leaf"]);
                old.push_run((0..1).into(), &["outer", "leaf"]);
            }
            for i in 0..blocks {
                let start = i * 6;
                let layers: &[(u32, u32, u32, &'static [&'static str])] = &[
                    (0, 0, 4, &["outer", "leaf"]),
                    (0, 4, 0, &[]),
                    (0, 1, 4, &["outer", "leaf"]),
                    (1, 2, 3, &["outer"]),
                    (1, 2, 1, &["leaf"]),
                    (2, 3, 5, &["other", "leaf"]),
                    (3, 6, 6, &["leaf", "outer"]),
                ];
                for &(a, b, id, names) in layers {
                    let range = (start + a..start + b).into();
                    ids.push_layer(range, Seq::new(id));
                    old.push_layer(range, names);
                }
            }
            let left = old.finish(&source).unwrap();
            let right = ids.finish(&source).unwrap();
            assert_eq!(left.nodes.len(), right.nodes.len());
            assert_eq!(left.runs().len(), right.runs().len());
            for ((a, x), (b, y)) in left.runs().zip(right.runs()) {
                assert_eq!(a, b);
                assert!(x.iter_rev().eq(y.iter_rev()));
            }
        }
    }
}

#[test]
fn integer_cache_overflow_preserves_all_paths() {
    #[derive(Clone, Copy)]
    struct Dense;
    impl ScopeVocabulary for Dense {
        const NAMES: &'static [&'static str] = &[
            "", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
        ];
        const GROUPS: &'static [&'static [u16]] = &[];
    }
    type Id = ScopeSequence<Dense>;
    let mut ids = LayerBuilder::<Id>::new();
    let mut widths = 0;
    // 13^3 distinct leaf paths exceed the fixed cache limit. Visit twice.
    for _ in 0..2 {
        for a in 1..=13 {
            for b in 1..=13 {
                for c in 1..=13 {
                    for v in [a, b, c] {
                        ids.push_layer((widths..widths + 1).into(), Id::new(v));
                    }
                    widths += 1;
                }
            }
        }
    }
    let out = ids.finish(&"x".repeat(widths as usize)).unwrap();
    assert_eq!(out.nodes.len(), 13 + 169 + 2197);
    assert_eq!(out.runs().len(), widths as usize);
    for (i, (range, stack)) in out.runs().enumerate() {
        let v = [i / 169, i / 13, i].map(|n| Dense::NAMES[1 + n % 13]);
        assert_eq!(range, (i as u32..i as u32 + 1).into());
        assert_eq!(stack, v.as_slice());
    }
}
