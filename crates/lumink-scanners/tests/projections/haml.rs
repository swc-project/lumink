use super::{captures, stacks};
use lumink_scanners::{haml::Haml, slim::Slim};

#[test]
fn haml_distinguishes_selector_properties_and_unquoted_references() {
    let source = "!!! 5\n%a.link#go(href=\"/go\" active=@on)/\n%p = user\n%p= @name";
    assert_eq!(
        captures(Haml, source),
        [
            ("!!! 5", "tag.doctype"),
            ("%a", "tag"),
            (".link", "property"),
            ("#go", "property"),
            ("(", "punctuation.bracket"),
            ("href", "attribute"),
            ("=", "punctuation.delimiter"),
            ("\"/go\"", "string"),
            ("active", "attribute"),
            ("=", "punctuation.delimiter"),
            ("@on", "variable.special"),
            (")", "punctuation.bracket"),
            ("/", "punctuation.special"),
            ("%p", "tag"),
            ("= user", "string"),
            ("%p", "tag"),
            ("=", "keyword"),
            ("@name", "variable.special.instance"),
        ]
    );
}

#[test]
fn haml_preserves_tag_attribute_and_embedded_output_scopes() {
    let root = "text.haml";
    let tag = "meta.tag.haml";
    let attrs = "meta.section.attributes.plain.haml";
    let line = "meta.line.ruby.haml";
    let code = "source.ruby.embedded.haml";
    let name = "variable.other.readwrite.instance.ruby";
    assert_eq!(
        stacks(Haml, "%a(href=\"go\")= @name"),
        [
            ("%", vec![root, tag, "punctuation.definition.tag.haml"]),
            ("a", vec![root, tag, "entity.name.tag.haml"]),
            ("(", vec![root, attrs]),
            ("href", vec![root, attrs, "constant.other.symbol.ruby"]),
            ("=", vec![root, attrs, "punctuation"]),
            ("\"go\"", vec![root, attrs, "string.quoted.double.ruby"]),
            (")", vec![root, attrs]),
            ("=", vec![root, line]),
            (" ", vec![root, line, code]),
            (
                "@",
                vec![
                    root,
                    line,
                    code,
                    name,
                    "punctuation.definition.variable.ruby"
                ]
            ),
            ("name", vec![root, line, code, name]),
        ]
    );
}

#[test]
fn slim_expands_tag_chains_and_preserves_shorthands() {
    let source = "doctype html\nul#list: li.item title=\"ok\" Hi #{name}\nimg(src='/a' disabled)/";
    assert_eq!(
        captures(Slim, source),
        [
            ("doctype html", "keyword"),
            ("ul", "type"),
            ("#list", "constant"),
            (":", "punctuation.delimiter"),
            ("li", "type"),
            (".item", "function"),
            ("title", "attribute"),
            ("=", "punctuation.delimiter"),
            ("\"ok\"", "string"),
            ("Hi #{name}", "string"),
            ("#{name}", "embedded"),
            ("name", "variable"),
            ("img", "type"),
            ("(", "punctuation.bracket"),
            ("src", "attribute"),
            ("=", "punctuation.delimiter"),
            ("'/a'", "string"),
            ("disabled", "attribute"),
            (")", "punctuation.bracket"),
        ]
    );
}

#[test]
fn slim_quotes_and_output_stay_inside_the_tag() {
    let root = "text.slim";
    let tag = "meta.tag.slim";
    let gap = "text.html.embedded.whitespace.slim";
    let attr = "meta.attribute-with-value.slim";
    let string = "meta.string.html";
    let quote = "string.quoted.double.html";
    let embedded = "meta.embedded.slim";
    let line = "meta.line.ruby.slim";
    assert_eq!(
        stacks(Slim, "p.hi title=\"X\" = user"),
        [
            ("p", vec![root, tag, "entity.name.tag.slim"]),
            (
                ".",
                vec![root, tag, "punctuation.definition.attribute.class.slim"]
            ),
            (
                "hi",
                vec![root, tag, "entity.other.attribute-name.class.html"]
            ),
            (" ", vec![root, tag, gap]),
            (
                "title",
                vec![root, tag, attr, "entity.other.attribute-name.slim"]
            ),
            (
                "=",
                vec![root, tag, attr, "punctuation.separator.key-value.slim"]
            ),
            (
                "\"",
                vec![
                    root,
                    tag,
                    attr,
                    string,
                    quote,
                    "punctuation.definition.string.begin.html"
                ]
            ),
            ("X", vec![root, tag, attr, string, quote]),
            (
                "\"",
                vec![
                    root,
                    tag,
                    attr,
                    string,
                    quote,
                    "punctuation.definition.string.end.html"
                ]
            ),
            (" ", vec![root, tag, gap]),
            (
                "=",
                vec![
                    root,
                    tag,
                    embedded,
                    line,
                    "punctuation.section.embedded.slim"
                ]
            ),
            (
                " user",
                vec![
                    root,
                    tag,
                    embedded,
                    line,
                    embedded,
                    "meta.string.ruby",
                    "source.ruby.embedded.slim",
                    "entity.other.slim.ruby-line"
                ]
            ),
        ]
    );
}

