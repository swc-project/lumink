use super::{captures, stacks};
use lumink_core::{InvalidOutput, Language};
use lumink_scanners::{django::Django, jinja::Jinja, nunjucks::Nunjucks, twig::Twig};

const SPECIAL: &str = "punctuation.special";
const MARK: &str = "tag.delimiter";
const DELIMITER: &str = "punctuation.delimiter";
const BRACKET: &str = "punctuation.bracket";

#[test]
fn html_attributes_keep_their_parents_and_resume_after_a_replacement() {
    let source = r#"<p title="Hi {{- user.name|upper -}}!">"#;
    let tokens = stacks(Jinja, source);
    let root = "text.html.jinja";
    let tag = "meta.tag.structure.p.start.html";
    let attr = "meta.attribute.title.html";
    let quote = "string.quoted.double.html";
    let output = "variable.meta.scope.jinja";
    let marker = "variable.entity.other.jinja.delimiter";
    let name = "variable.other.jinja";
    let dot = "punctuation.other.jinja";
    let member = "variable.other.jinja.attribute";
    let filter = "variable.other.jinja.filter";
    assert_eq!(
        tokens[6..tokens.len() - 2],
        [
            ("Hi ", vec![root, tag, attr, quote]),
            ("{{-", vec![root, tag, attr, quote, output, marker]),
            (" ", vec![root, tag, attr, quote, output]),
            ("user", vec![root, tag, attr, quote, output, name]),
            (".", vec![root, tag, attr, quote, output, dot]),
            ("name", vec![root, tag, attr, quote, output, member]),
            ("|", vec![root, tag, attr, quote, output, dot]),
            ("upper", vec![root, tag, attr, quote, output, filter]),
            (" ", vec![root, tag, attr, quote, output]),
            ("-}}", vec![root, tag, attr, quote, output, marker]),
            ("!", vec![root, tag, attr, quote]),
        ]
    );
}

#[test]
fn jinja_filters_and_attribute_statements_distinguish_names_from_keywords() {
    let source = "<a {%+ if ok +%}href={{ url|default('}}') }}{% endif %}>";
    assert_eq!(
        captures(Jinja, source),
        [
            ("<", "punctuation.bracket.html"),
            ("a", "tag"),
            ("{%+", SPECIAL),
            ("if", "keyword"),
            ("ok", "variable"),
            ("+%}", SPECIAL),
            ("href", "attribute"),
            ("=", "punctuation.delimiter.html"),
            ("{{", SPECIAL),
            ("url", "variable"),
            ("|", "operator"),
            ("default", "function"),
            ("(", BRACKET),
            ("'}}'", "string"),
            (")", BRACKET),
            ("}}", SPECIAL),
            ("{%", SPECIAL),
            ("endif", "keyword"),
            ("%}", SPECIAL),
            (">", "punctuation.bracket.html"),
        ]
    );
    assert_eq!(
        captures(Jinja, "{#- 題名 -#}{{ row.if|title }}"),
        [
            ("{#-", "comment"),
            (" 題名 ", "comment"),
            ("-#}", "comment"),
            ("{{", SPECIAL),
            ("row", "variable"),
            (".", DELIMITER),
            ("if", "variable"),
            ("|", "operator"),
            ("title", "function"),
            ("}}", SPECIAL)
        ]
    );
}

