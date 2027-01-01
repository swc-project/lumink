use super::{captures, stacks};
use lumink_scanners::{astro::Astro, svelte::Svelte};

const BRACKET: &str = "punctuation.bracket";
const TAG_MARK: &str = "tag.punctuation.special";
const SVELTE: &str = "source.svelte";
const ASTRO: &str = "source.astro";

#[test]
fn malformed_character_class_does_not_hold_the_template_open() {
    let svelte = "{x => /[abc}<img>\n{y => /ok/.test(y)}<b>yes</b>";
    let vue = "<template>{{x => /[abc}}<img>\n{{y => /ok/.test(y)}}<b>yes</b></template>";
    for tokens in [
        captures(Svelte, svelte),
        captures(Astro, svelte),
        captures(lumink_scanners::vue::Vue, vue),
    ] {
        assert!(tokens.contains(&("img", "tag")));
        assert!(tokens.contains(&("/ok/", "string.regex")));
        assert!(tokens.contains(&("b", "tag")));
    }
    let same_line = "{x => /[abc}<img>".repeat(512);
    let runs = stacks(Svelte, &same_line);
    assert_eq!(
        runs.iter()
            .filter(|(text, stack)| *text == "img" && stack.ends_with(&["entity.name.tag.svelte"]))
            .count(),
        512
    );
    super::check_prefixes(Svelte, svelte);
    super::check_prefixes(lumink_scanners::vue::Vue, vue);
}

#[test]
fn unfinished_regex_releases_the_binding_and_the_next_line() {
    let src = "{xs.some(x => /oops)}<img>\r\n{y => /ok/.test(y)}<b>yes</b>";
    let zed = captures(Svelte, src);
    assert!(zed.contains(&("/", "operator")));
    assert!(zed.contains(&("img", "tag")));
    assert!(zed.contains(&("/ok/", "string.regex")));
    assert!(zed.contains(&("b", "tag")));
    let vs = stacks(Svelte, src);
    assert!(
        vs.iter()
            .any(|(text, stack)| *text == "img" && stack.ends_with(&["entity.name.tag.svelte"]))
    );
    assert!(
        vs.iter()
            .any(|(text, stack)| *text == "/ok/" && stack.ends_with(&["string.regexp.ts"]))
    );
    super::check_prefixes(Svelte, src);
}

#[test]
fn arrow_regex_does_not_consume_the_following_html() {
    fn check(
        lang: impl lumink_core::Language<Error = lumink_core::InvalidOutput> + Copy,
        source: &str,
        tag: &str,
    ) {
        let zed = captures(lang, source);
        assert!(zed.contains(&(r"/\{/", "string.regex")));
        assert_eq!(
            zed.iter().filter(|&&token| token == ("b", "tag")).count(),
            2
        );
        assert!(!zed.iter().any(|&(word, _)| word == "OK"));
        let vs = stacks(lang, source);
        assert_eq!(
            vs.iter()
                .filter(|(word, scopes)| *word == "b" && scopes.last() == Some(&tag))
                .count(),
            2
        );
        super::check_prefixes(lang, source);
    }
    let binding = r"{xs.some(x => /\{/.test(x))}<b>OK</b>";
    check(Svelte, binding, "entity.name.tag.svelte");
    check(Astro, binding, "entity.name.tag.astro");
    check(
        lumink_scanners::vue::Vue,
        r"<template>{{ xs.filter(x => /\{/.test(x)).length }}<b>OK</b></template>",
        "entity.name.tag.html",
    );
    check(
        lumink_scanners::angular_html::AngularHtml,
        r"{{ items.filter(x => /\{/.test(x)).length }}<b>OK</b>",
        "entity.name.tag.html",
    );
}

