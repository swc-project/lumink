use super::{captures, stacks};
use lumink_scanners::{handlebars::Handlebars, mustache::Mustache};

const HBS: &str = "text.html.handlebars";
const MST: &str = "source.mustache";
const BRACKET: &str = "punctuation.bracket";
const DELIMITER: &str = "punctuation.delimiter";
const SPECIAL: &str = "punctuation.special";
const INLINE: &str = "meta.function.inline.other.handlebars";
const MARK: &str = "support.constant.handlebars";
const PARAM: &str = "variable.parameter.handlebars";

#[test]
fn block_names_and_nested_helpers_follow_the_glimmer_query() {
    assert_eq!(
        captures(Handlebars, "{{~#if (gt @count 2)~}}{{else}}{{/if}}"),
        [
            ("{{~#", BRACKET),
            ("if", "variable"),
            ("if", "constructor"),
            ("if", "keyword"),
            ("(", BRACKET),
            ("gt", "variable"),
            ("gt", "function"),
            ("@count", "variable"),
            ("2", "number"),
            (")", BRACKET),
            ("~}}", BRACKET),
            ("{{", BRACKET),
            ("else", "variable"),
            ("else", "keyword"),
            ("}}", BRACKET),
            ("{{/", BRACKET),
            ("if", "variable"),
            ("if", "constructor"),
            ("if", "keyword"),
            ("}}", BRACKET),
        ]
    );
}

