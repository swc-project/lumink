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
        builder.push_layer(0..4 * repeats, &["root"]);
        for n in 0..repeats {
            let i = n * 4;
            builder.push_layer(i..i + 1, &NAMES[..1]);
            builder.push_layer(i + 1..i + 2, &NAMES[..2]);
            builder.push_layer(i + 2..i + 3, &NAMES[64..]);
            builder.push_layer(i + 3..i + 4, &NAMES[..1]);
            builder.push_layer(i + 1..i + 3, &["inner"]);
        }
        let syntax = builder.finish(&source).unwrap();
        let mut runs = syntax
            .runs()
            .map(|(range, scopes)| (range, scopes.to_vec()));
        for n in 0..repeats {
            let i = n * 4;
            assert_eq!(runs.next(), Some((i..i + 1, vec!["root", "first"])));
            assert_eq!(
                runs.next(),
                Some((i + 1..i + 2, vec!["root", "first", "second", "inner"]))
            );
            assert_eq!(
                runs.next(),
                Some((i + 2..i + 3, vec!["root", "third", "inner"]))
            );
            assert_eq!(runs.next(), Some((i + 3..i + 4, vec!["root", "first"])));
        }
        assert!(runs.next().is_none());
    }
}

#[test]
fn prefix_ids_survive_appending_deeper_paths() {
    let mut builder = VscodeSyntaxBuilder::new();
    let names = ["scope"; 16];
    let mut start = 0;
    for len in 1..=names.len() {
        for n in 1..=len {
            builder.push_run(start..start + 1, &names[..n]);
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
        builder.push_run(i as u32..i as u32 + 1, &["root", name]);
    }
    for (i, name) in names.into_iter().rev().enumerate() {
        let other = Box::leak(name.to_owned().into_boxed_str());
        let start = (names.len() + i) as u32;
        builder.push_run(start..start + 1, &["root", other]);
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
        builder.push_run(i as u32..i as u32 + 1, scopes);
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
    builder.push_run(0..1, &["source", "meta", "string"]);
    builder.push_run(1..2, &["source", "meta", "group", "string"]);
    let syntax = builder.finish("ab").unwrap();
    let styles = syntax.styles(&theme);
    assert_eq!(styles[syntax.ranges[0].1], Some(inherited.overlay(direct)));
    assert_eq!(styles[syntax.ranges[1].1], Some(inherited));
}

#[test]
fn equality_across_documents_compares_names_in_order() {
    let mut first = VscodeSyntaxBuilder::new();
    first.push_run(0..1, &["a", "b"]);
    let first = first.finish("x").unwrap();
    let mut second = VscodeSyntaxBuilder::new();
    second.push_run(0..1, &["b", "a"]);
    second.push_run(1..2, &["a", "b"]);
    let second = second.finish("xy").unwrap();
    let stack = first.runs().next().unwrap().1;
    let mut runs = second.runs();
    assert_ne!(stack, runs.next().unwrap().1);
    assert_eq!(stack, runs.next().unwrap().1);
}

#[test]
fn deep_paths_keep_different_roots() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer(0..1, &["first"]);
    builder.push_layer(1..3, &["second"]);
    builder.push_layer(3..4, &["first"]);
    // Runs share a long suffix but have different outer layers.
    for _ in 0..128 {
        builder.push_layer(0..4, &["shared"]);
    }
    builder.push_layer(0..2, &["leaf"]);
    builder.push_layer(2..4, &["leaf"]);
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
        builder.push_layer(i as u32..i as u32 + 1, &NAMES[..=i]);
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
    builder.push_layer(0..source.len() as u32, &["root"]);
    builder.push_layer(12..2052, &["inner"]);
    builder.push_run(8..20, &["custom"]);
    builder.push_run(1024..1030, &["custom"]);
    let syntax = builder.finish(&source).unwrap();
    assert_runs(
        &syntax,
        &[
            (0..8, &["root"][..]),
            (8..20, &["custom"][..]),
            (20..1024, &["root", "inner"][..]),
            (1024..1030, &["custom"][..]),
            (1030..2048, &["root", "inner"][..]),
            (2050..2052, &["root", "inner"][..]),
            (2053..2055, &["root"][..]),
        ],
    );
}

#[test]
fn dense_and_sparse_boundaries_match_a_pointwise_scope_model() {
    for width in [256u32, 4096] {
        let mut source = "x".repeat(width as usize);
        source.replace_range(14..17, "\r\nx");
        let mut builder = VscodeSyntaxBuilder::new();
        static A: &[&str] = &["a", "repeat"];
        static B: &[&str] = &["b"];
        let mut model = Vec::new();
        for index in 0..200u32 {
            // Combine crossings, out-of-order starts and simultaneous changes.
            let range = (index * 17 % 61)..(97 + index * 13 % 71);
            let scopes = if index % 3 == 0 { A } else { B };
            builder.push_layer(range.clone(), scopes);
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

#[test]
fn identical_layer_boundaries_work_on_both_sides_of_inline_capacity() {
    // Two layers use four links in addition to one head per offset.
    for len in [27u32, 28] {
        let mut builder = VscodeSyntaxBuilder::new();
        builder.push_layer(0..len, &["root"]);
        builder.push_layer(0..len, &["nested"]);
        let syntax = builder.finish(&"x".repeat(len as usize)).unwrap();
        assert_runs(&syntax, &[(0..len, &["root", "nested"][..])]);
    }
}

#[test]
fn exact_runs_replace_covered_bytes_across_layer_boundaries() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run(1..3, &["a"]);
    builder.push_layer(0..7, &["source.yaml"]);
    builder.push_run_in_context(3..5, 0, 1, || &["b"]);
    builder.push_layer(2..4, &["nested"]);
    let integrated = builder.finish("abcdefg").unwrap();
    assert_runs(
        &integrated,
        &[
            (0..1, &["source.yaml"][..]),
            (1..3, &["a"][..]),
            (3..5, &["b"][..]),
            (5..7, &["source.yaml"][..]),
        ],
    );
}

#[test]
fn indexed_layer_stacks_preserve_order_duplicates_and_exact_runs() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_layer(0..6, &["source"]);
    builder.push_layer(0..2, &["meta", "meta"]);
    builder.push_layer(1..4, &["leaf"]);
    builder.push_layer(4..6, &["meta", "meta"]);
    builder.push_run(6..7, &["source", "meta", "meta"]);
    let syntax = builder.finish("ab\r\ncd!").unwrap();
    assert_runs(
        &syntax,
        &[
            (0..1, &["source", "meta", "meta"][..]),
            (1..2, &["source", "meta", "meta", "leaf"][..]),
            (4..6, &["source", "meta", "meta"][..]),
            (6..7, &["source", "meta", "meta"][..]),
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
    builder.push_layer(0..3, &["root"]);
    builder.push_run_in_context(1..2, 0, 0, || &["root"]);
    let result = builder.finish("abc").unwrap();
    assert_eq!(result.nodes.len(), 1);
    assert_eq!(result.runs().len(), 3);
}

#[test]
fn builder_reuses_parents_and_replaces_siblings_within_one_document() {
    let mut builder = VscodeSyntaxBuilder::new();
    builder.push_run_in_context(0..1, 0, 0, || &["parent"]);
    builder.push_run_in_context(1..2, 1, 1, || &["parent", "child"]);
    builder.push_run(2..3, &["separator"]);
    builder.push_run_in_context(3..4, 0, 0, || panic!("parent was rebuilt"));
    builder.push_run_in_context(4..5, 1, 2, || &["parent", "sibling"]);
    builder.push_run_in_context(5..6, 1, 2, || panic!("sibling was rebuilt"));
    assert_runs(
        &builder.finish("abcdef").unwrap(),
        &[
            (0..1, &["parent"][..]),
            (1..2, &["parent", "child"][..]),
            (2..3, &["separator"][..]),
            (3..4, &["parent"][..]),
            (4..5, &["parent", "sibling"][..]),
            (5..6, &["parent", "sibling"][..]),
        ],
    );

    let mut other = VscodeSyntaxBuilder::new();
    other.push_run_in_context(0..1, 0, 0, || &["new document"]);
    assert_runs(&other.finish("x").unwrap(), &[(0..1, &["new document"])]);
}

#[test]
fn builder_retains_deep_contexts_across_stack_table_growth() {
    let mut builder = VscodeSyntaxBuilder::new();
    let names = ["outer"; 96];
    let count = names.len() as u32;
    for index in 0..count {
        let depth = index as usize;
        builder.push_run_in_context(index..index + 1, depth, depth, || &names[..=depth]);
    }
    for index in count..2 * count {
        let depth = (2 * count - 1 - index) as usize;
        builder.push_run_in_context(index..index + 1, depth, depth, || {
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
    builder.push_run_in_context(0..1, 0, u32::MAX as usize, || &["first"]);
    builder.push_run_in_context(1..2, usize::MAX, 0, || &["deep"]);
    if usize::BITS > 32 {
        builder.push_run_in_context(2..3, 0, usize::MAX, || &["large"]);
    }
    let at = if usize::BITS > 32 { 3 } else { 2 };
    builder.push_run_in_context(at..at + 1, 0, u32::MAX as usize, || &["first"]);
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
    builder.push_run_in_context(0..1, 0, 7, || &["name"]);
    builder.push_run(1..3, &["separator"]);
    builder.push_run_in_context(2..4, 0, 7, || panic!("context was rebuilt"));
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
        (1..2, None, 0),
        (0..0, None, 0),
        (0..4, None, 0),
        (4..5, None, 0),
        (5..8, None, 0),
        (5..6, Some(0..2), 1),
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
    builder.push_run(0..2, &[]);
    let result = builder.finish(source);
    assert_eq!(result.unwrap_err(), InvalidOutput::VscodeRun(0));
}