#[test]
fn svelte_text_stops_at_bindings_and_tags() {
    let source =
        "Lead<p title='text'>Hello &amp; A & B {user}!</p>\r\n{#if ok}\r\n  <b>徽章</b>\r\n{/if}";
    let runs = stacks(Svelte, source);
    let text = runs
        .iter()
        .filter_map(|(word, stack)| (stack == &[SVELTE, "text.svelte"]).then_some(*word))
        .collect::<Vec<_>>();
    assert_eq!(text, ["Hello &amp; A & B ", "!", "  ", "徽章"]);
    assert!(runs.contains(&("Lead", vec![SVELTE])));
    assert!(captures(Svelte, source).contains(&("user", "variable")));
    for (word, scopes) in stacks(
        Svelte,
        "<script>let x = 1;</script><style>p{color:red}</style>",
    ) {
        assert!(!scopes.contains(&"text.svelte"), "{word}");
    }
    assert!(stacks(Astro, "<p>ok</p>").contains(&("ok", vec![ASTRO])));
    super::check_prefixes(Svelte, source);
}

#[test]
fn component_and_property_captures_preserve_their_overlapping_ranges() {
    assert_eq!(
        captures(Svelte, "<User.Card title='ok' {mode} />"),
        [
            ("<", "tag.punctuation.bracket"),
            ("User.Card", "tag"),
            ("User.Card", "tag.component.type.constructor"),
            ("title", "attribute"),
            ("title", "tag.property"),
            ("=", "operator"),
            ("'ok'", "string"),
            ("{", BRACKET),
            ("mode", "variable"),
            ("}", BRACKET),
            ("/>", "tag.punctuation.bracket"),
        ]
    );
    let runs = stacks(Svelte, "<svelte:window on:resize={f}/>");
    assert_eq!(
        runs[1],
        (
            "svelte",
            vec![
                SVELTE,
                "meta.scope.tag.svelte:window.svelte",
                "meta.tag.start.svelte",
                "keyword.control.svelte"
            ]
        )
    );
    assert_eq!(runs[3].0, "window");
    assert_eq!(runs[3].1.last(), Some(&"entity.name.tag.svelte"));
}

#[test]
fn directives_split_names_and_modifiers_without_losing_the_value_context() {
    let source = "<input on:click|once={save} bind:value={name}/>";
    assert_eq!(
        captures(Svelte, source),
        [
            ("<", "tag.punctuation.bracket"),
            ("input", "tag"),
            ("on", "attribute.function"),
            (":", TAG_MARK),
            ("click", "attribute"),
            ("|", "punctuation.delimiter"),
            ("once", "attribute.special"),
            ("=", "operator"),
            ("{", BRACKET),
            ("save", "variable"),
            ("}", BRACKET),
            ("bind", "attribute.function"),
            (":", TAG_MARK),
            ("value", "attribute"),
            ("=", "operator"),
            ("{", BRACKET),
            ("name", "variable"),
            ("}", BRACKET),
            ("/>", "tag.punctuation.bracket"),
        ]
    );
    let runs = stacks(Svelte, source);
    let tag = "meta.tag.void.svelte";
    let on = "meta.directive.on.svelte";
    assert_eq!(
        &runs[3..12],
        [
            ("on", vec![SVELTE, tag, on, "keyword.control.svelte"]),
            (
                ":",
                vec![SVELTE, tag, on, "punctuation.definition.keyword.svelte"]
            ),
            ("click", vec![SVELTE, tag, on, "entity.name.type.svelte"]),
            ("|", vec![SVELTE, tag, on, "punctuation.separator.svelte"]),
            ("once", vec![SVELTE, tag, on, "support.function.svelte"]),
            (
                "=",
                vec![SVELTE, tag, on, "punctuation.separator.key-value.svelte"]
            ),
            (
                "{",
                vec![SVELTE, tag, on, "punctuation.section.embedded.begin.svelte"]
            ),
            (
                "save",
                vec![
                    SVELTE,
                    tag,
                    on,
                    "meta.embedded.expression.svelte",
                    "source.ts",
                    "variable.other.readwrite.ts"
                ]
            ),
            (
                "}",
                vec![SVELTE, tag, on, "punctuation.section.embedded.end.svelte"]
            ),
        ]
    );
    assert!(runs.contains(&(
        "value",
        vec![
            SVELTE,
            tag,
            "meta.directive.bind.svelte",
            "entity.name.type.svelte"
        ]
    )));
}