#[test]
fn twig_interpolates_only_unescaped_markers_in_double_quotes() {
    assert_eq!(
        captures(Twig, r##"{{~ "\#{a} #{user.name|upper}" ~ '#{b}' ~}}"##),
        [
            ("{{~", MARK),
            (r##""\#{a} #{user.name|upper}""##, "string"),
            ("#{", DELIMITER),
            ("user.name", "variable"),
            (".", DELIMITER),
            ("upper", "function.call"),
            ("}", DELIMITER),
            ("~", "operator"),
            ("'#{b}'", "string"),
            ("~}}", MARK),
        ]
    );
    let root = "text.html.twig";
    let output = "meta.tag.template.value.twig";
    let marker = "punctuation.section.tag.twig";
    assert_eq!(
        stacks(Twig, "{{a.b|upper}}"),
        [
            ("{{", vec![root, output, marker]),
            ("a", vec![root, output, "variable.other.twig"]),
            (
                ".",
                vec![root, output, "punctuation.separator.property.twig"]
            ),
            ("b", vec![root, output, "variable.other.property.twig"]),
            ("|", vec![root, output, "keyword.operator.other.twig"]),
            ("upper", vec![root, output, "support.function.twig"]),
            ("}}", vec![root, output, marker])
        ]
    );
}

#[test]
fn twig_subscripts_do_not_open_array_literal_scopes() {
    let source = "{{ [rows[key]][0] }}";
    let root = "text.html.twig";
    let output = "meta.tag.template.value.twig";
    let array = "meta.array.twig";
    let runs = stacks(Twig, source);
    assert!(runs.contains(&(
        "[",
        vec![root, output, array, "punctuation.section.array.begin.twig"]
    )));
    assert!(runs.contains(&("key", vec![root, output, array, "variable.other.twig"])));
    assert!(runs.contains(&("0", vec![root, output, "constant.numeric.twig"])));
    assert_eq!(
        captures(Twig, source),
        [
            ("{{", MARK),
            ("[", BRACKET),
            ("rows", "variable"),
            ("[", BRACKET),
            ("key", "variable"),
            ("]", BRACKET),
            ("]", BRACKET),
            ("[", BRACKET),
            ("0", "number"),
            ("]", BRACKET),
            ("}}", MARK),
        ]
    );
    let runs = stacks(Twig, "{{ load()[i] in [true] }}");
    assert!(runs.contains(&("i", vec![root, output, "variable.other.twig"])));
    assert!(runs.contains(&("true", vec![root, output, array, "constant.language.twig"])));
    super::check_prefixes(Twig, source);
}

#[test]
fn nested_hashes_close_before_the_output_and_a_twig_range_keeps_both_dots() {
    let source = "{{ {count: {key: 1..3}}}}<b>";
    assert_eq!(
        captures(Twig, source),
        [
            ("{{", MARK),
            ("{", BRACKET),
            ("count", "property"),
            (":", DELIMITER),
            ("{", BRACKET),
            ("key", "property"),
            (":", DELIMITER),
            ("1", "number"),
            ("..", "operator"),
            ("3", "number"),
            ("}", BRACKET),
            ("}", BRACKET),
            ("}}", MARK),
            ("<", "punctuation.bracket.html"),
            ("b", "tag"),
            (">", "punctuation.bracket.html")
        ]
    );
    let scopes = stacks(Twig, "{{ {k: range(1)} }}");
    assert!(scopes.contains(&(
        "1",
        vec![
            "text.html.twig",
            "meta.tag.template.value.twig",
            "meta.hash.twig",
            "meta.function.arguments.twig",
            "constant.numeric.twig"
        ]
    )));
}

#[test]
fn nunjucks_spell_covers_the_entire_comment() {
    let comment = "{#- 雨\n{{ ignored }} -#}";
    assert_eq!(
        captures(Nunjucks, comment),
        [(comment, "comment"), (comment, "spell")]
    );
    assert_eq!(captures(Twig, comment), [(comment, "comment")]);
    assert!(stacks(Nunjucks, comment).contains(&(
        "{{ ignored }} ",
        vec!["text.html.nunjucks", "comment.block.nunjucks"]
    )));
}

#[test]
fn nunjucks_exposes_whitespace_control_separately_from_delimiters_in_textmate() {
    let root = "text.html.nunjucks";
    let output = "meta.embedded.expression.nunjucks";
    let trim = "keyword.operator.whitespace.nunjucks";
    assert_eq!(
        stacks(Nunjucks, "{{-a|upper-}}"),
        [
            (
                "{{",
                vec![
                    root,
                    output,
                    "punctuation.definition.expression.begin.nunjucks"
                ]
            ),
            ("-", vec![root, output, trim]),
            ("a", vec![root, output, "variable.other.nunjucks"]),
            ("|", vec![root, output, "keyword.operator.pipe.nunjucks"]),
            (
                "upper",
                vec![root, output, "support.function.filter.nunjucks"]
            ),
            ("-", vec![root, output, trim]),
            (
                "}}",
                vec![
                    root,
                    output,
                    "punctuation.definition.expression.end.nunjucks"
                ]
            ),
        ]
    );
    assert_eq!(
        captures(Nunjucks, r"{{- value|replace(r/a\/}}/gi, '') -}}"),
        [
            ("{{-", SPECIAL),
            ("value", "variable"),
            ("|", "operator"),
            ("replace", "function.call"),
            ("(", BRACKET),
            (r"r/a\/}}/gi", "string.regex"),
            (",", DELIMITER),
            ("''", "string"),
            (")", BRACKET),
            ("-}}", SPECIAL)
        ]
    );
}

#[test]
fn nunjucks_async_loops_have_distinct_capture_and_scope_names() {
    let source = "{% asyncEach i in xs %}{{ 1.5 }}{% endeach %}";
    assert_eq!(
        captures(Nunjucks, source),
        [
            ("{%", SPECIAL),
            ("asyncEach", "keyword.repeat"),
            ("i", "variable"),
            ("in", "keyword.repeat"),
            ("xs", "variable"),
            ("%}", SPECIAL),
            ("{{", SPECIAL),
            ("1.5", "number.float"),
            ("}}", SPECIAL),
            ("{%", SPECIAL),
            ("endeach", "keyword.repeat"),
            ("%}", SPECIAL)
        ]
    );
    assert!(stacks(Nunjucks, source).contains(&(
        "asyncEach",
        vec![
            "text.html.nunjucks",
            "meta.embedded.tag.nunjucks",
            "keyword.control.loop.nunjucks"
        ]
    )));
}

#[test]
fn django_filter_arguments_and_custom_tags_have_separate_paths() {
    let root = "text.html.django";
    let output = "storage.type.variable.django";
    let marker = "entity.tag.tagbraces.django";
    let name = "string.unquoted.tag-string.django";
    let filter = "entity.name.function.filter.django";
    let pipe = "entity.tag.filter-pipe.django";
    assert_eq!(
        stacks(Django, "{{a|default:b|custom}}"),
        [
            ("{{", vec![root, output, marker]),
            ("a", vec![root, output, name]),
            ("|", vec![root, output, filter, pipe]),
            (
                "default",
                vec![root, output, filter, "keyword.control.filter.django"]
            ),
            (
                ":",
                vec![root, output, "keyword.operator.filter-argument.django"]
            ),
            ("b", vec![root, output, name]),
            ("|", vec![root, output, filter, pipe]),
            (
                "custom",
                vec![root, output, filter, "constant.other.filter.django"]
            ),
            ("}}", vec![root, output, marker])
        ]
    );
    assert_eq!(
        captures(Django, "{{ item.title|default:page.fallback }}"),
        [
            ("{{", SPECIAL),
            ("item.title", "variable"),
            ("|", DELIMITER),
            ("default", "function"),
            (":", DELIMITER),
            ("page.fallback", "string.special"),
            ("}}", SPECIAL)
        ]
    );
    assert!(stacks(Django, "{% icon x %}").contains(&(
        "icon",
        vec![
            root,
            "storage.type.customtemplatetag.django",
            "constant.other.tag.name.django"
        ]
    )));
}

#[test]
fn raw_sections_follow_the_dialect_and_ignore_inner_markup() {
    fn check(lang: impl Language<Error = InvalidOutput> + Copy, source: &str, expected: &[&str]) {
        let items = captures(lang, source);
        let names: Vec<_> = items
            .iter()
            .filter(|(_, n)| matches!(*n, "variable" | "tag"))
            .map(|x| x.0)
            .collect();
        assert_eq!(names, expected);
        stacks(lang, source);
    }
    check(
        Jinja,
        "{%- raw %}<i>{{skip}}</i>{% endraw -%}{{ok}}",
        &["ok"],
    );
    check(
        Twig,
        "{%~ verbatim %}<i>{{skip}}</i>{% endverbatim ~%}{{ok}}",
        &["verbatim", "endverbatim", "ok"],
    );
    check(
        Nunjucks,
        "{% raw %}{% raw %}x{% endraw %}<i>{{skip}}</i>{% endraw %}{{ok}}",
        &["ok"],
    );
    check(
        Django,
        "{% verbatim ui %}{% endverbatim %}<i>{{skip}}</i>{% endverbatim ui %}{{ok}}",
        &["ok"],
    );

    let source = "{% comment 'later' %}\r\n{{x}}{% endcomment %}";
    assert_eq!(captures(Django, source), [(source, "comment")]);
}

#[test]
fn unfinished_values_and_quoted_regions_leave_balanced_layers() {
    let source = "<a href=\"{{ {x: ['é', tag('✓')]}|url }}\" {% if a %}hidden{% endif %}>";
    super::check_prefixes(Jinja, source);
    super::check_prefixes(Twig, source);
    super::check_prefixes(Nunjucks, source);
    super::check_prefixes(Django, source);
}

#[test]
fn twig_compound_operators_and_tests_stay_inside_the_expression() {
    let source = "{% if x is not divisible by(2) %}{{ a ? b b-xor c : other }}{% endif %}";
    assert_eq!(
        captures(Twig, source),
        [
            ("{%", MARK),
            ("if", "conditional"),
            ("x", "variable"),
            ("is not", "operator"),
            ("divisible by", "function.builtin"),
            ("(", BRACKET),
            ("2", "number"),
            (")", BRACKET),
            ("%}", MARK),
            ("{{", MARK),
            ("a", "variable"),
            ("?", DELIMITER),
            ("b", "variable"),
            ("b-xor", "operator"),
            ("c", "variable"),
            (":", DELIMITER),
            ("other", "variable"),
            ("}}", MARK),
            ("{%", MARK),
            ("endif", "conditional"),
            ("%}", MARK)
        ]
    );
    assert!(stacks(Twig, source).contains(&(
        ":",
        vec![
            "text.html.twig",
            "meta.tag.template.value.twig",
            "keyword.operator.logical.twig"
        ]
    )));
}

#[test]
fn nunjucks_macro_parameters_do_not_leak_into_the_body() {
    let source = "{% macro row(x=0) %}{{ x }}{% endmacro %}";
    let root = "text.html.nunjucks";
    let tag = "meta.embedded.tag.nunjucks";
    let params = "meta.parameters.nunjucks";
    let runs = stacks(Nunjucks, source);
    assert!(runs.contains(&(
        "(",
        vec![
            root,
            tag,
            params,
            "punctuation.definition.parameters.begin.nunjucks"
        ]
    )));
    assert!(runs.contains(&("x", vec![root, tag, params, "variable.parameter.nunjucks"])));
    assert!(runs.contains(&(
        "x",
        vec![
            root,
            "meta.embedded.expression.nunjucks",
            "variable.other.nunjucks"
        ]
    )));
}

#[test]
fn django_labels_and_filter_strings_keep_their_own_boundaries() {
    let source = "{% comment '100% done' %}{{x}}{% endcomment %}";
    assert_eq!(captures(Django, source), [(source, "comment")]);
    assert_eq!(
        captures(Django, r#"{{ x|default:"Guest" }}"#),
        [
            ("{{", SPECIAL),
            ("x", "variable"),
            ("|", DELIMITER),
            ("default", "function"),
            (":", DELIMITER),
            ("Guest", "string.special"),
            ("}}", SPECIAL)
        ]
    );
}
