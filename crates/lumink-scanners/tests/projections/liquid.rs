use super::{captures, stacks};
use lumink_scanners::liquid::Liquid;

const ROOT: &str = "text.html.liquid";
const TAG: &str = "meta.tag.liquid";
const OBJECT: &str = "meta.object.liquid";
const SPECIAL: &str = "punctuation.special";

#[test]
fn filter_and_trim_markers_keep_independent_editor_boundaries() {
    let source = "{{- product.title | default: '🌙' -}}";
    assert_eq!(
        captures(Liquid, source),
        [
            ("{{-", SPECIAL),
            ("product", "variable"),
            (".", "punctuation.delimiter"),
            ("title", "variable"),
            ("|", "operator"),
            ("default", "variable"),
            ("default", "function.call"),
            (":", "operator"),
            ("'🌙'", "string"),
            ("-}}", SPECIAL),
        ]
    );
    assert_eq!(
        stacks(Liquid, source),
        [
            (
                "{{-",
                vec![ROOT, OBJECT, "punctuation.definition.tag.begin.liquid"]
            ),
            (" ", vec![ROOT, OBJECT]),
            ("product", vec![ROOT, OBJECT, "variable.language.liquid"]),
            (".", vec![ROOT, OBJECT, "punctuation.accessor.liquid"]),
            ("title", vec![ROOT, OBJECT, "variable.other.member.liquid"]),
            (" | ", vec![ROOT, OBJECT]),
            ("default:", vec![ROOT, OBJECT, "support.function.liquid"]),
            (" ", vec![ROOT, OBJECT]),
            ("'🌙'", vec![ROOT, OBJECT, "string.quoted.single.liquid"]),
            (" ", vec![ROOT, OBJECT]),
            (
                "-}}",
                vec![ROOT, OBJECT, "punctuation.definition.tag.end.liquid"]
            ),
        ]
    );
}

#[test]
fn html_attribute_contains_object_without_ending_the_quote() {
    let source = "<a title='{{ product.title | escape }}'>{{foo-bar-}}</a>";
    let scopes = stacks(Liquid, source);
    assert!(scopes.contains(&(
        "escape",
        vec![
            ROOT,
            "meta.tag.inline.a.start.html",
            "meta.attribute.title.html",
            "string.quoted.single.html",
            OBJECT,
            "support.function.liquid"
        ]
    )));
    assert!(scopes.contains(&("foo-bar", vec![ROOT, OBJECT, "variable.other.liquid"])));
    let caps = captures(Liquid, source);
    assert!(caps.contains(&("title", "attribute")));
    assert!(caps.contains(&("-}}", SPECIAL)));
    assert_eq!(caps.last(), Some(&(">", "punctuation.bracket.html")));
}

#[test]
fn iterators_and_render_arguments_are_contextual() {
    let source = "{% for p in (1..3) limit: 2 %}{% render 'card', item: p %}{% endfor %}";
    let caps = captures(Liquid, source);
    assert!(caps.contains(&("for", "keyword.repeat")));
    assert!(caps.contains(&("in", "keyword.operator")));
    assert!(caps.contains(&("render", "keyword.import")));
    assert!(caps.windows(3).any(|w| w
        == [
            ("item", "variable.parameter"),
            ("item", "variable"),
            (":", "operator")
        ]));
    let runs = stacks(Liquid, source);
    assert!(runs.contains(&(
        "..",
        vec![
            ROOT,
            TAG,
            "meta.entity.tag.for.liquid",
            "meta.range.liquid",
            "punctuation.range.liquid"
        ]
    )));
    assert!(runs.contains(&(
        "item:",
        vec![
            ROOT,
            TAG,
            "meta.entity.tag.render.liquid",
            "entity.other.attribute-name.liquid"
        ]
    )));
    assert!(runs.contains(&("endfor", vec![ROOT, TAG, "keyword.control.loop.liquid"])));
}