#[test]
fn svelte_blocks_own_only_their_headers() {
    let source = "{#if ok}{@html value}{:else}no{/if}";
    assert_eq!(
        captures(Svelte, source),
        [
            ("{", BRACKET),
            ("#", TAG_MARK),
            ("if", "keyword"),
            ("ok", "variable"),
            ("}", BRACKET),
            ("{", BRACKET),
            ("@", TAG_MARK),
            ("html", "keyword"),
            ("value", "variable"),
            ("}", BRACKET),
            ("{", BRACKET),
            (":", TAG_MARK),
            ("else", "keyword"),
            ("}", BRACKET),
            ("{", BRACKET),
            ("/", TAG_MARK),
            ("if", "keyword"),
            ("}", BRACKET),
        ]
    );
    let block = "meta.special.if.svelte";
    let start = "meta.special.start.svelte";
    let runs = stacks(Svelte, source);
    assert_eq!(
        &runs[..6],
        [
            (
                "{",
                vec![
                    SVELTE,
                    block,
                    start,
                    "punctuation.definition.block.begin.svelte"
                ]
            ),
            (
                "#",
                vec![
                    SVELTE,
                    block,
                    start,
                    "punctuation.definition.keyword.svelte"
                ]
            ),
            (
                "if",
                vec![SVELTE, block, start, "keyword.control.conditional.svelte"]
            ),
            (
                " ",
                vec![
                    SVELTE,
                    block,
                    start,
                    "meta.embedded.expression.svelte",
                    "source.ts"
                ]
            ),
            (
                "ok",
                vec![
                    SVELTE,
                    block,
                    start,
                    "meta.embedded.expression.svelte",
                    "source.ts",
                    "variable.other.readwrite.ts"
                ]
            ),
            (
                "}",
                vec![
                    SVELTE,
                    block,
                    start,
                    "punctuation.definition.block.end.svelte"
                ]
            ),
        ]
    );
    assert!(runs.contains(&(
        "if",
        vec![
            SVELTE,
            block,
            "meta.special.end.svelte",
            "keyword.control.conditional.svelte"
        ]
    )));
}

#[test]
fn each_and_await_bindings_skip_nested_expression_syntax() {
    let source = "{#each rows.filter(x => x.tag === ' as ') as {id, name}, i (id)}{name}{/each}";
    let tags = captures(Svelte, source);
    assert_eq!(
        tags.iter()
            .filter(|(_, kind)| *kind == "tag.keyword")
            .copied()
            .collect::<Vec<_>>(),
        [("as", "tag.keyword")]
    );
    let runs = stacks(Svelte, source);
    assert!(runs.contains(&(
        "as",
        vec![
            SVELTE,
            "meta.special.each.svelte",
            "meta.special.start.svelte",
            "keyword.control.as.svelte"
        ]
    )));
    assert!(runs.contains(&(
        "(",
        vec![
            SVELTE,
            "meta.special.each.svelte",
            "meta.special.start.svelte",
            "meta.brace.round.svelte"
        ]
    )));
    let source = "{#await load(' then ') then data}{data}{:catch e}{e}{/await}";
    let tags = captures(Svelte, source);
    for word in ["await", "then", "catch"] {
        assert!(tags.contains(&(word, "keyword")));
    }
    assert!(tags.contains(&("' then '", "string")));
}

