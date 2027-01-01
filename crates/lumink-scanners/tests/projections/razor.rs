use super::{captures, stacks};
use lumink_scanners::razor::Razor;

const ROOT: &str = "text.html.cshtml";
const TRANSITION: &str = "keyword.control.cshtml.transition";

#[test]
fn comments_escapes_and_addresses_are_opaque() {
    let text = "@* <b>@a *@<!--@b-->@@x a@example.org";
    assert_eq!(
        captures(Razor, text),
        [
            ("@* <b>@a *@", "comment"),
            ("<!--@b-->", "comment"),
            ("@@", "constant.macro"),
        ]
    );
    let razor = "meta.comment.razor";
    let star = "keyword.control.razor.comment.star";
    let html = "comment.block.html";
    let mark = "punctuation.definition.comment.html";
    assert_eq!(
        stacks(Razor, text),
        [
            ("@", vec![ROOT, razor, TRANSITION]),
            ("*", vec![ROOT, razor, star]),
            (" <b>@a ", vec![ROOT, razor, "comment.block.razor"]),
            ("*", vec![ROOT, razor, star]),
            ("@", vec![ROOT, razor, TRANSITION]),
            ("<!--", vec![ROOT, html, mark]),
            ("@b", vec![ROOT, html]),
            ("-->", vec![ROOT, html, mark]),
            (
                "@@",
                vec![ROOT, "constant.character.escape.razor.transition"]
            ),
            ("x a@example.org", vec![ROOT]),
        ]
    );
}

#[test]
fn tag_and_attribute_parents_are_preserved() {
    let source = r#"<p class="ok">Hi</p>"#;
    assert_eq!(
        captures(Razor, source),
        [
            ("<", "punctuation.bracket.html"),
            ("p", "tag"),
            ("class", "attribute"),
            ("=", "punctuation.delimiter.html"),
            ("\"", "string"),
            ("ok", "string"),
            ("\"", "string"),
            (">", "punctuation.bracket.html"),
            ("</", "punctuation.bracket.html"),
            ("p", "tag"),
            (">", "punctuation.bracket.html"),
        ]
    );
    let start = "meta.tag.structure.p.start.html";
    let end = "meta.tag.structure.p.end.html";
    let attr = "meta.attribute.class.html";
    let tag = "entity.name.tag.html";
    let open = "punctuation.definition.tag.begin.html";
    let close = "punctuation.definition.tag.end.html";
    let value = "string.quoted.double.html";
    assert_eq!(
        stacks(Razor, source),
        [
            ("<", vec![ROOT, start, open]),
            ("p", vec![ROOT, start, tag]),
            (" ", vec![ROOT, start]),
            (
                "class",
                vec![ROOT, start, attr, "entity.other.attribute-name.html"]
            ),
            (
                "=",
                vec![ROOT, start, attr, "punctuation.separator.key-value.html"]
            ),
            (
                "\"",
                vec![
                    ROOT,
                    start,
                    attr,
                    value,
                    "punctuation.definition.string.begin.html"
                ]
            ),
            ("ok", vec![ROOT, start, attr, value]),
            (
                "\"",
                vec![
                    ROOT,
                    start,
                    attr,
                    value,
                    "punctuation.definition.string.end.html"
                ]
            ),
            (">", vec![ROOT, start, close]),
            ("Hi", vec![ROOT]),
            ("</", vec![ROOT, end, open]),
            ("p", vec![ROOT, end, tag]),
            (">", vec![ROOT, end, close]),
        ]
    );
}

#[test]
fn directives_keep_namespace_and_injection_roles() {
    let text = "@using App.Pages\r\n@inject IClock Clock";
    assert_eq!(
        captures(Razor, text),
        [
            ("@", "constant.macro"),
            ("using", "constant.macro"),
            ("App", "variable"),
            (".", "punctuation.delimiter"),
            ("Pages", "variable"),
            ("@", "constant.macro"),
            ("inject", "constant.macro"),
            ("IClock", "variable"),
            ("IClock", "type"),
            ("Clock", "variable"),
        ]
    );
    let d = "meta.directive";
    let ns = "entity.name.type.namespace.cs";
    assert_eq!(
        stacks(Razor, text),
        [
            ("@", vec![ROOT, d, TRANSITION]),
            ("using", vec![ROOT, d, "keyword.other.using.cs"]),
            (" ", vec![ROOT, d]),
            ("App", vec![ROOT, d, ns]),
            (".", vec![ROOT, d]),
            ("Pages", vec![ROOT, d, ns]),
            ("@", vec![ROOT, d, TRANSITION]),
            (
                "inject",
                vec![ROOT, d, "keyword.control.razor.directive.inject"]
            ),
            (" ", vec![ROOT, d]),
            ("IClock", vec![ROOT, d, "entity.name.type.cs"]),
            (" ", vec![ROOT, d]),
            ("Clock", vec![ROOT, d, "entity.name.variable.property.cs"]),
        ]
    );
}