#[test]
fn component_attributes_keep_their_string_around_template_insertions() {
    assert_eq!(
        captures(
            Handlebars,
            r#"<Card @x={{user}} class="Hi {{this.name}}"/>"#
        ),
        [
            ("<", BRACKET),
            ("Card", "constructor"),
            ("@x", "attribute"),
            ("=", "operator"),
            ("{{", BRACKET),
            ("user", "variable"),
            ("}}", BRACKET),
            ("class", "attribute"),
            ("=", "operator"),
            (r#""Hi {{this.name}}""#, "string"),
            ("{{", BRACKET),
            ("this", "variable"),
            ("this", "variable.special"),
            (".", DELIMITER),
            ("name", "property"),
            ("}}", BRACKET),
            ("/>", BRACKET),
        ]
    );
    let tag = "meta.tag.block.any.html";
    let mark = "punctuation.definition.tag.html";
    let key = "entity.other.attribute-name.html";
    let quote = "string.quoted.double.handlebars";
    assert_eq!(
        stacks(Handlebars, r#"<p class="{{user.name}}">Hi</p>"#),
        [
            ("<", vec![HBS, tag, mark]),
            ("p", vec![HBS, tag, "entity.name.tag.block.any.html"]),
            (" ", vec![HBS, tag]),
            (
                "class",
                vec![HBS, tag, key, "entity.other.attribute-name.generic.html"]
            ),
            (
                "=",
                vec![HBS, tag, key, "punctuation.separator.key-value.html"]
            ),
            (
                "\"",
                vec![HBS, tag, quote, "punctuation.definition.string.begin.html"]
            ),
            ("{{", vec![HBS, tag, quote, INLINE, MARK]),
            ("user.name", vec![HBS, tag, quote, INLINE, PARAM]),
            ("}}", vec![HBS, tag, quote, INLINE, MARK]),
            (
                "\"",
                vec![HBS, tag, quote, "punctuation.definition.string.end.html"]
            ),
            (">", vec![HBS, tag, mark]),
            ("Hi", vec![HBS]),
            ("</", vec![HBS, tag, mark]),
            ("p", vec![HBS, tag, "entity.name.tag.block.any.html"]),
            (">", vec![HBS, tag, mark]),
        ]
    );
}

#[test]
fn id_scope_ends_at_the_assignment_and_is_case_sensitive() {
    let source = r#"<p id = "row-{{index}}" data-id="x" ID="y" id>"#;
    let runs = stacks(Handlebars, source);
    let id = "meta.attribute-with-value.id.html";
    let parts: Vec<_> = runs
        .iter()
        .filter(|(_, scopes)| scopes.contains(&id))
        .map(|(text, scopes)| (*text, *scopes.last().unwrap()))
        .collect();
    assert_eq!(
        parts,
        [
            ("id", "entity.other.attribute-name.id.html"),
            (" ", id),
            ("=", "punctuation.separator.key-value.html"),
        ]
    );
    for key in ["data-id", "ID"] {
        assert!(runs.iter().any(|(text, scopes)| *text == key
            && scopes.ends_with(&["entity.other.attribute-name.generic.html"])));
    }
    assert!(captures(Handlebars, source).contains(&("index", "variable")));
    super::check_prefixes(Handlebars, source);
}

#[test]
fn expression_hash_keys_and_partial_arguments_have_distinct_scopes() {
    assert_eq!(
        captures(Handlebars, r#"{{format this key=true name="M}}"}}"#),
        [
            ("{{", BRACKET),
            ("format", "variable"),
            ("format", "function"),
            ("this", "variable"),
            ("this", "variable.special"),
            ("key", "property"),
            ("key", "variable"),
            ("=", "operator"),
            ("true", "boolean"),
            ("name", "property"),
            ("name", "variable"),
            ("=", "operator"),
            (r#""M}}""#, "string"),
            ("}}", BRACKET),
        ]
    );
    let key = "entity.other.attribute-name.handlebars";
    assert_eq!(
        stacks(Handlebars, "{{> partials/nav key=value}}"),
        [
            ("{{>", vec![HBS, INLINE, MARK]),
            (" ", vec![HBS, INLINE]),
            ("partials/nav", vec![HBS, INLINE, PARAM]),
            (" ", vec![HBS, INLINE]),
            ("key", vec![HBS, INLINE, key, PARAM]),
            ("=", vec![HBS, INLINE, key]),
            (
                "value",
                vec![
                    HBS,
                    INLINE,
                    "entity.other.attribute-value.handlebars",
                    PARAM
                ]
            ),
            ("}}", vec![HBS, INLINE, MARK]),
        ]
    );
}

#[test]
fn block_and_else_envelopes_are_local_to_each_invocation() {
    let begin = "meta.function.block.start.handlebars";
    let other = "meta.function.inline.else.handlebars";
    let end = "meta.function.block.end.handlebars";
    let control = "keyword.control";
    assert_eq!(
        stacks(Handlebars, "{{#if ok}}yes{{else}}no{{/if}}"),
        [
            ("{{", vec![HBS, begin, MARK]),
            ("#", vec![HBS, begin, MARK, control]),
            ("if", vec![HBS, begin, MARK, control]),
            (" ", vec![HBS, begin]),
            ("ok", vec![HBS, begin, PARAM]),
            ("}}", vec![HBS, begin, MARK]),
            ("yes", vec![HBS]),
            ("{{", vec![HBS, other, MARK]),
            ("else", vec![HBS, other, MARK, control]),
            ("}}", vec![HBS, other, MARK]),
            ("no", vec![HBS]),
            ("{{", vec![HBS, end, MARK]),
            ("/", vec![HBS, end, MARK, control]),
            ("if", vec![HBS, end, MARK, control]),
            ("}}", vec![HBS, end, MARK]),
        ]
    );
}

#[test]
fn escaped_braces_and_raw_blocks_do_not_start_nested_statements() {
    let input = r#"\{{literal}}\\{{live}}{{~!-- {{ignored}} --~}}{{{{raw}}}}<b>{{x}}{{{{/other}}}}</b>{{{{/raw}}}}{{{ok}}}"#;
    let tokens = captures(Handlebars, input);
    assert!(tokens.contains(&(r#"\{{"#, "string.escape")));
    assert!(tokens.contains(&(r#"\\"#, "string.escape")));
    assert!(tokens.contains(&("live", "variable")));
    assert!(tokens.contains(&("{{~!-- {{ignored}} --~}}", "comment")));
    assert!(tokens.contains(&("<b>{{x}}{{{{/other}}}}</b>", "string")));
    assert!(tokens.contains(&("ok", "variable")));
    assert!(
        !tokens
            .iter()
            .any(|(t, _)| matches!(*t, "literal" | "b" | "x" | "ignored"))
    );
}

#[test]
fn block_parameters_and_bracketed_paths_keep_distinct_roles() {
    let src = "{{#each items as |entry|}}{{> card key=entry.[item.id]}}{{/each}}";
    let found = captures(Handlebars, src);
    assert_eq!(
        &found[5..9],
        [
            ("as", "keyword"),
            ("|", "operator"),
            ("entry", "variable"),
            ("|", "operator")
        ]
    );
    assert!(found.contains(&("card", "function")));
    assert!(found.contains(&("[item.id]", "property")));
    assert!(!found.contains(&("id", "property")));
}

#[test]
fn mustache_sections_and_partials_use_their_own_projection() {
    assert_eq!(
        captures(Mustache, "{{^x}}{{a.b}}{{>item}}{{/x}}"),
        [
            ("{{", DELIMITER),
            ("^", SPECIAL),
            ("x", "tag"),
            ("}}", DELIMITER),
            ("{{", DELIMITER),
            ("a", "variable.special"),
            ("a", "property"),
            (".", SPECIAL),
            ("b", "variable.special"),
            ("b", "property"),
            ("}}", DELIMITER),
            ("{{>item}}", "constant"),
            ("{{", DELIMITER),
            (">", SPECIAL),
            ("}}", DELIMITER),
            ("{{", DELIMITER),
            ("/", SPECIAL),
            ("x", "tag"),
            ("}}", DELIMITER),
        ]
    );
    let section = "entity.name.tag.mustache";
    assert_eq!(
        stacks(Mustache, "{{#items}}Hi {{.}}{{> item}}{{/items}}{{! end}}"),
        [
            ("{{#items}}", vec![MST, section]),
            ("Hi ", vec![MST, section, "string.unquoted.mustache"]),
            ("{{.}}", vec![MST, section, section]),
            (
                "{{> item}}",
                vec![MST, section, "keyword.operator.mustache"]
            ),
            ("{{/items}}", vec![MST, section]),
            ("{{! end}}", vec![MST, "comment.mustache"]),
        ]
    );
}

#[test]
fn delimiter_changes_are_local_to_a_mustache_document() {
    let source = "{{=<% %>=}} {{inert}} <%&x%> <%={{ }}=%> {{{raw}}}";
    assert_eq!(
        captures(Mustache, source),
        [
            ("{{", DELIMITER),
            ("}}", DELIMITER),
            ("<%", DELIMITER),
            ("&", SPECIAL),
            ("x", "variable.special"),
            ("%>", DELIMITER),
            ("<%", DELIMITER),
            ("%>", DELIMITER),
            ("{{", DELIMITER),
            ("raw", "variable.special"),
            ("}}", DELIMITER),
        ]
    );
    let unicode = "{{= « » =}}<p title='«名»'>«x»</p>";
    let tokens = captures(Mustache, unicode);
    assert!(tokens.contains(&("名", "variable.special")));
    assert!(tokens.contains(&("x", "variable.special")));
    assert!(captures(Mustache, "{{next}}").contains(&("next", "variable.special")));
    assert!(captures(Handlebars, "{{=<% %>=}}{{active}}").contains(&("active", "variable")));
}

#[test]
fn section_text_resumes_after_html_and_uses_the_current_delimiters() {
    let section = "entity.name.tag.mustache";
    let input = "{{#x}}{{=<% %>=}}<p title='OK &amp; <%u%>'>Hi <%user%></p><%/x%>end";
    let tokens = captures(Mustache, input);
    assert!(tokens.contains(&("OK &amp; ", "string")));
    assert!(tokens.contains(&("u", "variable.special")));
    let runs = stacks(Mustache, input);
    assert!(runs.contains(&("Hi ", vec![MST, section, "string.unquoted.mustache"])));
    assert!(runs.contains(&("<%user%>", vec![MST, section, section])));
    assert_eq!(runs.last(), Some(&("end", vec![MST])));
}

#[test]
fn malformed_templates_balance_the_host_and_child_scopes() {
    let source = "<p title='{{#a}}{{foo}}'>\r\n{{#b}}💫{{!-- interrupted {{#x}} --}}{{unclosed \"";
    super::check_prefixes(Handlebars, source);
    super::check_prefixes(Mustache, source);
    let deep = "{{#a}}".repeat(256) + "{{.}}" + &"{{/a}}".repeat(256);
    stacks(Mustache, &deep);
}