#[test]
fn snippet_declarations_and_render_calls_have_distinct_roles() {
    let source = "{#snippet row<T>(x: T)}{x}{/snippet}{@render row(1)}";
    let tags = captures(Svelte, source);
    assert_eq!(
        tags.iter().filter(|t| **t == ("row", "function")).count(),
        2
    );
    let runs = stacks(Svelte, source);
    assert!(runs.contains(&(
        "row",
        vec![
            SVELTE,
            "meta.special.snippet.svelte",
            "meta.special.start.svelte",
            "meta.embedded.expression.svelte",
            "source.ts",
            "entity.name.function.ts"
        ]
    )));
    assert!(runs.contains(&(
        "render",
        vec![SVELTE, "meta.special.render.svelte", "keyword.other.svelte"]
    )));
}

#[test]
fn astro_frontmatter_distinguishes_bindings_from_reads_and_keys() {
    let src = "---\nconst { a: title, alt = fallback, nested: [first] } = Astro.props\nlet x: number = f(title, 1), y = x;\nvar z = obj.const as const;\n---\n<h1>{title}</h1>";
    let runs = stacks(Astro, src);
    let binding = |name: &str, scope: &str| {
        runs.iter().any(|(word, stack)| {
            *word == name && stack.ends_with(&["meta.definition.variable.ts", scope])
        })
    };
    for name in ["title", "alt", "first"] {
        assert!(binding(name, "variable.other.constant.ts"), "{name}");
    }
    for name in ["x", "y", "z"] {
        assert!(binding(name, "variable.other.readwrite.ts"), "{name}");
    }
    for (name, scope) in [
        ("a", "variable.object.property.ts"),
        ("Astro", "variable.other.object.ts"),
        ("fallback", "variable.other.readwrite.ts"),
        ("number", "support.type.primitive.ts"),
        ("title", "variable.other.readwrite.ts"),
        ("title", "variable.other.readwrite.tsx"),
        ("const", "variable.other.property.ts"),
        ("const", "storage.modifier.ts"),
    ] {
        assert!(
            runs.iter().any(|(word, stack)| *word == name
                && stack.last() == Some(&scope)
                && !stack.contains(&"meta.definition.variable.ts")),
            "{name} {scope}"
        );
    }
    assert!(
        runs.iter()
            .filter(|(word, _)| *word == ";")
            .all(|(_, stack)| !stack.contains(&"meta.var.expr.ts"))
    );
    super::check_prefixes(Astro, src);
}

#[test]
fn astro_frontmatter_is_anchored_and_terminates_on_a_fence_line() {
    let source = "\u{feff}---\r\nconst name = '---'\r\n---\r\n<Layout client:load>{name}</Layout>";
    assert_eq!(
        captures(Astro, source),
        [
            ("const", "keyword.declaration"),
            ("name", "variable"),
            ("=", "operator"),
            ("'---'", "string"),
            ("<", "tag.delimiter"),
            ("Layout", "tag"),
            ("Layout", "tag.component"),
            ("client:load", "attribute"),
            (">", "tag.delimiter"),
            ("{", BRACKET),
            ("name", "variable"),
            ("}", BRACKET),
            ("</", "tag.delimiter"),
            ("Layout", "tag"),
            ("Layout", "tag.component"),
            (">", "tag.delimiter"),
        ]
    );
    let runs = stacks(Astro, source);
    assert_eq!(
        runs.iter()
            .filter(|t| t.0 == "---" && t.1 == [ASTRO, "comment"])
            .count(),
        2
    );
    assert!(runs.contains(&(
        "const",
        vec![ASTRO, "source.ts", "meta.var.expr.ts", "storage.type.ts"]
    )));
    assert!(runs.contains(&(
        "name",
        vec![
            ASTRO,
            "source.ts",
            "meta.var.expr.ts",
            "meta.var-single-variable.expr.ts",
            "meta.definition.variable.ts",
            "variable.other.constant.ts",
        ]
    )));
    assert!(runs.contains(&(
        "name",
        vec![
            ASTRO,
            "meta.embedded.expression.astro",
            "source.tsx",
            "variable.other.readwrite.tsx"
        ]
    )));
    assert_eq!(
        captures(Astro, "before\n---\nconst x = 1\n---\n{x}"),
        [("{", BRACKET), ("x", "variable"), ("}", BRACKET)]
    );
}

