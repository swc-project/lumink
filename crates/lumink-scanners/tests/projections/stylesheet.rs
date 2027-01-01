use super::{captures, stacks};
use lumink_core::{InvalidOutput, Language, Mode, SyntaxMode, tokenize_with_syntax};
use lumink_scanners::{css::Css, less::Less, sass::Sass, scss::Scss, stylus::Stylus};

#[test]
fn css_and_scss_preserve_pseudo_class_priority_and_nested_units() {
    let src = ".notice:hover { color: var(--tone); margin: 2px; }";
    let mut expected = [
        (".", "punctuation.delimiter"),
        ("notice", "selector.class"),
        (":", "punctuation.delimiter"),
        ("hover", "selector.class"),
        ("hover", "selector.pseudo"),
        ("{", "punctuation.bracket"),
        ("color", "property"),
        (":", "punctuation.delimiter"),
        ("var", "function"),
        ("(", "punctuation.bracket"),
        ("--tone", "constant.builtin"),
        ("--tone", "variable"),
        (")", "punctuation.bracket"),
        (";", "punctuation.delimiter"),
        ("margin", "property"),
        (":", "punctuation.delimiter"),
        ("2px", "number"),
        ("px", "type.unit"),
        (";", "punctuation.delimiter"),
        ("}", "punctuation.bracket"),
    ];
    assert_eq!(captures(Css, src), expected);
    expected.swap(3, 4);
    assert_eq!(captures(Scss, src), expected);

    let css = stacks(Css, src);
    let scss = stacks(Scss, src);
    let root = "source.css";
    let block = "meta.property-list.css";
    let value = "meta.property-value.css";
    assert_eq!(
        css[0],
        (
            ".",
            vec![
                root,
                "meta.selector.css",
                "entity.other.attribute-name.class.css",
                "punctuation.definition.entity.css"
            ]
        )
    );
    assert!(css.contains(&(
        "--tone",
        vec![
            root,
            block,
            value,
            "meta.function.variable.css",
            "variable.argument.css"
        ]
    )));
    assert!(css.contains(&(
        "px",
        vec![
            root,
            block,
            value,
            "constant.numeric.css",
            "keyword.other.unit.px.css"
        ]
    )));
    assert_eq!(
        scss[0],
        (
            ".",
            vec![
                "source.css.scss",
                "entity.other.attribute-name.class.css",
                "punctuation.definition.entity.css"
            ]
        )
    );
    assert!(scss.contains(&(
        "--tone",
        vec![
            "source.css.scss",
            "meta.property-list.scss",
            "meta.property-value.scss",
            "variable.scss"
        ]
    )));
}

#[test]
fn scss_nesting_keeps_the_definition_and_evaluation_contexts_separate() {
    let src = "$tone: red; .card { color: $tone; &:hover { color: blue; } }";
    let scss = stacks(Scss, src);
    let root = "source.css.scss";
    let block = "meta.property-list.scss";
    assert_eq!(
        scss[0],
        (
            "$tone",
            vec![root, "meta.definition.variable.scss", "variable.scss"]
        )
    );
    assert!(scss.contains(&(
        "$tone",
        vec![root, block, "meta.property-value.scss", "variable.scss"]
    )));
    assert!(scss.contains(&("&", vec![root, block, "entity.name.tag.reference.scss"])));
    assert!(scss.contains(&(
        "blue",
        vec![
            root,
            block,
            block,
            "meta.property-value.scss",
            "support.constant.color.w3c-standard-color-name.css"
        ]
    )));
}

#[test]
fn selector_and_string_interpolation_preserve_parent_ranges() {
    let src = r#".card-#{$n} { content: "item #{$n}"; }"#;
    let zed = captures(Scss, src);
    assert_eq!(
        &zed[1..7],
        [
            ("card-#{$n}", "selector.class"),
            ("#{$n}", "embedded"),
            ("#{", "punctuation.special"),
            ("$n", "variable.other.member"),
            ("}", "punctuation.bracket"),
            ("}", "punctuation.special")
        ]
    );
    let scss = stacks(Scss, src);
    assert!(scss.contains(&(
        "$n",
        vec![
            "source.css.scss",
            "meta.property-list.scss",
            "meta.property-value.scss",
            "string.quoted.double.scss",
            "variable.interpolation.scss",
            "variable.scss"
        ]
    )));
    assert!(scss.contains(&(
        "$n",
        vec![
            "source.css.scss",
            "entity.other.attribute-name.class.css",
            "variable.interpolation.scss",
            "variable.scss"
        ]
    )));
}

