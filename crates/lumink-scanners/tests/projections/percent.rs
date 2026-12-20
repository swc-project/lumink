use super::{captures, stacks};
use lumink_core::{InvalidOutput, Language};
use lumink_scanners::{ejs::Ejs, erb::Erb};

#[test]
fn erb_keeps_the_instance_sigil_and_method_call_in_the_ruby_body() {
    let text = "<%= @user.name %>";
    assert_eq!(
        captures(Erb, text),
        [
            ("<%=", "keyword"),
            ("@user", "variable.special.instance"),
            (".", "punctuation.delimiter"),
            ("name", "function.method"),
            ("%>", "keyword"),
        ]
    );
    let root = "text.html.erb";
    let line = "meta.embedded.line.erb";
    let body = "source.ruby.embedded.erb";
    let instance = "variable.other.readwrite.instance.ruby";
    assert_eq!(
        stacks(Erb, text),
        [
            (
                "<%=",
                vec![root, line, "punctuation.section.embedded.begin.erb"]
            ),
            (" ", vec![root, line, body]),
            (
                "@",
                vec![
                    root,
                    line,
                    body,
                    instance,
                    "punctuation.definition.variable.ruby"
                ]
            ),
            ("user", vec![root, line, body, instance]),
            (
                ".",
                vec![root, line, body, "punctuation.separator.method.ruby"]
            ),
            (
                "name",
                vec![
                    root,
                    line,
                    body,
                    "meta.function-call.ruby",
                    "entity.name.function.ruby"
                ]
            ),
            (" ", vec![root, line, body]),
            (
                "%>",
                vec![root, line, "punctuation.section.embedded.end.erb"]
            ),
        ]
    );
}

#[test]
fn ejs_uses_javascript_members_inside_the_template_scopes() {
    let text = "<%= user.name %>";
    assert_eq!(
        captures(Ejs, text),
        [
            ("<%=", "tag"),
            ("user", "variable"),
            (".", "punctuation.delimiter"),
            ("name", "property"),
            ("%>", "tag"),
        ]
    );
    let root = "text.html.ejs";
    let line = "meta.tag.metadata.script.ejs";
    let embedded = "meta.embedded.ejs";
    let js = "source.js";
    let mark = "keyword.operator.relational.js";
    assert_eq!(
        stacks(Ejs, text),
        [
            ("<%=", vec![root, line, "meta.embedded.*", mark]),
            (" ", vec![root, line, embedded, js]),
            (
                "user",
                vec![root, line, embedded, js, "variable.other.object.js"]
            ),
            (
                ".",
                vec![root, line, embedded, js, "punctuation.accessor.js"]
            ),
            (
                "name",
                vec![root, line, embedded, js, "variable.other.property.js"]
            ),
            (" ", vec![root, line, embedded, js]),
            ("%>", vec![root, line, mark]),
        ]
    );
}

#[test]
fn literal_openers_and_comments_never_enter_the_expression_scanner() {
    fn check(lang: impl Language<Error = InvalidOutput> + Copy, mark: &str) {
        let comment = "<%# @hidden + true %>";
        assert_eq!(
            captures(lang, "<%%= literal %><%# @hidden + true %>"),
            [(comment, "comment"), ("<%#", mark), ("%>", mark)]
        );
        assert_eq!(
            captures(lang, "<%# 未完成"),
            [("<%# 未完成", "comment"), ("<%#", mark)]
        );
    }
    check(Erb, "keyword");
    check(Ejs, "tag");
    let root = "text.html.ejs";
    let block = "comment.block.ejs";
    let mark = "punctuation.definition.comment.ejs";
    assert_eq!(
        stacks(Ejs, "<%# note %>"),
        [
            ("<%#", vec![root, block, mark]),
            (" note ", vec![root, block]),
            ("%>", vec![root, block, mark]),
        ]
    );
}

#[test]
fn trim_and_raw_output_markers_depend_on_the_host() {
    let text = "<%_foo_%>";
    assert_eq!(
        captures(Erb, text),
        [("<%", "keyword"), ("_foo_", "variable"), ("%>", "keyword")]
    );
    assert_eq!(
        captures(Ejs, text),
        [("<%_", "tag"), ("foo", "variable"), ("_%>", "tag")]
    );
    assert_eq!(
        captures(Erb, "<%== raw -%>"),
        [("<%==", "keyword"), ("raw", "variable"), ("-%>", "keyword")]
    );
    assert_eq!(
        captures(Ejs, "<%- include('row') -%>"),
        [
            ("<%-", "tag"),
            ("include", "function"),
            ("(", "punctuation.bracket"),
            ("'row'", "string"),
            (")", "punctuation.bracket"),
            ("-%>", "tag"),
        ]
    );
}

