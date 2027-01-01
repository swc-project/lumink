use super::{captures, stacks};
use lumink_core::{InvalidOutput, Language, Mode, SyntaxMode, tokenize_with_syntax};
use lumink_scanners::{css::Css, less::Less, sass::Sass, scss::Scss, stylus::Stylus};

#[test]
fn css_argument_roles_follow_case_insensitive_function_names() {
    let source = "a:BEFORE { background: -webkit-Repeating-Linear-Gradient(TO left, red, blue), repeating-conic-gradient(FROM 1deg AT center, red, blue); color: COLOR-MIX(IN srgb, RGB(0 0 0 / 50%), blue); width: calc(100% / 2); }";
    let css = stacks(Css, source);
    let ends = |text: &str, scopes: &[&str]| {
        css.iter()
            .any(|(token, stack)| *token == text && stack.ends_with(scopes))
    };
    assert!(ends(
        "BEFORE",
        &["entity.other.attribute-name.pseudo-element.css"]
    ));
    for name in [
        "-webkit-Repeating-Linear-Gradient",
        "repeating-conic-gradient",
    ] {
        assert!(ends(
            name,
            &[
                "meta.function.gradient.css",
                "support.function.gradient.css"
            ]
        ));
    }
    for word in ["TO", "FROM", "AT"] {
        assert!(ends(
            word,
            &[
                "meta.function.gradient.css",
                "keyword.operator.gradient.css"
            ]
        ));
    }
    assert!(ends(
        "IN",
        &["meta.function.misc.css", "variable.parameter.misc.css"]
    ));
    assert!(
        css.iter()
            .any(|(token, stack)| token.trim() == "/"
                && stack.ends_with(&["meta.function.color.css"]))
    );
    assert!(ends(
        "/",
        &["meta.function.calc.css", "keyword.operator.arithmetic.css"]
    ));
    assert_eq!(
        captures(Css, source)
            .iter()
            .filter(|&&t| t == ("/", "operator"))
            .count(),
        2
    );
}