#[test]
fn astro_directives_and_literals_use_their_own_attribute_rules() {
    let source = "<input class:list={classes}/>";
    let tag = "meta.tag.void.astro";
    let attr = "meta.attribute.class:list.astro";
    assert_eq!(
        stacks(Astro, source),
        [
            (
                "<",
                vec![ASTRO, tag, "punctuation.definition.tag.begin.astro"]
            ),
            ("input", vec![ASTRO, tag, "entity.name.tag.astro"]),
            (" ", vec![ASTRO, tag]),
            (
                "class:list",
                vec![ASTRO, tag, attr, "entity.other.attribute-name.astro"]
            ),
            (
                "=",
                vec![ASTRO, tag, attr, "punctuation.separator.key-value.astro"]
            ),
            (
                "{",
                vec![ASTRO, tag, attr, "punctuation.section.embedded.begin.astro"]
            ),
            (
                "classes",
                vec![
                    ASTRO,
                    tag,
                    attr,
                    "meta.embedded.expression.astro",
                    "source.tsx",
                    "variable.other.readwrite.tsx"
                ]
            ),
            (
                "}",
                vec![ASTRO, tag, attr, "punctuation.section.embedded.end.astro"]
            ),
            (
                "/>",
                vec![ASTRO, tag, "punctuation.definition.tag.end.astro"]
            ),
        ]
    );
    let literal = "<div title='{literal}'/>";
    assert!(!captures(Astro, literal).contains(&("literal", "variable")));
    assert!(captures(Svelte, literal).contains(&("literal", "variable")));
    let template = captures(Astro, "<div title=`Hi ${name}` />");
    assert!(template.contains(&("name", "variable")));
}

#[test]
fn astro_raw_content_and_javascript_comments_cannot_start_templates() {
    let source = "<p is:raw>ignore {x} <b/></p>{/* } */ y}";
    let tags = captures(Astro, source);
    assert!(!tags.contains(&("x", "variable")));
    assert!(!tags.contains(&("b", "tag")));
    assert!(tags.contains(&("/* } */", "comment")));
    assert!(tags.contains(&("y", "variable")));
    assert!(stacks(Astro, source).contains(&(
        "ignore {x} <b/>",
        vec![ASTRO, "meta.raw.astro", "source.unknown"]
    )));
    assert!(captures(Astro, "<slot is:raw/>{after}").contains(&("after", "variable")));
}

#[test]
fn astro_switches_between_expressions_and_nested_markup() {
    let source = "<>{rows.map(x => <li>{x}</li>)}</>";
    assert_eq!(
        captures(Astro, source),
        [
            ("<", "tag.delimiter"),
            (">", "tag.delimiter"),
            ("{", BRACKET),
            ("rows", "variable"),
            (".", "punctuation.delimiter"),
            ("map", "function.method"),
            ("(", BRACKET),
            ("x", "variable"),
            ("=>", "operator"),
            ("<", "tag.delimiter"),
            ("li", "tag"),
            (">", "tag.delimiter"),
            ("{", BRACKET),
            ("x", "variable"),
            ("}", BRACKET),
            ("</", "tag.delimiter"),
            ("li", "tag"),
            (">", "tag.delimiter"),
            (")", BRACKET),
            ("}", BRACKET),
            ("</", "tag.delimiter"),
            (">", "tag.delimiter"),
        ]
    );
    let source = "{x < y ? <Widget title={x} /> : '<p>'}";
    let tags = captures(Astro, source);
    assert!(tags.contains(&("<", "operator")));
    assert!(tags.contains(&("Widget", "tag.component")));
    assert!(!tags.contains(&("p", "tag")));
}

