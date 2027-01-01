use super::{captures, stacks};
use lumink_scanners::templ::Templ;

const ROOT: &str = "source.templ";
const HTML: &str = "html-template.templ";
const BODY: &str = "block.html-template.templ";
const HOLE: &str = "expression.html-template.templ";

#[test]
fn zed_keeps_tag_wide_and_expression_wide_captures() {
    let source =
        "package card\r\ntempl Card(name string) {\r\n <p class=\"title\">Hi { name }</p>\r\n}";
    assert_eq!(
        captures(Templ, source),
        [
            ("package", "keyword"),
            ("card", "module"),
            ("card", "type"),
            ("templ", "keyword"),
            ("Card", "function"),
            ("(", "punctuation.bracket"),
            ("name", "variable.parameter"),
            ("name", "variable"),
            ("string", "type"),
            (")", "punctuation.bracket"),
            ("{", "punctuation.bracket"),
            ("<p class=\"title\">", "tag"),
            ("class", "tag.attribute"),
            ("class", "attribute"),
            ("\"title\"", "string"),
            ("Hi", "string.special"),
            ("Hi", "text.literal"),
            ("{ name }", "function.method"),
            ("{ name }", "embedded"),
            ("{", "punctuation.bracket"),
            ("name", "variable"),
            ("}", "punctuation.bracket"),
            ("</p>", "tag"),
            ("}", "punctuation.bracket")
        ]
    );
}

#[test]
fn vscode_distinguishes_declaration_params_markup_and_interpolation() {
    let source = "templ View(s string) {\n<span>{ s }</span>\n}";
    let params = "params.html-template.templ";
    let tag = "meta.tag.inline.any.html";
    let name = "entity.name.tag.inline.any.html";
    let begin = "punctuation.definition.tag.begin.html";
    let end = "punctuation.definition.tag.end.html";
    assert_eq!(
        stacks(Templ, source),
        [
            ("templ", vec![ROOT, HTML, "keyword.control.go"]),
            (" ", vec![ROOT, HTML]),
            ("View", vec![ROOT, HTML, "entity.name.function.support.go"]),
            (
                "(",
                vec![ROOT, HTML, "punctuation.definition.begin.bracket.round.go"]
            ),
            ("s", vec![ROOT, HTML, params, "variable.other.go"]),
            (" ", vec![ROOT, HTML, params]),
            ("string", vec![ROOT, HTML, params, "storage.type.string.go"]),
            (
                ")",
                vec![
                    ROOT,
                    HTML,
                    params,
                    "punctuation.definition.end.bracket.round.go"
                ]
            ),
            (" ", vec![ROOT, HTML, BODY]),
            (
                "{",
                vec![
                    ROOT,
                    HTML,
                    BODY,
                    "punctuation.definition.begin.bracket.curly.go"
                ]
            ),
            ("<", vec![ROOT, HTML, BODY, tag, begin]),
            ("span", vec![ROOT, HTML, BODY, tag, name]),
            (">", vec![ROOT, HTML, BODY, tag, end]),
            (
                "{ ",
                vec![ROOT, HTML, BODY, HOLE, "start.string-expression.templ"]
            ),
            ("s", vec![ROOT, HTML, BODY, HOLE, "variable.other.go"]),
            (" ", vec![ROOT, HTML, BODY, HOLE]),
            (
                "}",
                vec![ROOT, HTML, BODY, HOLE, "end.string-expression.templ"]
            ),
            ("</", vec![ROOT, HTML, BODY, tag, begin]),
            ("span", vec![ROOT, HTML, BODY, tag, name]),
            (">", vec![ROOT, HTML, BODY, tag, end]),
            (
                "}",
                vec![
                    ROOT,
                    HTML,
                    BODY,
                    "punctuation.definition.end.bracket.curly.go"
                ]
            ),
        ]
    );
}