#[test]
fn component_attributes_and_quoted_csharp_arguments_stay_nested() {
    let source = r#"<button @onclick="Notify" title="@Format(")")">@Name!</button>"#;
    let tokens = captures(Razor, source);
    assert!(tokens.contains(&("@onclick", "function")));
    assert!(tokens.contains(&("Notify", "variable")));
    assert_eq!(tokens.iter().filter(|t| t.0 == "@").count(), 2);
    let scopes = stacks(Razor, source);
    let start = "meta.tag.structure.button.start.html";
    assert!(scopes.contains(&(
        "@onclick",
        vec![
            ROOT,
            start,
            "meta.attribute.unrecognized.@onclick.html",
            "entity.other.attribute-name.html"
        ]
    )));
    assert!(scopes.contains(&(
        "@",
        vec![
            ROOT,
            start,
            "meta.attribute.title.html",
            "string.quoted.double.html",
            "meta.expression.implicit.cshtml",
            TRANSITION,
        ]
    )));
    assert!(scopes.contains(&("!", vec![ROOT])));
}

#[test]
fn statement_heads_and_continuations_keep_markup_inside_their_own_blocks() {
    let source = "@if (ok) { <b>@name</b> } else { <i>no</i> }";
    let tokens = captures(Razor, source);
    assert_eq!(
        &tokens[..3],
        [
            ("@", "keyword.conditional"),
            ("if", "keyword.conditional"),
            ("(", "punctuation.bracket"),
        ]
    );
    let scopes = stacks(Razor, source);
    let body = "meta.structure.razor.csharp.codeblock";
    let yes = "meta.statement.if.razor";
    let no = "meta.statement.else.razor";
    assert!(scopes.contains(&("{", vec![ROOT, yes, body, "punctuation.curlybrace.open.cs"])));
    assert!(scopes.contains(&(
        "@",
        vec![
            ROOT,
            yes,
            body,
            "meta.expression.implicit.cshtml",
            TRANSITION
        ]
    )));
    assert!(scopes.contains(&(
        "else",
        vec![ROOT, no, "keyword.control.conditional.else.cs"]
    )));
    assert!(scopes.contains(&("i", vec![ROOT, no, body, "entity.name.tag.html"])));
}

#[test]
fn nested_async_statements_and_inline_templates_resume_in_code() {
    let source = "@if (ok) { @await foreach (var x in xs) { <b>@x</b> } }";
    let scopes = stacks(Razor, source);
    let outer = "meta.statement.if.razor";
    let body = "meta.structure.razor.csharp.codeblock";
    let each = "meta.statement.foreach.razor";
    assert!(scopes.contains(&(
        "await ",
        vec![ROOT, outer, body, each, "keyword.other.await.cs"]
    )));
    assert!(scopes.contains(&(
        "b",
        vec![ROOT, outer, body, each, body, "entity.name.tag.html"]
    )));
    assert!(captures(Razor, source).contains(&("foreach", "keyword.repeat")));
    let template = "@{ var render = @<p>@item</p>; }";
    let scopes = stacks(Razor, template);
    let code = "meta.structure.razor.codeblock";
    assert!(scopes.contains(&("@", vec![ROOT, code, "source.cs", TRANSITION])));
    assert!(scopes.contains(&(
        "@",
        vec![
            ROOT,
            code,
            "source.cs",
            "meta.expression.implicit.cshtml",
            TRANSITION
        ]
    )));
}

