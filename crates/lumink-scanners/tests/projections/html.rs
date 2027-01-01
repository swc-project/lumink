use super::{captures, stacks};
use lumink_scanners::html::Html;

const ROOT: &str = "text.html.basic";
const BRACKET: &str = "punctuation.bracket.html";
const BEGIN: &str = "punctuation.definition.tag.begin.html";
const END: &str = "punctuation.definition.tag.end.html";
const NAME: &str = "entity.name.tag.html";
const KEY: &str = "entity.other.attribute-name.html";
const EQUAL: &str = "punctuation.separator.key-value.html";

#[test]
fn unterminated_regex_class_stops_at_the_line_break() {
    let source = format!(
        "<script>const broken = /[{}\\\r\nconst good = /[}}/]/gi;</script>",
        " + /".repeat(1024)
    );
    let escapes: Vec<_> = captures(Html, &source)
        .into_iter()
        .filter_map(|(word, kind)| (kind == "string.regex").then_some(word))
        .collect();
    assert_eq!(escapes, ["/[}/]/gi"]);
    assert!(
        stacks(Html, &source)
            .iter()
            .any(|(text, stack)| *text == "/[}/]/gi" && stack.ends_with(&["string.regexp.js"]))
    );
}

#[test]
fn script_escapes_include_their_digits_in_strings_and_templates() {
    let source =
        r#"<script>const x = "\x41! \u0042a \u{1F600}"; use(`\u{41} ${x} \x42`);</script>"#;
    let expected = [r"\x41", r"\u0042", r"\u{1F600}", r"\u{41}", r"\x42"];
    let zed: Vec<_> = captures(Html, source)
        .into_iter()
        .filter_map(|(text, kind)| (kind == "string.escape").then_some(text))
        .collect();
    assert_eq!(zed, expected);
    let vs: Vec<_> = stacks(Html, source)
        .into_iter()
        .filter_map(|(text, names)| {
            (names.last() == Some(&"constant.character.escape.js")).then_some(text)
        })
        .collect();
    assert_eq!(vs, expected);
    super::check_prefixes(Html, source);
}

#[test]
fn html_captures_keep_the_doctype_and_attribute_values_whole() {
    let source = "<!doctype html>\r\n<p title='A&amp;B'>☀&#x2600;</p>";
    assert_eq!(
        captures(Html, source),
        [
            ("<!doctype html>", "tag.doctype"),
            ("<!", BRACKET),
            (">", BRACKET),
            ("<", BRACKET),
            ("p", "tag"),
            ("title", "attribute"),
            ("=", "punctuation.delimiter.html"),
            ("'", "string"),
            ("A&amp;B", "string"),
            ("'", "string"),
            (">", BRACKET),
            ("&#x2600;", "string.special"),
            ("</", BRACKET),
            ("p", "tag"),
            (">", BRACKET),
        ]
    );
}

#[test]
fn entities_inside_quotes_keep_their_entire_attribute_path() {
    let open = "meta.tag.structure.p.start.html";
    let close = "meta.tag.structure.p.end.html";
    let attribute = "meta.attribute.title.html";
    let quote = "string.quoted.single.html";
    let amp = "constant.character.entity.named.amp.html";
    let hex = "constant.character.entity.numeric.hexadecimal.html";
    let mark = "punctuation.definition.entity.html";
    let left = "punctuation.definition.string.begin.html";
    let right = "punctuation.definition.string.end.html";
    assert_eq!(
        stacks(Html, "<p title='A&amp;B'>☀&#x2600;</p>"),
        [
            ("<", vec![ROOT, open, BEGIN]),
            ("p", vec![ROOT, open, NAME]),
            (" ", vec![ROOT, open]),
            ("title", vec![ROOT, open, attribute, KEY]),
            ("=", vec![ROOT, open, attribute, EQUAL]),
            ("'", vec![ROOT, open, attribute, quote, left]),
            ("A", vec![ROOT, open, attribute, quote]),
            ("&", vec![ROOT, open, attribute, quote, amp, mark]),
            ("amp", vec![ROOT, open, attribute, quote, amp]),
            (";", vec![ROOT, open, attribute, quote, amp, mark]),
            ("B", vec![ROOT, open, attribute, quote]),
            ("'", vec![ROOT, open, attribute, quote, right]),
            (">", vec![ROOT, open, END]),
            ("☀", vec![ROOT]),
            ("&", vec![ROOT, hex, mark]),
            ("#x2600;", vec![ROOT, hex]),
            ("</", vec![ROOT, close, BEGIN]),
            ("p", vec![ROOT, close, NAME]),
            (">", vec![ROOT, close, END]),
        ]
    );
}