#[test]
fn go_literals_comments_and_nested_composites_do_not_switch_languages() {
    let source = r#"package main
const text = `
templ Fake() { <ghost/> }
`
/* templ Nope() { } */
templ Page() {
    <b>{ fmt.Sprint(map[string]string{"}": `\}`} /* } */) }</b>
}
func less(a, b int) bool { return a<b }
templ Next() {
    <p>你好</p>
}"#;
    let c = captures(Templ, source);
    let tags: Vec<_> = c
        .iter()
        .filter_map(|(t, k)| (*k == "tag").then_some(*t))
        .collect();
    assert_eq!(tags, ["<b>", "</b>", "<p>", "</p>"]);
    assert!(c.contains(&(
        r#"{ fmt.Sprint(map[string]string{"}": `\}`} /* } */) }"#,
        "embedded"
    )));
    assert!(c.contains(&("less", "function")));
    assert!(c.contains(&("<", "operator")));
    assert!(c.contains(&("你好", "text.literal")));
    assert!(stacks(Templ, source).contains(&("return", vec![ROOT, "keyword.control.go"])));
}

#[test]
fn const_bindings_stop_before_the_type_and_initializer() {
    let source = r#"package layout
const width, height int = 8, 4
const (
    left = iota
    right
    area = width *
        height
    unit = "px"
    label = unit
)
var size = area"#;
    let scopes = stacks(Templ, source);
    let constants: Vec<_> = scopes
        .iter()
        .filter_map(|(word, stack)| {
            (stack.last() == Some(&"variable.other.constant.go")).then_some(*word)
        })
        .collect();
    assert_eq!(
        constants,
        ["width", "height", "left", "right", "area", "unit", "label"]
    );
    assert!(scopes.contains(&("iota", vec![ROOT, "constant.language.iota.go"])));
    assert!(scopes.contains(&("size", vec![ROOT, "variable.other.assignment.go"])));
    assert!(captures(Templ, source).contains(&("left", "variable")));
}

#[test]
fn calls_keep_selector_captures_before_invocation_captures() {
    let source = "templ Label() { <b>{ strings.TrimSpace(item.Text) }</b> }";
    let roles: Vec<_> = captures(Templ, source)
        .into_iter()
        .filter(|(word, _)| matches!(*word, "TrimSpace" | "Text"))
        .collect();
    assert_eq!(
        roles,
        [
            ("TrimSpace", "variable.member"),
            ("TrimSpace", "property"),
            ("TrimSpace", "function.method"),
            ("TrimSpace", "function.call"),
            ("TrimSpace", "function"),
            ("Text", "variable.member"),
            ("Text", "property"),
        ]
    );
}

#[test]
fn dynamic_values_conditions_and_spreads_keep_attribute_boundaries() {
    let source = r#"templ Form(v View) {
    <input id="field" disabled?={ v.Off } { v.Attrs... } if v.Open { title="literal { x }" }/>
}"#;
    let c = captures(Templ, source);
    for token in [
        ("disabled", "attribute"),
        ("{ v.Off }", "embedded"),
        ("Off", "variable.member"),
        ("{ v.Attrs... }", "embedded"),
        ("...", "operator"),
        ("if", "keyword"),
        ("\"literal { x }\"", "string"),
    ] {
        assert!(c.contains(&token), "{token:?} in {c:?}");
    }
    assert!(!c.contains(&("x", "variable")));
    let runs = stacks(Templ, source);
    assert!(runs.contains(&(
        "field",
        vec![
            ROOT,
            HTML,
            BODY,
            "meta.tag.inline.any.html",
            "meta.attribute-with-value.id.html",
            "string.quoted.double.html",
            "meta.toc-list.id.html"
        ]
    )));
    assert!(runs.contains(&(
        "Off",
        vec![
            ROOT,
            HTML,
            BODY,
            "meta.tag.inline.any.html",
            HOLE,
            "variable.other.go"
        ]
    )));
}

#[test]
fn attribute_controls_stop_at_the_tag_boundary_even_if_unclosed() {
    let source = r#"templ Input(open bool) {
    <input
        if open {
            disabled
        } else {
            value="1"
        }
    />
    <input if open { checked/>
    <p>Done</p>
}"#;
    let runs = stacks(Templ, source);
    let tag = "meta.tag.inline.any.html";
    assert!(runs.contains(&(
        "disabled",
        vec![
            ROOT,
            HTML,
            BODY,
            tag,
            "if.attribute.html",
            "block.if.attribute.html",
            "entity.other.attribute-name.html"
        ]
    )));
    assert!(runs.contains(&(
        "value",
        vec![
            ROOT,
            HTML,
            BODY,
            tag,
            "else.attribute.html",
            "entity.other.attribute-name.html"
        ]
    )));
    assert!(runs.contains(&("Done", vec![ROOT, HTML, BODY])));
    super::check_prefixes(Templ, source);
}