#[test]
fn csharp_fragments_keep_their_local_ranges_inside_the_host() {
    let text = r#"👋@{ var x = $"name: {user.Name}"; }<p>@Model.Format(42)</p>@(x.Length)"#;
    let tokens = captures(Razor, text);
    assert!(tokens.contains(&(r#"$"name: {user.Name}""#, "string")));
    assert!(tokens.windows(3).any(|parts| parts
        == [
            ("Format", "variable"),
            ("Format", "property"),
            ("Format", "function")
        ]));
    let scopes = stacks(Razor, text);
    assert!(scopes.contains(&(
        "Name",
        vec![
            ROOT,
            "meta.structure.razor.codeblock",
            "source.cs",
            "string.quoted.double.cs",
            "meta.embedded.interpolation.cs",
            "variable.other.object.property.cs"
        ]
    )));
    assert!(scopes.contains(&(
        "42",
        vec![
            ROOT,
            "meta.expression.implicit.cshtml",
            "source.cs",
            "razor.test.balanced.parenthesis",
            "constant.numeric.decimal.cs"
        ]
    )));
    assert!(scopes.contains(&(
        "Length",
        vec![
            ROOT,
            "meta.expression.explicit.cshtml",
            "variable.other.object.property.cs"
        ]
    )));
}

#[test]
fn implicit_calls_and_indexers_wrap_only_the_outer_argument_lists() {
    let source = r#"@items?[Find("]")].Render(Next(1)).Text @(Other(2))"#;
    let scopes = stacks(Razor, source);
    let args = "razor.test.balanced.parenthesis";
    let index = "razor.test.balanced.brackets";
    let implicit = "meta.expression.implicit.cshtml";
    assert!(scopes.contains(&(
        "]",
        vec![
            ROOT,
            implicit,
            "source.cs",
            index,
            "string.quoted.double.cs"
        ]
    )));
    assert!(scopes.contains(&(
        "1",
        vec![
            ROOT,
            implicit,
            "source.cs",
            args,
            "constant.numeric.decimal.cs"
        ]
    )));
    assert!(scopes.contains(&(
        "Text",
        vec![
            ROOT,
            implicit,
            "source.cs",
            "variable.other.object.property.cs"
        ]
    )));
    assert!(scopes.contains(&(
        "2",
        vec![
            ROOT,
            "meta.expression.explicit.cshtml",
            "constant.numeric.decimal.cs"
        ]
    )));
    super::check_prefixes(Razor, source);
}

#[test]
fn script_and_style_text_cannot_end_a_section_or_open_spurious_tags() {
    let source = r#"@section Scripts { <script>if (x<y) { log("<p>"); }</script><style>b { color: red; }</style> }<p>ok</p>"#;
    let tokens = captures(Razor, source);
    assert_eq!(
        tokens
            .iter()
            .filter(|t| t.1 == "tag")
            .map(|t| t.0)
            .collect::<Vec<_>>(),
        // Zed also captures CSS type selectors as tags.
        ["script", "script", "style", "b", "style", "p", "p"]
    );
    let scopes = stacks(Razor, source);
    let section = "meta.directive.block";
    let block = "meta.structure.razor.directive.markblock";
    let embedded = "meta.embedded.block.html";
    assert!(scopes.contains(&(
        "color",
        vec![
            ROOT,
            section,
            block,
            embedded,
            "source.css",
            "meta.property-list.css",
            "meta.property-name.css",
            "support.type.property-name.css"
        ]
    )));
    assert!(scopes.contains(&(
        "p",
        vec![
            ROOT,
            "meta.tag.structure.p.start.html",
            "entity.name.tag.html"
        ]
    )));
}

#[test]
fn style_blocks_resume_after_razor_expressions() {
    let text = "<style>.徽章 { color: @Model.Color; margin: 2px; }</style>";
    let tokens = captures(Razor, text);
    assert!(tokens.contains(&("徽章", "selector.class")));
    assert!(tokens.contains(&("Color", "property")));
    assert!(tokens.contains(&("px", "type.unit")));
    let scopes = stacks(Razor, text);
    let embedded = "meta.embedded.block.html";
    let list = "meta.property-list.css";
    assert!(scopes.contains(&(
        "Color",
        vec![
            ROOT,
            embedded,
            "source.css",
            list,
            "meta.property-value.css",
            "meta.expression.implicit.cshtml",
            "source.cs",
            "variable.other.object.property.cs"
        ]
    )));
    assert!(scopes.contains(&(
        "px",
        vec![
            ROOT,
            embedded,
            "source.css",
            list,
            "meta.property-value.css",
            "constant.numeric.css",
            "keyword.other.unit.px.css"
        ]
    )));
    for (at, _) in text.char_indices() {
        stacks(Razor, &text[..at]);
    }
}

#[test]
fn css_values_continue_past_implicit_and_explicit_expressions() {
    let source = "<style>p { border: @Model.Width solid red; width: calc(@(gap) + 2px); }</style>";
    let tokens = captures(Razor, source);
    assert!(tokens.contains(&("solid", "constant.builtin")));
    assert!(tokens.contains(&("red", "constant.builtin")));
    let runs = stacks(Razor, source);
    let value = "meta.property-value.css";
    assert!(runs.iter().any(|(text, scopes)| *text == "solid"
        && scopes.ends_with(&[value, "support.constant.property-value.css"])));
    assert!(runs.iter().any(|(text, scopes)| *text == "px"
        && scopes.ends_with(&[
            value,
            "meta.function.calc.css",
            "constant.numeric.css",
            "keyword.other.unit.px.css"
        ])));
    super::check_prefixes(Razor, source);
}

#[test]
fn helper_arguments_keep_their_zed_boundaries_and_whole_textmate_string() {
    let source = "@addTagHelper *, App.Views";
    assert_eq!(
        captures(Razor, source),
        [
            ("@", "constant.macro"),
            ("addTagHelper", "constant.macro"),
            ("*", "character.special"),
            (",", "punctuation.delimiter"),
            ("App", "variable"),
            (".", "punctuation.delimiter"),
            ("Views", "variable"),
        ]
    );
    assert!(stacks(Razor, source).contains(&(
        "*, App.Views",
        vec![ROOT, "meta.directive", "string.quoted.double.cs"]
    )));
}

#[test]
fn delimiters_in_literals_and_comments_do_not_end_code_regions() {
    for source in [
        r#"@(Build(")", list[0]) /* ) */)<em>ok</em>"#,
        r#"@($"value: {Render(")")}!")<em>ok</em>"#,
        r#"@code { string s = @"a""}b"; }<em>ok</em>"#,
        r#"@functions { string s = """ } """; }<em>ok</em>"#,
        "@{ // }\r\n var x = '{'; <p>@x</p> }<em>ok</em>",
        "@section Links { @foreach (var x in xs) { <a>@x</a> } }<em>ok</em>",
        "@using (s) { @:Hi @s\r\n }<em>ok</em>",
    ] {
        let scopes = stacks(Razor, source);
        assert!(
            scopes.contains(&(
                "em",
                vec![
                    ROOT,
                    "meta.tag.inline.em.start.html",
                    "entity.name.tag.html"
                ]
            )),
            "{source}"
        );
        assert!(captures(Razor, source).contains(&("em", "tag")), "{source}");
    }
}

#[test]
fn truncation_closes_all_layers_on_utf8_boundaries() {
    let source =
        "@section S {\r\n@if (ok) { <p title=\"@(f(\"中😀\"))\">@x?[1]?.Name</p> } @*a*@ }";
    for end in source
        .char_indices()
        .map(|(at, _)| at)
        .chain([source.len()])
    {
        let prefix = &source[..end];
        let _ = captures(Razor, prefix);
        let mut text = String::new();
        for (word, names) in stacks(Razor, prefix) {
            assert_eq!(names.first(), Some(&ROOT));
            text.push_str(word);
        }
        assert_eq!(text, prefix.replace(['\r', '\n'], ""));
    }
}

#[test]
fn directive_members_and_local_variables_use_different_csharp_contexts() {
    for directive in ["code", "functions"] {
        let source =
            format!("@{directive} {{ public int Delay {{ get; set; }} }}\n@{{ var get = 1; }}");
        let names = captures(Razor, &source);
        assert!(names.contains(&("get", "keyword")));
        assert!(names.contains(&("set", "keyword")));
        assert!(names.contains(&("get", "variable")));
        let tokens = stacks(Razor, &source);
        for (word, role) in [
            ("Delay", "entity.name.variable.property.cs"),
            ("get", "storage.type.accessor.get.cs"),
            ("set", "storage.type.accessor.set.cs"),
            ("get", "entity.name.variable.local.cs"),
        ] {
            assert!(
                tokens
                    .iter()
                    .any(|(text, scopes)| *text == word && scopes.last() == Some(&role))
            );
        }
        super::check_prefixes(Razor, &source);
    }
}

#[test]
fn section_scripts_resume_after_a_razor_expression() {
    let source =
        r#"@section Scripts { <script>console.info(@Model.Delay); window.print();</script> }"#;
    let tm = stacks(Razor, source);
    for name in ["info", "print"] {
        assert!(tm.iter().any(|(word, path)| *word == name
            && path.ends_with(&[
                "source.js",
                "meta.function-call.js",
                "entity.name.function.js"
            ])));
        assert!(captures(Razor, source).contains(&(name, "function.method")));
    }
    assert!(
        tm.iter()
            .any(|(word, path)| *word == "Delay" && path.contains(&"source.cs"))
    );
    super::check_prefixes(Razor, source);
}

#[test]
fn bound_attribute_values_keep_csharp_inside_the_html_quotes() {
    let source = r#"<button @key="row.Id" @onclick="() => Pick(2)" title="row.Id" @bind:event="onchange" />"#;
    let tokens = captures(Razor, source);
    assert!(tokens.contains(&("row", "variable")));
    assert!(tokens.contains(&("Id", "property")));
    assert!(tokens.contains(&("Pick", "function")));
    assert!(tokens.contains(&("2", "number")));
    assert!(tokens.contains(&("row.Id", "string")));
    assert!(tokens.contains(&("onchange", "string")));
    let scopes = stacks(Razor, source);
    assert!(scopes.contains(&(
        "Id",
        vec![
            ROOT,
            "meta.tag.structure.button.start.html",
            "meta.attribute.unrecognized.@key.html",
            "string.quoted.double.html",
            "source.cs",
            "variable.other.object.property.cs"
        ]
    )));
    assert!(scopes.iter().any(|(text, scopes)| *text == "Pick"
        && scopes.ends_with(&["source.cs", "entity.name.function.cs"])));
}