#[test]
fn void_and_custom_elements_preserve_their_tag_context() {
    let tag = "meta.tag.object.img.void.html";
    let alt = "meta.attribute.alt.html";
    let disabled = "meta.attribute.disabled.html";
    let custom = "meta.tag.custom.start.html";
    assert_eq!(
        stacks(Html, "<img alt=名 disabled/><x-名/>"),
        [
            ("<", vec![ROOT, tag, BEGIN]),
            ("img", vec![ROOT, tag, NAME]),
            (" ", vec![ROOT, tag]),
            ("alt", vec![ROOT, tag, alt, KEY]),
            ("=", vec![ROOT, tag, alt, EQUAL]),
            ("名", vec![ROOT, tag, alt, "string.unquoted.html"]),
            (" ", vec![ROOT, tag]),
            ("disabled", vec![ROOT, tag, disabled, KEY]),
            ("/>", vec![ROOT, tag, END]),
            ("<", vec![ROOT, custom, BEGIN]),
            ("x-名", vec![ROOT, custom, NAME]),
            ("/>", vec![ROOT, custom, END]),
        ]
    );
}

#[test]
fn comments_and_text_areas_do_not_reenter_tag_scanning() {
    let source = "<!-- <a> --><textarea><b>&amp;</b></textareax></TEXTAREA> <em>";
    assert_eq!(
        captures(Html, source),
        [
            ("<!-- <a> -->", "comment"),
            ("<", BRACKET),
            ("textarea", "tag"),
            (">", BRACKET),
            ("&amp;", "string.special"),
            ("</", BRACKET),
            ("TEXTAREA", "tag"),
            (">", BRACKET),
            ("<", BRACKET),
            ("em", "tag"),
            (">", BRACKET),
        ]
    );
}

#[test]
fn script_and_style_end_only_at_matching_html_closers() {
    let source = "<script>if (a < b) f('</scriptX>');</SCRIPT ><style>/* <i> */</style><p>";
    let tags: Vec<_> = captures(Html, source)
        .into_iter()
        .filter_map(|(text, name)| (name == "tag").then_some(text))
        .collect();
    assert_eq!(tags, ["script", "SCRIPT", "style", "style", "p"]);
    let runs = stacks(Html, source);
    assert!(runs.iter().any(|(_, stack)| stack.starts_with(&[
        ROOT,
        "meta.embedded.block.html",
        "source.js"
    ])));
    assert!(runs.iter().any(|(_, stack)| stack.starts_with(&[
        ROOT,
        "meta.embedded.block.html",
        "source.css"
    ])));
    assert!(runs.contains(&("p", vec![ROOT, "meta.tag.structure.p.start.html", NAME])));
}

#[test]
fn embedded_boundaries_respect_line_edges_and_script_types() {
    let source = "\t<style></STYLE>  \r\nx <script type=module></script> y\r\n<script type='application/json'>{}</script>\n</style>";
    let runs = stacks(Html, source);
    let edges: Vec<_> = runs
        .iter()
        .filter_map(|(text, scopes)| {
            let scope = *scopes.last()?;
            (scope.starts_with("punctuation.whitespace.embedded.")
                || scope.ends_with("-ignored-vscode"))
            .then_some((*text, scope))
        })
        .collect();
    assert_eq!(
        edges,
        [
            ("\t", "punctuation.whitespace.embedded.leading.html"),
            ("<", "source.css-ignored-vscode"),
            ("  ", "punctuation.whitespace.embedded.trailing.html"),
            ("<", "source.js-ignored-vscode"),
        ]
    );
    assert!(captures(Html, source).contains(&("</", BRACKET)));
    super::check_prefixes(Html, source);
}