#[test]
fn astro_inline_elements_keep_children_inside_their_own_tags() {
    let source = "{ready && <><Badge id={id}><i>café</i>{n}</Badge><br /></> || fallback}";
    let runs = stacks(Astro, source);
    let bare = "meta.tag.without-attributes.tsx";
    let children = "meta.jsx.children.tsx";
    let tag = "meta.tag.tsx";
    let outer = [
        ASTRO,
        "meta.embedded.expression.astro",
        "source.tsx",
        "variable.other.readwrite.tsx",
    ];
    assert!(runs.iter().any(|(word, scopes)| {
        *word == "café" && scopes.ends_with(&[bare, children, tag, children, bare, children])
    }));
    assert!(runs.iter().any(|(word, scopes)| {
        *word == "n"
            && scopes.ends_with(&[
                tag,
                children,
                "meta.embedded.expression.tsx",
                "variable.other.readwrite.tsx",
            ])
    }));
    assert!(runs.iter().any(|(word, scopes)| {
        *word == "br" && scopes.ends_with(&[bare, children, tag, "entity.name.tag.tsx"])
    }));
    assert!(
        runs.iter()
            .any(|(word, scopes)| *word == "fallback" && scopes == &outer)
    );
    super::check_prefixes(Astro, source);

    let deep = format!(
        "{{{}text{} || fallback}}",
        "<i>".repeat(128),
        "</i>".repeat(128)
    );
    let runs = stacks(Astro, &deep);
    assert!(
        runs.iter()
            .any(|(word, scopes)| *word == "fallback" && scopes == &outer)
    );
    assert!(runs.iter().all(|(_, scopes)| scopes.len() < 256));
}

#[test]
fn nested_template_substitutions_scope_only_their_contents() {
    let source =
        "---\nconst { on = false } = Astro.props;\n---\n<p id={`a${on ? `${true}` : id}`} />";
    let runs = stacks(Astro, source);
    assert!(runs.iter().any(|(word, scopes)| {
        *word == "false" && scopes.ends_with(&["constant.language.boolean.false.ts"])
    }));
    let line = "meta.embedded.line.tsx";
    assert!(runs.iter().any(|(word, scopes)| {
        *word == "true"
            && scopes.ends_with(&[line, "constant.language.boolean.true.tsx"])
            && scopes.iter().filter(|&&scope| scope == line).count() == 2
    }));
    assert!(
        runs.iter()
            .filter(|(word, _)| *word == "${")
            .all(|(_, scopes)| {
                scopes.ends_with(&[
                    "meta.template.expression.tsx",
                    "punctuation.definition.template-expression.begin.tsx",
                ])
            })
    );
    super::check_prefixes(Astro, source);
}

#[test]
fn booleans_keep_the_embedded_language_suffix() {
    for (lang, scope) in [
        ("js", "constant.language.boolean.true.js"),
        ("jsx", "constant.language.boolean.true.js.jsx"),
        ("ts", "constant.language.boolean.true.ts"),
        ("tsx", "constant.language.boolean.true.tsx"),
        ("json", "constant.language.boolean.json"),
    ] {
        let source = format!("<script lang='{lang}'>true</script>");
        let runs = stacks(Astro, &source);
        assert!(
            runs.iter()
                .any(|(word, scopes)| *word == "true" && scopes.ends_with(&[scope]))
        );
    }
}

#[test]
fn svelte_language_starts_after_the_tag_name() {
    let source = r#"<script context="module" lang='ts'>read()</script><style lang="scss"></style>"#;
    let runs = stacks(Svelte, source);
    let ts = "meta.lang.ts.svelte";
    assert!(runs.iter().any(|(word, scopes)| {
        *word == "context"
            && scopes.starts_with(&[SVELTE, "meta.script.svelte", ts, "meta.tag.start.svelte"])
    }));
    assert!(
        runs.iter()
            .filter(|(word, _)| *word == "script")
            .all(|(_, scopes)| !scopes.contains(&ts))
    );
    assert!(
        runs.iter()
            .any(|(word, scopes)| *word == "scss" && scopes.contains(&"meta.lang.scss.svelte"))
    );
    let unrelated = r#"<script data-lang='ts' title="lang='ts'"></script>"#;
    assert!(
        !stacks(Svelte, unrelated)
            .iter()
            .any(|(_, scopes)| scopes.contains(&ts))
    );
    super::check_prefixes(Svelte, source);
}