#[test]
fn slim_constants_must_fill_the_entire_attribute_value() {
    let source = "input disabled=true title='true'\ninput[hidden=false value=nil]\ninput data=true_flag label=true.to_s";
    let runs = stacks(Slim, source);
    let constants: Vec<_> = runs
        .iter()
        .filter(|(_, scopes)| scopes.ends_with(&["constant.language.slim"]))
        .map(|(text, _)| *text)
        .collect();
    assert_eq!(constants, ["true", "false", "nil"]);
    let zed = captures(Slim, source);
    assert!(zed.contains(&("false", "boolean")));
    assert!(zed.contains(&("nil", "constant.builtin")));
    assert!(zed.contains(&("true_flag", "variable")));
    assert!(zed.contains(&("to_s", "function.method")));
}

#[test]
fn double_equals_means_interpolated_text_or_raw_ruby() {
    assert_eq!(
        captures(Haml, "%p== Hi #{name}"),
        [
            ("%p", "tag"),
            ("== Hi #{name}", "string"),
            ("#{name}", "embedded"),
            ("{", "punctuation.bracket"),
            ("name", "variable"),
            ("}", "punctuation.bracket"),
        ]
    );
    assert_eq!(
        captures(Slim, "p class==\"hi\" *attrs == name"),
        [
            ("p", "type"),
            ("class", "attribute"),
            ("==", "punctuation.delimiter"),
            ("\"hi\"", "string"),
            ("attrs", "variable"),
            ("==", "keyword"),
            ("name", "variable"),
        ]
    );
}

#[test]
fn comments_and_verbatim_blocks_stop_at_the_next_sibling() {
    assert_eq!(
        captures(Haml, "-# hidden\r\n  %p x\r\n\r\n  = ignored\r\n%p ok"),
        [
            ("-# hidden\r\n  %p x\r\n\r\n  = ignored", "comment"),
            ("%p", "tag"),
            ("ok", "string"),
        ]
    );
    assert_eq!(
        captures(Slim, "/! visible\n  a hidden\n| text\n  b literal\np last"),
        [
            ("/! visible\n  a hidden", "comment"),
            ("| text\n  b literal", "string"),
            ("p", "type"),
            ("last", "string"),
        ]
    );
    let root = "text.slim";
    let comment = "comment.block.html.slim";
    let line = "comment.line.slash.slim";
    assert_eq!(
        stacks(Slim, "/! note\n  child\nbr/"),
        [
            (
                "/!",
                vec![root, comment, line, "punctuation.definition.comment.slim"]
            ),
            (" note", vec![root, comment, line]),
            ("  child", vec![root, comment]),
            ("br", vec![root, "meta.tag.slim", "entity.name.tag.slim"]),
            (
                "/",
                vec![root, "meta.tag.slim", "punctuation.terminator.tag.slim"]
            ),
        ]
    );
}

#[test]
fn object_references_and_ruby_hashes_keep_their_own_brackets() {
    let source = "%li[@row, :record]{ data: {\n  id: @id\n} }= item";
    assert_eq!(
        captures(Haml, source),
        [
            ("%li", "tag"),
            ("[", "punctuation.bracket"),
            ("@row", "variable.special"),
            (",", "punctuation.delimiter"),
            (":record", "string.special.symbol"),
            ("]", "punctuation.bracket"),
            ("{", "punctuation.bracket"),
            ("data", "string.special.symbol"),
            (":", "string.special.symbol"),
            ("{", "punctuation.bracket"),
            ("id", "string.special.symbol"),
            (":", "string.special.symbol"),
            ("@id", "variable.special.instance"),
            ("}", "punctuation.bracket"),
            ("}", "punctuation.bracket"),
            ("=", "keyword"),
            ("item", "variable"),
        ]
    );
}

#[test]
fn multiline_attributes_end_after_the_outer_delimiter() {
    let source = "a[\n  href=url_for('x', name)\n  title=\"写#{name}\"\n] = @person";
    assert_eq!(
        captures(Slim, source),
        [
            ("a", "type"),
            ("[", "punctuation.bracket"),
            ("href", "attribute"),
            ("=", "punctuation.delimiter"),
            ("url_for", "function.method"),
            ("(", "punctuation.bracket"),
            ("'x'", "string"),
            (",", "punctuation.delimiter"),
            ("name", "variable"),
            (")", "punctuation.bracket"),
            ("title", "attribute"),
            ("=", "punctuation.delimiter"),
            ("\"写#{name}\"", "string"),
            ("#{name}", "embedded"),
            ("name", "variable"),
            ("]", "punctuation.bracket"),
            ("=", "keyword"),
            ("@person", "variable.special.instance"),
        ]
    );
}