#[test]
fn nested_quotes_and_partial_elements_end_at_utf8_boundaries() {
    let source = "2 < 3 <!--Å--><DIV title='>😀' data-x=\"&amp;\">\r\n<img alt=雪/><a title='&";
    super::check_prefixes(Html, source);
    assert!(captures(Html, source).ends_with(&[
        ("title", "attribute"),
        ("=", "punctuation.delimiter.html"),
        ("'", "string"),
        ("&", "string"),
    ]));
}

#[test]
fn inline_languages_end_inside_the_closing_quote() {
    let tag = "meta.tag.structure.div.start.html";
    let quoted = "string.quoted.single.html";
    let start = "punctuation.definition.string.begin.html";
    let end = "punctuation.definition.string.end.html";
    for (name, attribute, embedded, language) in [
        (
            "onclick",
            "meta.attribute.event-handler.click.html",
            "meta.embedded.line.js",
            "source.js",
        ),
        (
            "style",
            "meta.attribute.style.html",
            "meta.embedded.line.css",
            "source.css",
        ),
    ] {
        let source = format!("<div {name}=''>");
        assert_eq!(
            stacks(Html, &source),
            [
                ("<", vec![ROOT, tag, BEGIN]),
                ("div", vec![ROOT, tag, NAME]),
                (" ", vec![ROOT, tag]),
                (name, vec![ROOT, tag, attribute, KEY]),
                ("=", vec![ROOT, tag, attribute, EQUAL]),
                ("'", vec![ROOT, tag, attribute, embedded, quoted, start]),
                (
                    "'",
                    vec![ROOT, tag, attribute, embedded, quoted, end, language]
                ),
                (">", vec![ROOT, tag, END]),
            ]
        );
    }
}

#[test]
fn raw_bodies_respect_their_language_and_template_boundaries() {
    let source = r#"<script type="module" lang="ts">const i: number = 1;</script>
<script type="application/ld+json">{"id":24}</script>
<style lang=scss>$color: red;</style>
<script type="text/plain"><p>foo</p></script>"#;
    let runs = stacks(Html, source);
    for (word, language) in [
        ("number", "source.ts"),
        ("24", "source.json"),
        ("red", "source.css.scss"),
    ] {
        assert!(
            runs.iter().any(|(text, stack)| *text == word
                && stack.starts_with(&[ROOT, "meta.embedded.block.html", language])),
            "{word} {runs:?}"
        );
    }
    assert!(runs.contains(&("<p>foo</p>", vec![ROOT, "meta.embedded.block.html"])));
}

#[test]
fn script_template_expressions_keep_nested_boundaries() {
    let src = r#"<script>const s = `名${format(`x${name}`)}`;</script>"#;
    let runs = stacks(Html, src);
    assert!(runs.contains(&(
        "format",
        vec![
            ROOT,
            "meta.embedded.block.html",
            "source.js",
            "string.template.js",
            "meta.template.expression.js",
            "meta.embedded.line.js",
            "meta.function-call.js",
            "entity.name.function.js"
        ]
    )));
    assert!(runs.contains(&(
        "name",
        vec![
            ROOT,
            "meta.embedded.block.html",
            "source.js",
            "string.template.js",
            "meta.template.expression.js",
            "meta.embedded.line.js",
            "string.template.js",
            "meta.template.expression.js",
            "meta.embedded.line.js",
            "variable.other.readwrite.js"
        ]
    )));
    assert!(captures(Html, src).contains(&("name", "variable")));
}