#[test]
fn css_functions_keep_their_own_argument_scopes() {
    let src = "p { height: min(1px, calc(1em + 2px)); transform: translateX(3px); transition: steps(4); }";
    let css = stacks(Css, src);
    let scopes = |word| {
        css.iter()
            .find(|(text, _)| *text == word)
            .unwrap()
            .1
            .as_slice()
    };
    assert!(scopes("min").ends_with(&["meta.function.misc.css", "support.function.misc.css"]));
    assert!(scopes("calc").ends_with(&[
        "meta.function.misc.css",
        "meta.function.calc.css",
        "support.function.calc.css",
    ]));
    assert!(
        scopes("translateX")
            .ends_with(&["meta.property-value.css", "support.function.transform.css"])
    );
    assert!(scopes("steps").ends_with(&[
        "meta.function.timing-function.css",
        "support.function.timing-function.css",
    ]));
}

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
fn scss_maps_nest_without_changing_function_or_mixin_arguments() {
    let src = r#"$labels: (menu: ("α": math.div(4, 2)));
@each $key, $value in $labels { @include ui.tag($key, $value); }
.next {}"#;
    super::check_prefixes(Scss, src);
    let scss = stacks(Scss, src);
    let ends = |text: &str, scopes: &[&str]| {
        scss.iter()
            .any(|(token, stack)| token.trim() == text && stack.ends_with(scopes))
    };
    let map = "meta.definition.variable.map.scss";
    let each = "meta.at-rule.each.scss";
    assert!(ends("menu", &[map, "support.type.map.key.scss"]));
    assert!(ends("α", &[map, map, "string.quoted.double.scss"]));
    assert!(ends(".", &[map, map, "punctuation.access.module.scss"]));
    assert!(ends(
        ",",
        &[map, map, "punctuation.separator.delimiter.scss"]
    ));
    assert!(ends(",", &[each]));
    assert!(ends("in", &[each, "keyword.control.operator"]));
    assert!(ends(
        ",",
        &[each, "meta.property-list.scss", "meta.at-rule.include.scss"]
    ));
    assert!(ends(
        "next",
        &["source.css.scss", "entity.other.attribute-name.class.css"]
    ));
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
fn less_mixin_calls_are_distinct_from_guarded_definitions() {
    let source = r#".pad (@n; @text: ")") when not (@n <= 0) and (@n > 1) {}
        .item { .pad(max(1, 2) /* ) */; @label); .pad(@{value}); }"#;
    let zed = captures(Less, source);
    assert_eq!(zed[0], ("pad", "tag"));
    assert!(!zed.iter().any(|(text, _)| *text == "when"));
    assert!(zed.contains(&(".pad", "function")));
    assert_eq!(
        zed.iter()
            .filter_map(|&(text, kind)| (kind == "variable.parameter").then_some(text))
            .collect::<Vec<_>>(),
        ["(max(1, 2) /* ) */; @label)", "(1, 2)", "(@{value})"]
    );

    let less = stacks(Less, source);
    let guard = "meta.conditional.guarded-namespace.less";
    let group = "meta.group.less";
    let ends = |word: &str, scopes: &[&str]| {
        less.iter()
            .any(|(text, stack)| *text == word && stack.ends_with(scopes))
    };
    assert!(ends("when", &[guard, "keyword.control.conditional.less"]));
    assert!(ends("and", &[guard, "keyword.operator.logical.less"]));
    assert!(ends("<=", &[guard, group, "keyword.operator.logical.less"]));
    assert!(ends(")", &[guard, "punctuation.definition.group.end.less"]));
    for name in ["n", "label"] {
        assert!(ends(
            name,
            &[
                group,
                "meta.property-value.less",
                "variable.other.readwrite.less",
                "support.other.variable.less"
            ]
        ));
    }
    super::check_prefixes(Less, source);
}

#[test]
fn less_parent_selectors_and_nested_values_preserve_their_boundaries() {
    let source = r#"@theme: dusk; @ink: red; .bg {
        &:focus { width: (@gap * 2); background: url("@{theme}.png"); }
    }"#;
    let zed = captures(Less, source);
    assert!(
        zed.windows(3)
            .any(|items| { items == [("&:focus", "tag"), (":", "variable"), ("focus", "tag")] })
    );
    assert!(zed.contains(&(r#"("@{theme}.png")"#, "variable.parameter")));
    assert!(!zed.contains(&("(@gap * 2)", "variable.parameter")));
    let less = stacks(Less, source);
    for (word, kind) in [
        ("dusk", "string.unquoted.less"),
        ("red", "support.constant.color.w3c-standard-color-name.less"),
    ] {
        assert!(less.contains(&(
            word,
            vec!["source.css.less", "meta.property-value.less", kind]
        )));
    }
    assert!(less.iter().any(|(text, stack)| *text == "*"
        && stack.ends_with(&["meta.group.less", "keyword.operator.arithmetic.less"])));
    super::check_prefixes(Less, source);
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
fn stylus_ranges_and_interpolation_are_separate_from_selector_names() {
    let src = "for item, i in 1...4\r\n\t.tile-{i}\r\n\t\twidth .5px\r\n.for-in";
    assert_eq!(
        captures(Stylus, src),
        [
            ("for", "keyword"),
            ("item", "variable"),
            (",", "punctuation.delimiter"),
            ("i", "variable"),
            ("in", "keyword"),
            ("1", "number"),
            ("...", "operator"),
            ("4", "number"),
            (".tile-", "type"),
            ("{", "punctuation.special"),
            ("i", "variable"),
            ("}", "punctuation.special"),
            ("width", "property"),
            (".5", "number"),
            ("px", "type"),
            ("px", "type.builtin"),
            (".for-in", "type"),
        ]
    );
    let tm = stacks(Stylus, src);
    let root = "source.stylus";
    let list = "meta.property-list.css";
    assert!(tm.contains(&(" in", vec![root, "keyword.other.stylus"])));
    assert!(tm.contains(&("i", vec![root, list, "meta.interpolation.stylus"])));
    assert!(tm.contains(&(
        "for-in",
        vec![root, "entity.other.attribute-name.class.css"]
    )));
    super::check_prefixes(Stylus, src);
    super::check_prefixes(Stylus, "for x - in y");
}

#[test]
fn stylus_calls_close_before_their_delimiter_and_only_builtins_overlap() {
    let src = ".panel\n  color paint(darken($base , 10%), rgb(0,0,0))";
    let zed = captures(Stylus, src);
    let calls: Vec<_> = zed
        .into_iter()
        .filter(|(_, kind)| kind.starts_with("function"))
        .collect();
    assert_eq!(
        calls,
        [
            ("paint", "function"),
            ("darken", "function"),
            ("darken", "function.builtin"),
            ("rgb", "function"),
            ("rgb", "function.builtin"),
        ]
    );
    let tm = stacks(Stylus, src);
    let root = "source.stylus";
    let list = "meta.property-list.css";
    let value = "meta.property-value.css";
    let call = "meta.function.stylus";
    let paren = "punctuation.section.function.css";
    assert!(tm.contains(&(
        "$base",
        vec![root, list, value, call, call, "variable.stylus"]
    )));
    assert!(tm.contains(&(
        " , ",
        vec![
            root,
            list,
            value,
            call,
            call,
            "punctuation.separator.parameter.css"
        ]
    )));
    assert!(tm.contains(&(")", vec![root, list, value, call, paren])));
    assert!(tm.contains(&(")", vec![root, list, value, paren])));
    super::check_prefixes(Stylus, src);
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
fn sass_defaults_and_parent_suffixes_preserve_nested_scopes() {
    let src = "=hint($text, $gap: max(1em, 2vw), $pad: 3px)
  &--wide::after
    content: attr(title)
  @media only screen
    padding: $pad";
    super::check_prefixes(Sass, src);
    let zed = captures(Sass, src);
    assert!(zed.contains(&("&--wide", "punctuation.special")));
    assert!(zed.contains(&("screen", "keyword")));
    let sass = stacks(Sass, src);
    let root = "source.sass";
    let binding = "sass.script.maps";
    assert!(sass.contains(&("$text", vec![root, "variable.other.root"])));
    for name in ["$gap", "$pad"] {
        assert!(sass.contains(&(name, vec![root, binding, "variable.other.name"])));
    }
    assert!(sass.contains(&("vw", vec![root, binding, "keyword.control.unit.css.sass"])));
    assert!(sass.contains(&(
        "::after",
        vec![
            root,
            "entity.other.attribute-name.class.css.sass",
            "entity.other.attribute-name.pseudo-class.css.sass",
        ]
    )));
    assert!(sass.contains(&(
        "title",
        vec![
            root,
            "meta.property-list.css.sass.prop",
            "string.quoted.double.css.sass"
        ]
    )));
    assert!(sass.contains(&(
        "@media only screen",
        vec![root, "keyword.control.at-rule.css.sass"]
    )));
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

#[test]
fn stylus_distinguishes_parameters_from_call_arguments_and_control_flow() {
    let source = "twice(x)\r\n  return x + x\r\n.tile\r\n  if active is defined and not false\r\n    twice(x)\r\n  else\r\n    width 5px";
    let zed = captures(Stylus, source);
    assert_eq!(
        zed.iter()
            .filter(|t| **t == ("x", "variable.parameter"))
            .count(),
        1
    );
    assert_eq!(
        zed.iter().filter(|t| **t == ("twice", "function")).count(),
        2
    );
    assert!(zed.contains(&("false", "constant.builtin")));
    for keyword in ["if", "is", "defined", "return", "else"] {
        assert!(zed.contains(&(keyword, "keyword")));
    }
    let tm = stacks(Stylus, source);
    assert!(
        tm.iter()
            .any(|(text, scopes)| *text == "false"
                && scopes.ends_with(&["constant.language.stylus"]))
    );
    assert!(tm.iter().any(|(text, scopes)| *text == "twice"
        && scopes.ends_with(&["meta.function.stylus", "entity.name.function.stylus"])));
    assert!(tm.iter().any(|(text, scopes)| *text == "return"
        && scopes.ends_with(&["meta.property-list.css", "keyword.control.stylus"])));
    super::check_prefixes(Stylus, source);
}

#[test]
fn nested_scss_conditions_include_indentation_and_comparisons() {
    let source = ".page {\n  @media print {\n    @if $ink != black { color: black; }\n  }\n}";
    let tm = stacks(Scss, source);
    assert!(
        tm.iter()
            .any(|(text, scopes)| *text == "    " && scopes.ends_with(&["meta.at-rule.if.scss"]))
    );
    assert!(tm.iter().any(|(text, scopes)| *text == "!="
        && scopes.ends_with(&["meta.at-rule.if.scss", "keyword.operator.comparison.scss"])));
    assert!(captures(Scss, source).contains(&("!=", "operator")));
}

#[test]
fn stylus_keyframes_have_a_label_and_a_language_specific_name_scope() {
    let source = "@keyframes pulse\n  from\n    opacity 0\n  to\n    opacity 1";
    assert!(captures(Stylus, source).contains(&("pulse", "label")));
    assert!(
        stacks(Stylus, source)
            .iter()
            .any(|(word, path)| *word == "pulse"
                && path.ends_with(&[
                    "meta.at-rule.keyframes.stylus",
                    "entity.name.function.keyframe.stylus"
                ]))
    );
}