#[test]
fn svelte_marks_runes_and_stores_without_splitting_properties_or_strings() {
    let source =
        r#"<script>$derived.by(() => $store); obj.$fn(); "$state"; $$props</script>{$count}"#;
    let prefix = "punctuation.definition.variable.svelte";
    let runs = stacks(Svelte, source);
    let marked: Vec<_> = runs
        .iter()
        .filter(|(_, scopes)| scopes.ends_with(&[prefix]))
        .map(|(word, _)| *word)
        .collect();
    assert_eq!(marked, ["$", "$", "$$", "$"]);
    assert!(runs.iter().any(|(word, scopes)| *word == "derived"
        && scopes.ends_with(&["meta.function-call.js", "variable.other.object.js"])));
    assert!(captures(Svelte, source).contains(&("$store", "variable")));
    super::check_prefixes(Svelte, source);
}

#[test]
fn scripts_and_styles_delegate_to_the_shared_embedded_scanners() {
    let runs = stacks(
        Svelte,
        "<script lang='ts'>let n = 1</script><style>.x{width:2px}</style>",
    );
    assert!(runs.contains(&(
        "n",
        vec![
            SVELTE,
            "meta.script.svelte",
            "meta.lang.ts.svelte",
            "meta.embedded.block.svelte",
            "source.ts",
            "meta.var.expr.ts",
            "meta.var-single-variable.expr.ts",
            "meta.definition.variable.ts",
            "variable.other.readwrite.ts"
        ]
    )));
    let classes = runs.iter().find(|t| t.0 == "x").unwrap();
    assert!(classes.1.starts_with(&[
        SVELTE,
        "meta.style.svelte",
        "meta.embedded.block.svelte",
        "source.css"
    ]));
}

#[test]
fn unfinished_interpolations_and_markup_respect_character_boundaries() {
    for source in [
        "{#each 表 as {名}, i (名)}<Text on:click|once={f}>{名}</Text>{/each}",
        "---\r\nimport {x} from '🌙'\r\n---\r\n<>{x && <List {...attrs}>{x}</List>}</>",
        "<div title='é{ /* } */ value }' is:raw>文{z}</div>",
    ] {
        super::check_prefixes(Astro, source);
        super::check_prefixes(Svelte, source);
    }
}

#[test]
fn attribute_attachments_and_template_substitutions_are_not_plain_interpolations() {
    let source = "<input {@attach focus}/>";
    let tags = captures(Svelte, source);
    assert!(tags.contains(&("attach", "keyword")));
    assert!(stacks(Svelte, source).contains(&(
        "focus",
        vec![
            SVELTE,
            "meta.tag.void.svelte",
            "meta.embedded.expression.svelte",
            "source.ts",
            "variable.other.readwrite.ts"
        ]
    )));
    let source = "<span title=`Hi ${name}` />";
    assert!(stacks(Astro, source).contains(&(
        "name",
        vec![
            ASTRO,
            "meta.scope.tag.span.astro",
            "meta.tag.start.astro",
            "meta.attribute.title.astro",
            "string.template.astro",
            "meta.template.expression.tsx",
            "meta.embedded.line.tsx",
            "variable.other.readwrite.tsx"
        ]
    )));
}

#[test]
fn astro_map_parameters_end_before_embedded_markup() {
    let src = "<ol>{rows.map((row) => <li>{row.id}</li>)}</ol>";
    let tm = stacks(Astro, src);
    assert!(tm.iter().any(|(word, scopes)| *word == "row"
        && scopes.ends_with(&["meta.parameters.tsx", "variable.parameter.tsx"])));
    assert!(
        tm.iter().any(
            |(word, scopes)| *word == "row" && scopes.ends_with(&["variable.other.object.tsx"])
        )
    );
    super::check_prefixes(Astro, src);
}