#[test]
fn raw_and_comments_hide_tags_but_resume_at_the_next_object() {
    let raw = "{%- raw %}{{ hidden }}{% endraw -%}{{x}}";
    assert_eq!(
        captures(Liquid, raw),
        [
            ("{%-", SPECIAL),
            ("raw", "keyword"),
            ("%}", SPECIAL),
            ("{{ hidden }}", "spell"),
            ("{%", SPECIAL),
            ("endraw", "keyword"),
            ("-%}", SPECIAL),
            ("{{", SPECIAL),
            ("x", "variable"),
            ("}}", SPECIAL),
        ]
    );
    let runs = stacks(Liquid, raw);
    assert!(runs.contains(&(
        "{{ hidden }}",
        vec![ROOT, "meta.entity.tag.raw.liquid", "string.unquoted.liquid"]
    )));
    assert!(runs.contains(&("x", vec![ROOT, OBJECT, "variable.other.liquid"])));

    let inner = "{% comment %}{{ hidden }}{% endcomment %}";
    let comment = format!(
        "{{% comment %}}{{% raw %}}{{% endcomment %}}{{% endraw %}}{inner}{{% endcomment %}}"
    );
    assert_eq!(
        captures(Liquid, &comment),
        [(comment.as_str(), "comment"), (inner, "comment")]
    );
    assert!(stacks(Liquid, &comment).contains(&(
        inner,
        vec![ROOT, "comment.block.liquid", "comment.block.liquid"]
    )));
}

#[test]
fn liquid_lines_observe_comments_and_statement_boundaries() {
    let source = "{%- liquid\r\n  # hi\r\n  assign x = -2.5\n  if x != blank and true\n    echo x | abs\n  endif\r\n-%}";
    let caps = captures(Liquid, source);
    assert!(caps.contains(&("# hi\r\n", "comment")));
    assert!(caps.contains(&("-2.5", "number")));
    assert!(caps.contains(&("and", "keyword.operator")));
    assert!(caps.contains(&("true", "boolean")));
    assert!(caps.contains(&("endif", "keyword.conditional")));
    assert_eq!(caps.last(), Some(&("-%}", SPECIAL)));
    let runs = stacks(Liquid, source);
    let lines = "meta.entity.tag.liquid.liquid";
    assert!(runs.contains(&(
        "  # hi",
        vec![ROOT, TAG, lines, "comment.line.number-sign.liquid"]
    )));
    assert!(runs.contains(&(
        "abs",
        vec![
            ROOT,
            TAG,
            lines,
            "meta.entity.tag.liquid",
            "support.function.liquid"
        ]
    )));
    assert!(runs.contains(&(
        "endif",
        vec![ROOT, TAG, lines, "keyword.control.conditional.liquid"]
    )));
}

#[test]
fn liquid_line_comments_stop_at_the_next_line_or_tag_boundary() {
    let source = "{% liquid\n  # first\r\t# 次\n  # last-%}";
    assert_eq!(
        captures(Liquid, source),
        [
            ("{%", SPECIAL),
            ("liquid", "keyword"),
            ("# first\r", "comment"),
            ("# 次\n", "comment"),
            ("# last", "comment"),
            ("-%}", SPECIAL),
        ]
    );
}

#[test]
fn documentation_scopes_expose_parameter_types_and_examples() {
    let source =
        "{% doc %}\n@param {string} handle - Product\n@example\n{{ handle }}\n{% enddoc %}";
    let caps = captures(Liquid, source);
    assert_eq!(caps[0], (source, "comment"));
    assert!(caps.contains(&("@param", "keyword")));
    assert!(caps.contains(&("{string}", "type")));
    assert!(caps.contains(&("handle", "variable")));
    assert!(
        caps.iter()
            .any(|(text, kind)| *kind == "embedded" && text.contains("{{ handle }}"))
    );
    assert!(stacks(Liquid, source).contains(&(
        "{string}",
        vec![
            ROOT,
            "meta.block.doc.liquid",
            "comment.block.documentation.liquid",
            "entity.name.type.instance.liquid"
        ]
    )));
}

#[test]
fn style_keeps_rule_context_across_liquid_expressions() {
    let source = "{% style %}.name { color: {{ settings.color }}; width: 2px; }{% endstyle %}";
    let caps = captures(Liquid, source);
    assert!(caps.contains(&("settings", "variable")));
    assert!(caps.contains(&("width", "property")));
    let runs = stacks(Liquid, source);
    let rule = runs.iter().find(|(text, _)| *text == "settings").unwrap();
    assert!(rule.1.starts_with(&[
        ROOT,
        "meta.block.style.liquid",
        "meta.embedded.block.css",
        "meta.property-list.css",
        "meta.property-value.css",
    ]));
    assert!(rule.1.ends_with(&[OBJECT, "variable.language.liquid"]));
}

