use super::{captures, stacks};
use lumink_scanners::{svg::Svg, xhtml::Xhtml, xml::Xml, xslt::Xslt};

const XML: &str = "text.xml";
const TAG: &str = "meta.tag.xml";
const MARK: &str = "punctuation.definition.tag.xml";
const SPLIT: &str = "punctuation.separator.namespace.xml";
const DOUBLE: &str = "string.quoted.double.xml";
const ENTITY: &str = "constant.character.entity.xml";
const CONSTANT: &str = "punctuation.definition.constant.xml";
const DELIMITER: &str = "punctuation.delimiter";

#[test]
fn zed_names_stay_whole_and_entities_nest_in_values() {
    let source = r#"<n:tag a:x="&amp;">t&#x41;</n:tag>"#;
    assert_eq!(
        captures(Xml, source),
        [
            ("<", DELIMITER),
            ("n:tag", "tag"),
            ("a:x", "property"),
            ("=", "operator"),
            (r#""&amp;""#, "string"),
            ("\"", DELIMITER),
            ("&amp;", "constant"),
            ("&amp;", "constant.builtin"),
            ("\"", DELIMITER),
            (">", DELIMITER),
            ("t", "markup"),
            ("&#x41;", "constant"),
            ("</", DELIMITER),
            ("n:tag", "tag"),
            (">", DELIMITER),
        ]
    );
}

#[test]
fn textmate_keeps_namespace_and_entity_scopes() {
    let source = r#"<n:tag a:x="&amp;"/>"#;
    assert_eq!(
        stacks(Xml, source),
        [
            ("<", vec![XML, TAG, MARK]),
            ("n", vec![XML, TAG, "entity.name.tag.namespace.xml"]),
            (":", vec![XML, TAG, "entity.name.tag.xml", SPLIT]),
            ("tag", vec![XML, TAG, "entity.name.tag.localname.xml"]),
            (" ", vec![XML, TAG]),
            (
                "a",
                vec![XML, TAG, "entity.other.attribute-name.namespace.xml"]
            ),
            (
                ":",
                vec![XML, TAG, "entity.other.attribute-name.xml", SPLIT]
            ),
            (
                "x",
                vec![XML, TAG, "entity.other.attribute-name.localname.xml"]
            ),
            ("=", vec![XML, TAG]),
            (
                "\"",
                vec![XML, TAG, DOUBLE, "punctuation.definition.string.begin.xml"]
            ),
            ("&", vec![XML, TAG, DOUBLE, ENTITY, CONSTANT]),
            ("amp", vec![XML, TAG, DOUBLE, ENTITY]),
            (";", vec![XML, TAG, DOUBLE, ENTITY, CONSTANT]),
            (
                "\"",
                vec![XML, TAG, DOUBLE, "punctuation.definition.string.end.xml"]
            ),
            ("/>", vec![XML, TAG, MARK]),
        ]
    );
}

#[test]
fn adjacent_empty_pairs_keep_the_extra_name_scope() {
    let pair = "meta.tag.no-content.xml";
    let name = vec![
        XML,
        pair,
        "entity.name.tag.xml",
        "entity.name.tag.localname.xml",
    ];
    assert_eq!(
        stacks(Xml, "<a></a>"),
        [
            ("<", vec![XML, pair, MARK]),
            ("a", name.clone()),
            (">", vec![XML, pair, MARK]),
            ("</", vec![XML, pair, MARK]),
            ("a", name),
            (">", vec![XML, pair, MARK]),
        ]
    );
    assert_eq!(stacks(Xml, "<a>\r\n</a>")[0].1, [XML, TAG, MARK]);
}

#[test]
fn processing_instructions_and_xml_declarations_have_distinct_values() {
    let source =
        "<?xml version='1.0' encoding=\"UTF-8\" standalone='yes'?>\n<?t name=\"test\" ?>\n<e/>";
    assert_eq!(
        captures(Xml, source),
        [
            ("<?", DELIMITER),
            ("xml", "keyword"),
            ("version", "property"),
            ("=", "operator"),
            ("'", DELIMITER),
            ("1.0", "number"),
            ("'", DELIMITER),
            ("encoding", "property"),
            ("=", "operator"),
            ("\"", DELIMITER),
            ("UTF-8", "string.special"),
            ("\"", DELIMITER),
            ("standalone", "property"),
            ("=", "operator"),
            ("'", DELIMITER),
            ("yes", "boolean"),
            ("'", DELIMITER),
            ("?>", DELIMITER),
            ("<?t name=\"test\" ?>", "embedded"),
            ("<?", DELIMITER),
            ("t", "keyword"),
            ("?>", DELIMITER),
            ("<", DELIMITER),
            ("e", "tag"),
            ("/>", DELIMITER),
        ]
    );
    let pi = "meta.tag.preprocessor.xml";
    let runs = stacks(Xml, source);
    assert!(runs.contains(&(" version", vec![XML, pi, "entity.other.attribute-name.xml"])));
    assert!(runs.contains(&("test", vec![XML, pi, DOUBLE])));
    let stylesheet = captures(Xml, r#"<?xml-stylesheet href="a&amp;b"?>"#);
    assert!(stylesheet.contains(&("href", "property")));
    assert!(stylesheet.contains(&(r#""a&amp;b""#, "string")));
    assert!(!stylesheet.iter().any(|(_, kind)| *kind == "embedded"));
}

#[test]
fn processing_instructions_are_allowed_in_element_content() {
    // XML 1.0 productions 16 and 43 permit this PI in an element even
    // though tree-sitter-xml 5000ae8f recovers it as an error.
    let source = r#"<a><?pi ok "test" ?></a>"#;
    let names = captures(Xml, source);
    assert!(names.contains(&(r#"<?pi ok "test" ?>"#, "embedded")));
    assert!(!names.iter().any(|(_, kind)| *kind == "error"));
}

#[test]
fn doctype_subset_lexes_declarations_without_expansion() {
    let source = r#"<!DOCTYPE n PUBLIC "t" "sys" [
<!ENTITY ok "X&amp;Y">
<!ENTITY % data SYSTEM "dtd">
%data;
<!ELEMENT n (#PCDATA)>
<!ATTLIST n mode (red|blue) #REQUIRED>
]><n>&ok;</n>"#;
    let names = captures(Xml, source);
    for capture in [
        ("DOCTYPE", "keyword"),
        ("n", "type"),
        (r#""t""#, "string.special"),
        ("sys", "markup.link"),
        ("[", "punctuation.bracket"),
        ("ok", "constant"),
        (r#""X&amp;Y""#, "string"),
        ("%", "operator"),
        ("data", "constant"),
        ("dtd", "markup.link"),
        ("%data;", "constant"),
        ("#PCDATA", "type.builtin"),
        ("mode", "property"),
        ("red", "string"),
        ("|", "operator"),
        ("#REQUIRED", "attribute"),
        ("]", "punctuation.bracket"),
        ("&ok;", "constant"),
    ] {
        assert!(names.contains(&capture), "{capture:?}");
    }
    let doc = "meta.tag.sgml.doctype.xml";
    let subset = "meta.internalsubset.xml";
    let runs = stacks(Xml, source);
    assert!(runs.contains(&("ok", vec![XML, doc, subset, "variable.language.entity.xml"])));
    assert!(runs.contains(&("dtd", vec![XML, doc, subset, DOUBLE])));
    assert!(runs.contains(&(
        "data",
        vec![XML, doc, subset, "constant.character.parameter-entity.xml"]
    )));
    assert!(runs.contains(&("ok", vec![XML, ENTITY])));
}

#[test]
fn dtd_defaults_can_contain_delimiters_and_entity_references() {
    let text = r#"<!DOCTYPE r [<!ATTLIST r name CDATA "x>] &amp;" %more;>]><n:r></n:r>"#;
    super::check_prefixes(Xml, text);
    let runs = stacks(Xml, text);
    let doc = "meta.tag.sgml.doctype.xml";
    let subset = "meta.internalsubset.xml";
    assert!(runs.contains(&("amp", vec![XML, doc, subset, ENTITY])));
    assert!(runs.contains(&(
        "more",
        vec![XML, doc, subset, "constant.character.parameter-entity.xml"]
    )));
    let names = captures(Xml, text);
    assert!(names.contains(&(r#""x>] &amp;""#, "string")));
    assert_eq!(
        names.iter().filter(|&&item| item == ("n:r", "tag")).count(),
        2
    );
}

#[test]
fn attribute_names_and_enumeration_values_may_look_like_dtd_keywords() {
    let source = r#"<!DOCTYPE a [<!ELEMENT a (ANY,EMPTY)>
<!ATTLIST a ID CDATA #REQUIRED type (ID|CDATA) "ID" lang CDATA #IMPLIED>]><a/>"#;
    let names = captures(Xml, source);
    assert!(names.contains(&("ANY", "property")));
    assert!(names.contains(&("ID", "property")));
    assert!(names.contains(&("ID", "string")));
    assert!(names.contains(&("CDATA", "type.builtin")));
    assert!(names.contains(&("CDATA", "string")));
}

#[test]
fn opaque_sections_only_interpret_their_own_delimiters() {
    let source = "<r><!--a--><![CDATA[<raw>&foo;]]></r>";
    assert_eq!(
        captures(Xml, source),
        [
            ("<", DELIMITER),
            ("r", "tag"),
            (">", DELIMITER),
            ("<!--a-->", "comment"),
            ("<![CDATA[", "markup.heading"),
            ("[", "punctuation.bracket"),
            ("<raw>&foo;", "markup.raw"),
            ("]]>", DELIMITER),
            ("]]>", "markup.heading"),
            ("</", DELIMITER),
            ("r", "tag"),
            (">", DELIMITER),
        ]
    );
    let runs = stacks(Xml, source);
    assert!(runs.contains(&(
        "<!--",
        vec![
            XML,
            "comment.block.xml",
            "punctuation.definition.comment.xml"
        ]
    )));
    assert!(runs.contains(&("<raw>&foo;", vec![XML, "string.unquoted.cdata.xml"])));
}

#[test]
fn svg_embeds_scripts_and_styles_only_when_the_element_requests_it() {
    let source = r#"<svg><style><![CDATA[path { fill: red; }]]></style>
<script>const x = 1;</script><script type="text/plain">const y = 2;</script></svg>"#;
    let plain = stacks(Xml, source);
    assert!(
        !plain
            .iter()
            .any(|(_, scopes)| scopes.contains(&"source.css") || scopes.contains(&"source.js"))
    );
    let runs = stacks(Svg, source);
    assert!(runs.iter().any(|(text, scopes)| *text == "fill"
        && scopes.starts_with(&[XML, "string.unquoted.cdata.xml", "source.css"])));
    assert!(
        runs.iter()
            .any(|(text, scopes)| *text == "const" && scopes.contains(&"source.js"))
    );
    assert!(runs.contains(&("const y = 2;", vec![XML])));
    let names = captures(Svg, source);
    assert!(names.contains(&("fill", "property")));
    assert!(names.contains(&("1", "number")));
    assert!(!names.contains(&("2", "number")));
}

#[test]
fn xhtml_combines_html_scopes_with_xml_name_and_quote_rules() {
    let source = r#"<p id="a">x&amp;y<br /></p>"#;
    let root = "text.html.derivative";
    let runs = stacks(Xhtml, source);
    assert!(runs.contains(&(
        "id",
        vec![
            root,
            "meta.tag.structure.p.start.html",
            "meta.attribute.id.html",
            "entity.other.attribute-name.html"
        ]
    )));
    assert!(runs.contains(&(
        "/>",
        vec![
            root,
            "meta.tag.inline.br.void.html",
            "punctuation.definition.tag.end.html"
        ]
    )));
    let roles = captures(Xhtml, source);
    assert!(roles.contains(&("id", "attribute")));
    assert!(roles.contains(&("&amp;", "string.special")));
    assert!(captures(Xhtml, "<p lang=en/>").contains(&("en", "error")));
    assert!(
        !stacks(Xhtml, "<STYLE>p{}</STYLE>")
            .iter()
            .any(|(_, s)| s.contains(&"source.css"))
    );
}

#[test]
fn xhtml_numeric_reference_semicolons_stay_inside_the_entity() {
    let source = r#"<p xml:lang="de" title="&#42;">&#x2A;&amp;</p>"#;
    let runs = stacks(Xhtml, source);
    assert!(runs.iter().any(|(text, scopes)| *text == "de"
        && scopes.ends_with(&[
            "meta.attribute.unrecognized.xml:lang.html",
            "string.quoted.double.html"
        ])));
    let marks: Vec<_> = runs
        .iter()
        .filter(|(_, scopes)| scopes.ends_with(&["punctuation.definition.entity.html"]))
        .map(|(text, _)| *text)
        .collect();
    assert_eq!(marks, ["&", "&", "&", ";"]);
    let xml_marks = stacks(Xml, source)
        .iter()
        .filter(|(_, scopes)| scopes.ends_with(&["punctuation.definition.constant.xml"]))
        .count();
    assert_eq!(xml_marks, 6);
}

#[test]
fn xhtml_declarations_and_raw_data_reuse_the_html_scope_vocabulary() {
    let source = "<?xml version='1.0'?>\n<!DOCTYPE html>\n<html><![CDATA[raw]]></html>";
    let root = "text.html.derivative";
    let runs = stacks(Xhtml, source);
    assert!(runs.contains(&(
        "1.0",
        vec![
            root,
            "meta.tag.metadata.processing.xml.html",
            "meta.attribute.unrecognized.version.html",
            "string.quoted.single.html"
        ]
    )));
    assert!(runs.contains(&(
        "DOCTYPE",
        vec![
            root,
            "meta.tag.metadata.doctype.html",
            "entity.name.tag.html"
        ]
    )));
    assert!(runs.contains(&(
        "raw",
        vec![
            root,
            "meta.tag.metadata.cdata.html",
            "string.other.inline-data.html"
        ]
    )));
}

#[test]
fn xslt_template_scope_stops_at_the_start_tag() {
    let source = r#"<xsl:template match="@id"><xsl:value-of select="$x"/></xsl:template>"#;
    let xsl = "text.xml.xsl";
    let template = "meta.tag.xml.template";
    let runs = stacks(Xslt, source);
    assert!(runs.contains(&(
        "template",
        vec![xsl, template, "entity.name.tag.localname.xml"]
    )));
    assert!(runs.contains(&("@id", vec![xsl, template, DOUBLE])));
    assert!(runs.contains(&("$x", vec![xsl, TAG, DOUBLE])));
    assert!(runs.contains(&("template", vec![xsl, TAG, "entity.name.tag.localname.xml"])));
    assert!(captures(Xslt, source).contains(&("xsl:value-of", "tag")));
    assert!(
        !stacks(Xml, source)
            .iter()
            .any(|(_, s)| s.contains(&template))
    );
}

#[test]
fn long_names_resume_at_xml_punctuation_and_unicode() {
    let text = "<ns:abcdefghijklmnop0123456789abcdef-文.a_9/>";
    assert!(captures(Xml, text).contains(&("ns:abcdefghijklmnop0123456789abcdef-文.a_9", "tag")));
    assert!(stacks(Xml, text).contains(&(
        "abcdefghijklmnop0123456789abcdef-文.a_9",
        vec![XML, TAG, "entity.name.tag.localname.xml"],
    )));
    super::check_prefixes(Xml, text);
}

#[test]
fn unicode_names_and_truncated_markup_preserve_offsets_and_recover() {
    let source = r#"<文:🚀 名·字='x &bad &#x3a;'><broken a="x<ok/>"#;
    let names = captures(Xml, source);
    assert!(names.contains(&("文:🚀", "tag")));
    assert!(names.contains(&("名·字", "property")));
    assert!(names.contains(&("&#x3a;", "constant")));
    assert!(names.contains(&("ok", "tag")));
    let runs = stacks(Xml, source);
    assert!(runs.contains(&(
        "&",
        vec![
            XML,
            TAG,
            "string.quoted.single.xml",
            "invalid.illegal.bad-ampersand.xml"
        ]
    )));
    assert!(runs.contains(&("ok", vec![XML, TAG, "entity.name.tag.localname.xml"])));
    for sample in [
        source,
        "<!DOCTYPE p [<!ENTITY % x SYSTEM 'x'>%x;]><p>😀</p>",
        "<?xml version='1.0'?>\r\n<svg:style><![CDATA[p{color:red}]]></svg:style>",
        "<!--bad--comment--><x:a a='&amp;'></x:a>",
    ] {
        super::check_prefixes(Xml, sample);
        super::check_prefixes(Svg, sample);
        super::check_prefixes(Xhtml, sample);
        super::check_prefixes(Xslt, sample);
    }
}