#[test]
fn calls_with_children_and_nested_control_blocks_restore_the_host() {
    let source = r#"templ List(items []Item) {
    if len(items) > 0 {
        for _, item := range items {
            @ui.Card(item) {
                {! Child(item) }
            }
        }
    } else {
        {{ x := "}" }}
        @Empty(x)
    }
    <footer>{ children... }</footer>
}"#;
    let runs = stacks(Templ, source);
    let mut inner = vec![
        ROOT,
        HTML,
        BODY,
        "if.html-template.templ",
        "block.if.html-template.templ",
        "for.html-template.templ",
        "import-expression.templ",
    ];
    inner.push("variable.other.go");
    assert!(runs.contains(&("ui", inner.clone())));
    inner.pop();
    inner.extend([
        "children.import-expression.templ",
        "call-expression.templ",
        "entity.name.function.support.go",
    ]);
    assert!(runs.contains(&("Child", inner)));
    assert!(runs.contains(&(
        "{{",
        vec![
            ROOT,
            HTML,
            BODY,
            "else.html-template.templ",
            "raw-go.templ",
            "start.raw-go.templ"
        ]
    )));
    assert!(runs.contains(&(
        "children",
        vec![ROOT, HTML, BODY, HOLE, "variable.other.go"]
    )));
    let c = captures(Templ, source);
    assert!(c.contains(&("Card", "function")));
    assert!(c.contains(&("{! Child(item) }", "function.call")));
    assert!(c.contains(&("<footer>", "tag")));
}

#[test]
fn switch_cases_lex_go_expressions_without_interpreting_prose_as_code() {
    let source = r#"templ Status(n int) {
    switch n {
        case f(":"):
            <p>Use if x and foo@example.org</p>
        default:
            @Error()
    }
}"#;
    let c = captures(Templ, source);
    assert!(c.contains(&("case", "keyword")));
    assert!(c.contains(&("default", "keyword")));
    assert!(c.contains(&("Use if x and foo@example.org", "text.literal")));
    assert!(c.contains(&("Error", "function")));
    assert!(!c.contains(&("example", "module")));
    assert!(stacks(Templ, source).contains(&(
        "case",
        vec![
            ROOT,
            HTML,
            BODY,
            "switch.html-template.templ",
            "case.switch.html-template.templ",
            "keyword.control.go"
        ]
    )));
}

#[test]
fn css_and_script_functions_are_distinct_from_html_elements() {
    let source = r#"css Button(fg string) {
    color: { fg };
    padding: 1em;
}
script Notify(msg string) {
    if (msg) { console.log("}", msg); }
}
templ View() {
    <style>.title { color: red; }</style>
    <script>function init() { return 1 }</script>
    <button>Done</button>
}"#;
    let c = captures(Templ, source);
    for token in [
        ("color", "property"),
        ("{ fg }", "embedded"),
        ("1em", "string"),
        ("return", "keyword.control"),
        ("<button>", "tag"),
    ] {
        assert!(c.contains(&token), "{token:?} in {c:?}");
    }
    assert!(!c.contains(&("{ color: red; }", "embedded")));
    let runs = stacks(Templ, source);
    assert!(runs.contains(&(
        "fg",
        vec![
            ROOT,
            "css-template.templ",
            "block.css-template.templ",
            "property.css-template.templ",
            "expression.property.css-template.templ",
            "variable.other.go"
        ]
    )));
    assert!(runs.iter().any(|(t, stack)| *t == "console"
        && stack.starts_with(&[ROOT, "script-template.templ", "block.script-template.templ"])));
}

#[test]
fn truncation_at_utf8_boundaries_and_unbalanced_raw_go_do_not_cross_ranges() {
    let sample = "templ (x *Model) View[T any](v T) {\r\n if v != nil {\r\n @x.Card(v) {\r\n <p>🙂 { v.值 }</p>\r\n {{ x := `}` }变}\n }\r\n }\r\n}";
    super::check_prefixes(Templ, sample);
    stacks(Templ, "script Bad() {)变量");
    let deep = format!(
        "templ X() {{ {}<b>{{ value }}</b>{} }}",
        "if on {\n".repeat(256),
        "}\n".repeat(256)
    );
    assert!(captures(Templ, &deep).contains(&("<b>", "tag")));
    stacks(Templ, &deep);
}