#[test]
fn style_resumes_values_and_nested_calls_after_interpolation() {
    let source = "{% style %}p { border: {{ width }} solid red; width: calc(100% - var(--gap, {{ gap }})); color: blue }{% endstyle %}";
    let caps = captures(Liquid, source);
    for word in ["solid", "red", "blue"] {
        assert!(caps.contains(&(word, "constant.builtin")));
    }
    assert_eq!(
        caps.iter()
            .filter(|c| **c == (")", "punctuation.bracket"))
            .count(),
        2
    );
    let runs = stacks(Liquid, source);
    let value = "meta.property-value.css";
    let calc = "meta.function.calc.css";
    let var = "meta.function.variable.css";
    assert!(runs.iter().any(|(text, scopes)| *text == "gap"
        && scopes.ends_with(&[value, calc, var, OBJECT, "variable.other.liquid"])));
    assert!(runs.iter().any(|(text, scopes)| *text == "red"
        && scopes.ends_with(&[value, "support.constant.color.w3c-standard-color-name.css"])));
    assert!(
        runs.iter()
            .any(|(text, scopes)| *text == "color" && !scopes.contains(&value))
    );
    super::check_prefixes(Liquid, source);
}

#[test]
fn style_interpolations_preserve_strings_urls_and_comments() {
    let source = r#"{% style %}p { content: "a{{ x }}{{ y }}b"; background: url({{ base }}/a.png); /* {{ note }} */ color: red }{% endstyle %}"#;
    let runs = stacks(Liquid, source);
    for (name, parent) in [
        ("x", "string.quoted.double.css"),
        ("y", "string.quoted.double.css"),
        ("base", "meta.function.url.css"),
        ("note", "comment.block.css"),
    ] {
        assert!(runs.iter().any(|(text, scopes)| *text == name
            && scopes.ends_with(&[parent, OBJECT, "variable.other.liquid"])));
    }
    assert!(captures(Liquid, source).contains(&("color", "property")));
    super::check_prefixes(Liquid, source);
}

#[test]
fn embedded_fences_bound_their_own_language() {
    let source = r#"{% javascript %}let x = 1;{% endjavascript %}{% schema %}{"name":"Card"}{% endschema %}{{x}}"#;
    let runs = stacks(Liquid, source);
    assert!(runs.iter().any(|(_, p)| p.starts_with(&[
        ROOT,
        "meta.block.javascript.liquid",
        "meta.embedded.block.js",
        "source.js"
    ])));
    assert!(runs.iter().any(|(_, p)| p.starts_with(&[
        ROOT,
        "meta.block.schema.liquid",
        "meta.embedded.block.json",
        "source.json"
    ])));
    assert!(runs.contains(&("x", vec![ROOT, OBJECT, "variable.other.liquid"])));
}

#[test]
fn bracket_values_and_members_keep_their_lookup_role() {
    // Shopify/liquid variable_lookup.rb evaluates the index as a Liquid
    // expression. A member named "product" is not the global object.
    let source = "{{ rows[i].product[0] }}";
    let runs = stacks(Liquid, source);
    let bracket = "meta.brackets.liquid";
    assert!(runs.contains(&("i", vec![ROOT, OBJECT, bracket, "variable.other.liquid"])));
    assert!(runs.contains(&(
        "product",
        vec![ROOT, OBJECT, "variable.other.member.liquid"]
    )));
    assert!(runs.contains(&("0", vec![ROOT, OBJECT, bracket, "constant.numeric.liquid"])));
    assert!(captures(Liquid, source).contains(&("0", "number")));
}

#[test]
fn missing_quote_is_local_to_the_current_tag() {
    let source = r#"{% assign x = "unfinished %}<b>{{ '字%}' }}</b>"#;
    let caps = captures(Liquid, source);
    assert!(caps.contains(&(r#""unfinished "#, "string")));
    assert!(caps.contains(&("b", "tag")));
    assert!(caps.contains(&("'字%}'", "string")));
    let runs = stacks(Liquid, source);
    assert!(runs.contains(&("'字%}'", vec![ROOT, OBJECT, "string.quoted.single.liquid"])));
}

#[test]
fn truncated_templates_close_all_nested_scopes() {
    for source in [
        "<p title=\"{{ cart['蓝色'].price | money -}}\">{% comment %}未完",
        "{% style %}p { color: {{ x",
        "{% liquid\ncomment\ncomment\n# 例\nendcomment\nendcomment\necho x\n%}",
        "{% doc %}\n@param {string} [id] - name\n{% enddoc %}",
        "{{ x[0].title | default: '🦀' }}",
    ] {
        super::check_prefixes(Liquid, source);
    }
}