#[test]
fn interpolation_respects_escapes_and_braces_in_ruby_literals() {
    let source = r#"%p \#{kept} #{foo("}")} <b>ok</b>"#;
    assert_eq!(
        captures(Haml, source),
        [
            ("%p", "tag"),
            (&source[3..], "string"),
            ("\\#{", "string.escape"),
            ("#{foo(\"}\")}", "embedded"),
            ("{", "punctuation.bracket"),
            ("foo", "function.method"),
            ("(", "punctuation.bracket"),
            ("\"}\"", "string"),
            (")", "punctuation.bracket"),
            ("}", "punctuation.bracket"),
            ("<", "punctuation.bracket.html"),
            ("b", "tag"),
            (">", "punctuation.bracket.html"),
            ("</", "punctuation.bracket.html"),
            ("b", "tag"),
            (">", "punctuation.bracket.html"),
        ]
    );
    let source = r##"| #{{user}} <em title="#{name}">x</em>"##;
    let runs = stacks(Slim, source);
    assert!(runs.iter().any(|(text, path)| *text == "#{{"
        && path.ends_with(&["punctuation.section.interpolation.begin.slim"])));
    assert!(runs.contains(&(
        "name",
        vec![
            "text.slim",
            "text.html.embedded.slim",
            "meta.tag.inline.em.start.html",
            "meta.attribute.title.html",
            "string.quoted.double.html",
            "meta.interpolation.slim",
            "meta.string.ruby",
            "source.ruby.embedded.slim",
        ]
    )));
}

#[test]
fn filters_delegate_only_the_indented_body() {
    let source = ":ruby\n  x = 42\n:css\n  a { color: red; }\n%p done";
    assert_eq!(
        captures(Haml, source),
        [
            (":", "punctuation.delimiter"),
            ("ruby", "function"),
            ("x", "variable"),
            ("=", "operator"),
            ("42", "number"),
            (":", "punctuation.delimiter"),
            ("css", "function"),
            ("a", "tag"),
            ("{", "punctuation.bracket"),
            ("color", "property"),
            (":", "punctuation.delimiter"),
            ("red", "constant.builtin"),
            (";", "punctuation.delimiter"),
            ("}", "punctuation.bracket"),
            ("%p", "tag"),
            ("done", "string"),
        ]
    );
    assert_eq!(
        captures(Slim, "javascript:\n  const x = 7;\np last"),
        [
            ("javascript", "function.builtin"),
            (":", "punctuation.delimiter"),
            ("const", "keyword.declaration"),
            ("x", "variable"),
            ("=", "operator"),
            ("7", "number"),
            (";", "punctuation.delimiter"),
            ("p", "type"),
            ("last", "string"),
        ]
    );
}

#[test]
fn pipe_lines_and_comma_continuations_leave_the_next_tag_alone() {
    assert_eq!(
        captures(Haml, "%p= value + |\n  2 |\n= link_to 'x',\n  path\n%br/"),
        [
            ("%p", "tag"),
            ("=", "keyword"),
            ("value", "variable"),
            ("+", "operator"),
            ("|", "punctuation.special"),
            ("2", "number"),
            ("|", "punctuation.special"),
            ("=", "keyword"),
            ("link_to", "function.method"),
            ("'x'", "string"),
            (",", "punctuation.delimiter"),
            ("path", "variable"),
            ("%br", "tag"),
            ("/", "punctuation.special"),
        ]
    );
    assert_eq!(
        captures(Slim, "p.w-1/2 | text"),
        [("p", "type"), (".w-1/2", "function"), ("| text", "string"),]
    );
}

#[test]
fn truncated_lists_and_interpolations_recover_at_line_boundaries() {
    assert_eq!(
        captures(Haml, "%p(title=\"未完\n%br/"),
        [
            ("%p", "tag"),
            ("(", "punctuation.bracket"),
            ("title", "attribute"),
            ("=", "punctuation.delimiter"),
            ("\"未完", "string"),
            ("%br", "tag"),
            ("/", "punctuation.special"),
        ]
    );
    for source in [
        "%p(to=\"#{👋}\")\r\n%a[who, :row]",
        "p: b.x title='#{\"}\"}' Hello #{{名}}",
        "| <div id=\"#{x}\">",
    ] {
        super::check_prefixes(Slim, source);
        super::check_prefixes(Haml, source);
    }
}