#[test]
fn less_distinguishes_at_rules_bindings_and_interpolation() {
    let src = "@tone: #fff; @media (min-width: 2px) { .@{name} { color: @tone; } }";
    let zed = captures(Less, src);
    assert_eq!(
        &zed[0..3],
        [
            ("@tone", "property"),
            ("#fff", "string.special"),
            ("@media", "keyword")
        ]
    );
    assert!(zed.contains(&("@tone", "variable")));
    let less = stacks(Less, src);
    let root = "source.css.less";
    let value = "meta.property-value.less";
    let variable = "variable.other.readwrite.less";
    let name = "support.other.variable.less";
    assert!(less.contains(&("tone", vec![root, value, variable, name])));
    assert!(less.contains(&(
        "tone",
        vec![root, "meta.property-list.less", value, variable, name]
    )));
    assert!(less.contains(&(
        "media",
        vec![
            root,
            "meta.at-rule.media.less",
            "keyword.control.at-rule.media.less"
        ]
    )));
    assert!(less.contains(&(
        "name",
        vec![
            root,
            "meta.selector.less",
            "entity.other.attribute-name.class.less",
            variable,
            name
        ]
    )));
}

#[test]
fn indented_stylesheets_restart_each_line_and_keep_multiline_expressions() {
    let src = "=rounded($r)\n  border-radius: $r\n.card\n  +rounded(2px)\n  padding: 1em";
    let sass = captures(Sass, src);
    assert!(sass.contains(&("rounded", "function")));
    assert!(sass.contains(&("border-radius", "property")));
    assert!(sass.contains(&("card", "type")));
    assert!(sass.contains(&("1em", "number")));
    assert!(stacks(Sass, src).contains(&(
        "$r",
        vec![
            "source.sass",
            "meta.property-list.css.sass.prop",
            "variable.other.value"
        ]
    )));

    let src = "gap = 8px\r\nnav a\r\n  padding gap\r\n  width calc(\n    100% - 2px)\n  color: red";
    let stylus = captures(Stylus, src);
    assert_eq!(stylus[0], ("gap", "variable"));
    assert!(stylus.contains(&("a", "tag")));
    assert!(stylus.contains(&("padding", "property")));
    assert!(stylus.contains(&("calc", "function")));
    assert!(stylus.contains(&("color", "property")));
    assert!(stacks(Stylus, src).contains(&(
        "px",
        vec![
            "source.stylus",
            "meta.property-list.css",
            "meta.property-value.css",
            "meta.function.misc.calc.css",
            "constant.numeric.css",
            "keyword.other.unit.css"
        ]
    )));
}

#[test]
fn urls_comments_escapes_and_exponents_have_distinct_boundaries() {
    let src = r#".路径 { background: url(https://a.b/x\)y#icon); width: calc(1em + 2e-1REM); content: "\41 💫"; // c
    color: #f0a; }"#;
    let zed = captures(Scss, src);
    assert!(zed.contains(&("路径", "selector.class")));
    assert!(zed.contains(&(r"https://a.b/x\)y#icon", "constant.builtin")));
    assert!(zed.contains(&("1em", "number")));
    assert!(zed.contains(&("2e-1REM", "number")));
    assert!(zed.contains(&("// c", "comment")));
    assert!(!captures(Css, src).iter().any(|c| c.1 == "comment"));
    let css = stacks(Css, src);
    assert!(
        css.iter()
            .any(|(text, stack)| *text == "REM"
                && stack.last() == Some(&"keyword.other.unit.rem.css"))
    );
    assert!(css.iter().any(|(text, stack)| *text == r"\41 "
        && stack.last() == Some(&"constant.character.escape.codepoint.css")));
}

#[test]
fn sass_dedent_ends_an_indented_comment() {
    let src = ".card\n  /* theme\n    color: red\n  color: blue\n  padding: 2px";
    let zed = captures(Sass, src);
    assert!(zed.contains(&("/* theme\n    color: red", "comment")));
    assert_eq!(zed.iter().filter(|(text, _)| *text == "color").count(), 1);
    assert!(zed.contains(&("padding", "property")));
}

#[test]
fn truncated_inputs_close_scopes_at_valid_utf8_boundaries() {
    let src = ".🌼-#{$item} {\r\n margin: min(1px, var(--💫)); content: \"é\\💫#{$item}\"; /* hi";
    fn check(mut lang: impl Language<Error = InvalidOutput> + Copy, src: &str) {
        super::check_prefixes(lang, src);
        let deep = format!(".x {{ width: {}1px", "calc(".repeat(2048));
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            tokenize_with_syntax(&mut lang, &deep, Mode::SyntaxOnly, syntax).unwrap();
        }
    }
    check(Css, src);
    check(Scss, src);
    check(Sass, src);
    check(Less, src);
    check(Stylus, src);
}