#[test]
fn ruby_interpolation_symbols_and_block_parameters_nest_without_crossing_tags() {
    let text = r##"<% @users.each do |u| %><%= link_to "Hi #{u}", class: :title %><% end %>"##;
    assert_eq!(
        captures(Erb, text),
        [
            ("<%", "keyword"),
            ("@users", "variable.special.instance"),
            (".", "punctuation.delimiter"),
            ("each", "function.method"),
            ("do", "keyword"),
            ("|", "punctuation.bracket"),
            ("u", "variable.parameter"),
            ("|", "punctuation.bracket"),
            ("%>", "keyword"),
            ("<%=", "keyword"),
            ("link_to", "function.method"),
            (r##""Hi #{u}""##, "string"),
            ("#{u}", "embedded"),
            ("#{", "punctuation.special"),
            ("u", "variable"),
            ("}", "punctuation.special"),
            (",", "punctuation.delimiter"),
            ("class", "string.special.symbol"),
            (":", "string.special.symbol"),
            (":title", "string.special.symbol"),
            ("%>", "keyword"),
            ("<%", "keyword"),
            ("end", "keyword"),
            ("%>", "keyword"),
        ]
    );
    assert!(stacks(Erb, text).iter().any(|(token, stack)| {
        *token == "u"
            && stack
                == &[
                    "text.html.erb",
                    "meta.embedded.line.erb",
                    "source.ruby.embedded.erb",
                    "string.quoted.double.interpolated.ruby",
                    "meta.embedded.line.ruby",
                    "source.ruby",
                ]
    }));
}

#[test]
fn ruby_selectors_keep_method_names_and_special_scopes_separate() {
    let text = "<%= User.new.class %>";
    assert_eq!(
        captures(Erb, text),
        [
            ("<%=", "keyword"),
            ("User", "type"),
            (".", "punctuation.delimiter"),
            ("new", "function.method"),
            (".", "punctuation.delimiter"),
            ("class", "function.method"),
            ("%>", "keyword"),
        ]
    );
    assert!(stacks(Erb, text).contains(&(
        "new",
        vec![
            "text.html.erb",
            "meta.embedded.line.erb",
            "source.ruby.embedded.erb",
            "keyword.other.special-method.ruby",
        ]
    )));
}

#[test]
fn quoted_values_resume_in_html_after_a_template_injection() {
    let text = r#"<p title="Hi <%= @用戶 %>!">🌱</p>"#;
    let runs = stacks(Erb, text);
    let tag = "meta.tag.structure.p.start.html";
    let attr = "meta.attribute.title.html";
    let quote = "string.quoted.double.html";
    assert!(runs.contains(&(
        "用戶",
        vec![
            "text.html.erb",
            tag,
            attr,
            quote,
            "meta.embedded.line.erb",
            "source.ruby.embedded.erb",
            "variable.other.readwrite.instance.ruby",
        ],
    )));
    assert!(runs.contains(&("!", vec!["text.html.erb", tag, attr, quote])));
    assert!(runs.contains(&("🌱", vec!["text.html.erb"])));
    let tags = captures(Ejs, r#"<input <% if (ok) { %>value=<%= x %><% } %>>"#);
    assert!(tags.contains(&("value", "attribute")));
    assert!(tags.contains(&("x", "variable")));
    assert_eq!(tags.last(), Some(&(">", "punctuation.bracket.html")));
}

#[test]
fn multiline_and_unfinished_bodies_stay_within_template_boundaries() {
    let text = "<%\r\n@名\r\n%>";
    assert!(stacks(Erb, text).contains(&(
        "名",
        vec![
            "text.html.erb",
            "meta.embedded.block.erb",
            "source.ruby.embedded.erb",
            "variable.other.readwrite.instance.ruby"
        ],
    )));
    assert!(stacks(Ejs, "<%\r\nx\r\n%>").contains(&(
        "x",
        vec![
            "text.html.ejs",
            "meta.block.ejs",
            "source.js",
            "variable.other.readwrite.js"
        ],
    )));
    assert_eq!(
        captures(Erb, r#"<%= "%%>" %>"#),
        [
            ("<%=", "keyword"),
            (r#""%%>""#, "string"),
            ("%>", "keyword")
        ]
    );
    fn check(lang: impl Language<Error = InvalidOutput> + Copy) {
        let broken = r#"<%= "unfinished %><b>x</b>"#;
        assert!(captures(lang, broken).contains(&("b", "tag")));
        let input = r##"<i title="<%= "à #{foo("中")}" %>"><%# ignored %></i>"##;
        super::check_prefixes(lang, input);
    }
    check(Erb);
    check(Ejs);
}
