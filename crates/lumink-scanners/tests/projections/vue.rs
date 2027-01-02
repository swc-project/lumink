use super::{captures, stacks};
use lumink_scanners::{vue::Vue, wxml::Wxml};

#[test]
fn components_bindings_and_interpolation_have_nested_captures() {
    let source = r#"<Card :id="n">{{ n }}</Card>"#;
    assert_eq!(
        captures(Vue, source),
        [
            (r#"<Card :id="n">"#, "tag"),
            ("<", "punctuation.bracket"),
            ("Card", "tag"),
            ("Card", "tag.component.type.constructor"),
            (r#":id="n""#, "property"),
            (":", "punctuation.delimiter"),
            ("id", "attribute"),
            ("=", "punctuation.delimiter"),
            (r#""n""#, "string"),
            ("n", "variable"),
            (">", "punctuation.bracket"),
            ("{{ n }}", "punctuation.special"),
            (" n ", "embedded"),
            ("n", "variable"),
            ("</Card>", "tag"),
            ("</", "punctuation.bracket"),
            ("Card", "tag"),
            ("Card", "tag.component.type.constructor"),
            (">", "punctuation.bracket"),
        ]
    );
}

#[test]
fn vue_template_content_keeps_html_and_typescript_scopes() {
    let root = "text.html.vue";
    let body = "text.html.derivative";
    let tag = "meta.tag.structure.div.start.html";
    let end = "meta.tag.structure.div.end.html";
    let control = "meta.attribute.directive.control.vue";
    let interpolation = "expression.embedded.vue";
    let code = "source.ts.embedded.html.vue";
    let variable = "variable.other.readwrite.ts";
    let open = "punctuation.definition.tag.begin.html.vue";
    let close = "punctuation.definition.tag.end.html.vue";
    let template = "entity.name.tag.template.html.vue";
    let source = r#"<template><div v-if="ok">{{msg}}</div></template>"#;
    assert_eq!(
        stacks(Vue, source),
        [
            ("<", vec![root, open]),
            ("template", vec![root, template]),
            (">", vec![root, "meta.tag-stuff", close]),
            (
                "<",
                vec![root, body, tag, "punctuation.definition.tag.begin.html"]
            ),
            ("div", vec![root, body, tag, "entity.name.tag.html"]),
            (" ", vec![root, body, tag]),
            (
                "v-if",
                vec![root, body, tag, control, "keyword.control.conditional.vue"]
            ),
            (
                "=",
                vec![
                    root,
                    body,
                    tag,
                    control,
                    "punctuation.separator.key-value.html.vue"
                ]
            ),
            (
                "\"",
                vec![
                    root,
                    body,
                    tag,
                    control,
                    "punctuation.definition.string.begin.html.vue"
                ]
            ),
            ("ok", vec![root, body, tag, control, code, variable]),
            (
                "\"",
                vec![
                    root,
                    body,
                    tag,
                    control,
                    "punctuation.definition.string.end.html.vue"
                ]
            ),
            (
                ">",
                vec![root, body, tag, "punctuation.definition.tag.end.html"]
            ),
            (
                "{{",
                vec![
                    root,
                    body,
                    interpolation,
                    "punctuation.definition.interpolation.begin.html.vue"
                ]
            ),
            ("msg", vec![root, body, interpolation, code, variable]),
            (
                "}}",
                vec![
                    root,
                    body,
                    interpolation,
                    "punctuation.definition.interpolation.end.html.vue"
                ]
            ),
            (
                "</",
                vec![root, body, end, "punctuation.definition.tag.begin.html"]
            ),
            ("div", vec![root, body, end, "entity.name.tag.html"]),
            (
                ">",
                vec![root, body, end, "punctuation.definition.tag.end.html"]
            ),
            ("</", vec![root, open]),
            ("template", vec![root, template]),
            (">", vec![root, close]),
        ]
    );
}

#[test]
fn vue_splits_dynamic_arguments_modifiers_and_event_shorthand() {
    let source = r#"<Card v-bind:[columns[i]].prop="row" @update:model-value.stop="save" #item="{ user }" v-else />"#;
    let output = captures(Vue, source);
    let properties: Vec<_> = output
        .iter()
        .filter_map(|&(text, kind)| (kind == "property").then_some(text))
        .collect();
    assert_eq!(
        properties,
        [
            r#"v-bind:[columns[i]].prop="row""#,
            r#"@update:model-value.stop="save""#,
            r##"#item="{ user }""##,
            "v-else",
        ]
    );
    assert!(output.contains(&("update:model-value", "attribute")));
    assert!(output.contains(&("i", "variable")));
    assert!(output.contains(&("item", "attribute")));
    let paths = stacks(Vue, source);
    for (token, scope) in [
        ("v-bind", "entity.other.attribute-name.html.vue"),
        ("i", "variable.other.readwrite.ts"),
        ("prop", "entity.other.attribute-name.html.vue"),
        ("@", "punctuation.attribute-shorthand.event.html.vue"),
        ("stop", "entity.other.attribute-name.html.vue"),
        ("#", "punctuation.attribute-shorthand.slot.html.vue"),
        ("v-else", "keyword.control.conditional.vue"),
    ] {
        assert!(
            paths
                .iter()
                .any(|(s, p)| *s == token && p.last() == Some(&scope)),
            "{token} {paths:#?}"
        );
    }
}

#[test]
fn wxml_directives_and_js_injections_are_distinct() {
    let source = r#"<view wx:if="{{ok}}" bind:tap="go"/>"#;
    assert_eq!(
        captures(Wxml, source),
        [
            ("<", "punctuation.bracket"),
            ("view", "tag"),
            ("wx:if", "property"),
            ("wx:if", "emphasis.strong"),
            ("=", "operator"),
            (r#""{{ok}}""#, "string"),
            ("\"", "punctuation.delimiter"),
            ("{{ok}}", "punctuation.special"),
            ("ok", "embedded"),
            ("ok", "variable"),
            ("\"", "punctuation.delimiter"),
            ("bind:tap", "property"),
            ("bind:tap", "emphasis.strong"),
            ("=", "operator"),
            (r#""go""#, "string"),
            ("\"", "punctuation.delimiter"),
            ("\"", "punctuation.delimiter"),
            ("/>", "punctuation.bracket"),
        ]
    );
    let root = "text.html.wxml";
    let tag = "meta.tag.other.html";
    let quote = "string.quoted.double.html";
    let binding = "expression.embedded.wxml";
    let braces = "support.constant.handlebars.wxml";
    let attr = "entity.other.attribute-name.html";
    let directive = "meta.directive.wxml";
    let handler = "source.directive.wxml";
    assert_eq!(
        stacks(Wxml, source),
        [
            (
                "<",
                vec![root, tag, "punctuation.definition.tag.begin.html"]
            ),
            ("view", vec![root, tag, "entity.name.tag.other.html"]),
            (" ", vec![root, tag]),
            ("wx:if", vec![root, tag, attr]),
            ("=", vec![root, tag]),
            (
                "\"",
                vec![root, tag, quote, "punctuation.definition.string.begin.html"]
            ),
            ("{{", vec![root, tag, quote, binding, braces]),
            (
                "ok",
                vec![
                    root,
                    tag,
                    quote,
                    binding,
                    "markup.blob",
                    "markup.heading",
                    "variable.other.readwrite.js"
                ]
            ),
            ("}}", vec![root, tag, quote, binding, braces]),
            (
                "\"",
                vec![root, tag, quote, "punctuation.definition.string.end.html"]
            ),
            (" ", vec![root, tag]),
            ("bind:tap", vec![root, tag, directive, attr]),
            (
                "=",
                vec![root, tag, directive, "punctuation.separator.key-value.html"]
            ),
            (
                "\"",
                vec![root, tag, directive, handler, "string.quoted.start.html"]
            ),
            (
                "go",
                vec![root, tag, directive, handler, "support.function.wxml"]
            ),
            (
                "\"",
                vec![root, tag, directive, handler, "string.quoted.end.html"]
            ),
            ("/>", vec![root, tag, "punctuation.definition.tag.end.html"]),
        ]
    );
}

#[test]
fn ordinary_vue_attributes_stay_literal_while_wxml_values_interpolate() {
    let source = r#"<view class="欢迎 {{user}}-{{index}}" data-name="n" capture-catch:tap="choose" model:value="{{name}}" />"#;
    let vue = captures(Vue, source);
    assert!(vue.contains(&(r#"class="欢迎 {{user}}-{{index}}""#, "attribute")));
    assert!(
        !vue.iter()
            .any(|(_, kind)| *kind == "variable" || *kind == "keyword")
    );
    let wxml = captures(Wxml, source);
    for word in ["data-name", "capture-catch:tap", "model:value"] {
        assert!(wxml.contains(&(word, "emphasis.strong")));
    }
    for word in ["user", "index", "name"] {
        assert!(wxml.contains(&(word, "variable")));
    }
}

#[test]
fn braces_in_literals_and_verbatim_sections_do_not_end_bindings() {
    let source = r#"<template><div v-pre><div>{{a}}</div><x :value="b"/></div>{{ { x: '}}' } }}<!-- {{c}} --></template>"#;
    let output = captures(Vue, source);
    assert!(output.contains(&("{{ { x: '}}' } }}", "punctuation.special")));
    for word in ["a", "b", "c"] {
        assert!(!output.contains(&(word, "variable")));
    }
    let captures = captures(
        Wxml,
        r#"<view class="x {{invalid" wx:if="{{ready}}">{{text}}</view>"#,
    );
    assert!(captures.contains(&("{{invalid", "punctuation.special")));
    assert!(captures.contains(&("{{ready}}", "punctuation.special")));
    assert!(captures.contains(&("{{text}}", "punctuation.special")));
}

#[test]
fn wxs_bodies_and_vue_sfc_sections_reuse_the_embedded_scanners() {
    let script = r#"<wxs module="fmt">var a = x < y && "{{raw}}";</wxs><view>{{name}}</view>"#;
    let wx = captures(Wxml, script);
    assert!(wx.contains(&("wxs", "keyword")));
    assert!(wx.contains(&(r#"var a = x < y && "{{raw}}";"#, "embedded")));
    assert!(!wx.contains(&("{{raw}}", "punctuation.special")));
    assert!(wx.contains(&("{{name}}", "punctuation.special")));
    let sfc = r#"<template><template #name><b>{{x}}</b></template></template><script lang="ts" setup>const count = 1</script><style scoped>.app { color: red }</style>"#;
    let output = stacks(Vue, sfc);
    for (word, scope) in [
        ("x", "text.html.derivative"),
        ("count", "source.ts"),
        ("color", "source.css"),
    ] {
        let path = &output.iter().find(|(s, _)| *s == word).unwrap().1;
        assert!(path.contains(&scope), "{word}: {path:?}");
        assert_eq!(path.contains(&"text.html.derivative"), word == "x");
    }
}

#[test]
fn every_unicode_prefix_balances_the_host_and_expression_layers() {
    super::check_prefixes(
        Vue,
        "<template>\r\n<Alert v-bind:[名字].prop=\"'🧩'\" @click.stop='save(名)'>{{ 名 }}</Alert></template>",
    );
    super::check_prefixes(
        Wxml,
        "<wxs module='示'>var x = a < b</wxs><block wx:if='{{a}}'><view bindtap=\"确认\">{{ 名 }}</view></block>",
    );
}
#[test]
fn an_unclosed_template_expression_cannot_steal_the_next_section() {
    let source = "<template>{{oops</template>\r\n<script>let count = 1</script>";
    let output = captures(Vue, source);
    assert!(output.contains(&("{{oops", "punctuation.special")));
    assert!(output.contains(&("</template>", "tag")));
    assert!(output.contains(&("let count = 1", "embedded")));
    let source = r#"<p>{{ '</p>' }}</p><p>{{name}}</p>"#;
    assert!(captures(Vue, source).contains(&("{{ '</p>' }}", "punctuation.special")));
}

#[test]
fn wxml_id_and_event_values_keep_separate_scopes() {
    let source = r#"<button id="ok" mut-bind:tap="go" catchtouchmove="block"></button>"#;
    let output = stacks(Wxml, source);
    let path = |value| {
        output
            .iter()
            .find(|(s, _)| *s == value)
            .unwrap()
            .1
            .last()
            .copied()
            .unwrap()
    };
    assert_eq!(path("id"), "entity.other.attribute-name.id.html");
    assert_eq!(path("ok"), "meta.toc-list.id.html");
    assert_eq!(path("go"), "support.function.wxml");
    assert_eq!(path("block"), "support.function.wxml");
}

#[test]
fn binding_objects_keep_literal_and_computed_keys_around_their_children() {
    let source =
        r#"<x :data="{ 'a,b': { [pick(i,j)]: value }, 0: n, direct: { 名 /*key*/ : ok } }"/>"#;
    let tokens = captures(Vue, source);
    assert!(tokens.contains(&("名", "property")));
    assert!(
        tokens
            .windows(2)
            .any(|pair| pair == [("direct", "property"), (":", "punctuation.delimiter")])
    );
    assert!(tokens.contains(&("i", "variable")));
    assert!(tokens.contains(&("'a,b'", "string")));
    let runs = stacks(Vue, source);
    let path = |word| &runs.iter().find(|(text, _)| *text == word).unwrap().1;
    let literal = "meta.objectliteral.ts";
    let member = "meta.object.member.ts";
    let key = "meta.object-literal.key.ts";
    assert!(path("direct").ends_with(&[literal, member, key]));
    assert!(path("/*key*/").ends_with(&[
        literal,
        member,
        literal,
        member,
        key,
        "comment.block.ts"
    ]));
    assert!(path("a,b").ends_with(&[literal, member, key, "string.quoted.single.ts"]));
    assert!(path("i").ends_with(&[
        literal,
        member,
        literal,
        member,
        key,
        "meta.array.literal.ts",
        "variable.other.readwrite.ts"
    ]));
    assert!(path("value").ends_with(&[
        literal,
        member,
        literal,
        member,
        "variable.other.readwrite.ts"
    ]));
    assert!(path("0").ends_with(&[literal, member, key, "constant.numeric.decimal.ts"]));
    super::check_prefixes(Vue, source);
}

#[test]
fn arrow_bodies_and_ternary_branches_have_distinct_braces() {
    let source = r#"<x @click="() => { label: run() }" :class="ready ? {on: true} : fallback"/>"#;
    let tokens = captures(Vue, source);
    assert!(tokens.contains(&("on", "property")));
    assert!(!tokens.contains(&("label", "property")));
    let runs = stacks(Vue, source);
    for (text, scopes) in runs {
        if matches!(text, "label" | "run" | "fallback") {
            assert!(!scopes.contains(&"meta.objectliteral.ts"));
        }
    }
}

#[test]
fn deep_objects_resume_at_the_outer_member() {
    let source = format!(
        r#"<x :data="{{a: {}0{}, after: next}}"/>"#,
        "{v:".repeat(512),
        "}".repeat(512),
    );
    let tokens = captures(Vue, &source);
    assert!(tokens.contains(&("after", "property")));
    let runs = stacks(Vue, &source);
    let path = &runs.iter().find(|(text, _)| *text == "next").unwrap().1;
    assert!(path.ends_with(&[
        "source.ts.embedded.html.vue",
        "meta.objectliteral.ts",
        "meta.object.member.ts",
        "variable.other.readwrite.ts",
    ]));
}

#[test]
fn wxml_literal_text_stops_at_markup_entities_and_bindings() {
    let source = "<wxs module='x' src='x.wxs'/><view id='a' class='b'>\r\n 你好 {{name}}:{{count}} &amp; 结束 <!-- hidden --></view> tail";
    let output = captures(Wxml, source);
    for word in ["module", "src", "class", "id"] {
        assert!(output.contains(&(word, "property")));
    }
    for word in ["module", "src"] {
        assert!(output.contains(&(word, "property.special")));
    }
    assert_eq!(
        output
            .iter()
            .filter_map(|&(s, k)| (k == "text.literal").then_some(s))
            .collect::<Vec<_>>(),
        ["你好", ":", "结束", "tail"]
    );
}

#[test]
fn wxs_declarations_nest_without_consuming_template_text_or_object_members() {
    let source = r#"<wxs module="fmt">
  function outer(a, b) { function inner(x) { return "}"; } return inner(a); }
module.exports.format = outer; obj.module.exports = other;
</wxs><view>结束</view>"#;
    let root = "text.html.wxml";
    let fun = "meta.function.js";
    let block = "meta.block.js";
    let params = "meta.parameters.js";
    let module = "support.type.object.module.js";
    let paths = stacks(Wxml, source);
    assert!(paths.contains(&(
        "outer",
        vec![
            root,
            fun,
            "meta.definition.function.js",
            "entity.name.function.js"
        ]
    )));
    assert!(paths.contains(&(
        ",",
        vec![root, fun, params, "punctuation.separator.parameter.js"]
    )));
    assert!(paths.contains(&(
        "x",
        vec![root, fun, block, fun, params, "variable.parameter.js"]
    )));
    assert!(paths.contains(&("return", vec![root, fun, block, "keyword.control.flow.js"])));
    assert!(paths.contains(&("module", vec![root, module])));
    assert!(paths.contains(&("exports", vec![root, module])));
    assert!(paths.contains(&("exports", vec![root, "variable.other.property.js"])));
    assert!(paths.contains(&("结束", vec![root])));
    let zed = captures(Wxml, source);
    assert!(
        zed.iter()
            .any(|&(s, k)| k == "embedded" && s.starts_with("function outer"))
    );
    assert_eq!(zed.iter().filter(|(_, k)| *k == "text.literal").count(), 1);
    super::check_prefixes(Wxml, source);
}

#[test]
fn broken_wxs_headers_release_the_next_expression() {
    for source in [
        "<wxs>function obj.run()</wxs>",
        "<wxs>function obj?.run()</wxs>",
        "<wxs>function f(arg.member())</wxs>",
        "<wxs>function f(arg?.member())</wxs>",
        "<wxs>function f(x, /* missing */ </wxs><view/>",
    ] {
        super::check_prefixes(Wxml, source);
    }
}

#[test]
fn embedded_typescript_keeps_declarations_and_call_sites_distinct() {
    let source = r#"<script setup lang="ts">
interface Reading { value: number; label: string }
function convert(value: number) { return value + 1 }
const point: Reading = { value: convert(2), label: fmt`x` }
const props = defineProps<Reading>()
const data = load<{ values: string[]; max?: number }>()
const ok = a < b && c > d
</script>"#;
    let zed = captures(Vue, source);
    for item in [
        ("value", "property"),
        ("value", "variable.parameter"),
        ("fmt", "function"),
        ("defineProps", "function"),
        ("<", "operator"),
    ] {
        assert!(zed.contains(&item), "{item:?}");
    }
    let tokens = stacks(Vue, source);
    for (name, suffix) in [
        (
            "Reading",
            &["meta.interface.ts", "entity.name.type.interface.ts"][..],
        ),
        (
            "value",
            &[
                "meta.field.declaration.ts",
                "meta.definition.property.ts",
                "variable.object.property.ts",
            ],
        ),
        (
            "convert",
            &[
                "meta.function.ts",
                "meta.definition.function.ts",
                "entity.name.function.ts",
            ],
        ),
        (
            "convert",
            &["meta.function-call.ts", "entity.name.function.ts"],
        ),
        ("value", &["meta.parameters.ts", "variable.parameter.ts"]),
        (
            "Reading",
            &["meta.type.annotation.ts", "entity.name.type.ts"],
        ),
        (
            "Reading",
            &["meta.type.parameters.ts", "entity.name.type.ts"],
        ),
        (
            "max",
            &[
                "meta.object.type.ts",
                "meta.field.declaration.ts",
                "meta.definition.property.ts",
                "variable.object.property.ts",
            ],
        ),
        (
            "?",
            &["meta.field.declaration.ts", "keyword.operator.optional.ts"],
        ),
        ("fmt", &["entity.name.function.tagged-template.ts"]),
        (
            "value",
            &["meta.object.member.ts", "meta.object-literal.key.ts"],
        ),
        (
            "ok",
            &["meta.definition.variable.ts", "variable.other.constant.ts"],
        ),
    ] {
        assert!(
            tokens
                .iter()
                .any(|(word, stack)| *word == name && stack.ends_with(suffix)),
            "{name} {suffix:?}"
        );
    }
    super::check_prefixes(Vue, source);
}

#[test]
fn nested_calls_and_casts_keep_the_same_bindings_with_or_without_arrow_text() {
    for prefix in ["", "/* => */ ", "const hint = '=>'; "] {
        let src = format!(
            "<script lang='ts'>{prefix}const let名 = wrap((source), other), next = let名 as Reading\r\nready(next)</script>"
        );
        let zed = captures(Vue, &src);
        assert_eq!(
            zed.iter()
                .filter(|&&item| item == ("let名", "variable"))
                .count(),
            2
        );
        let tm = stacks(Vue, &src);
        let definitions: Vec<_> = tm
            .iter()
            .filter(|(_, stack)| stack.contains(&"meta.definition.variable.ts"))
            .map(|(word, _)| *word)
            .collect();
        assert!(definitions.ends_with(&["let名", "next"]));
        assert!(tm.iter().any(
            |(word, stack)| *word == "Reading" && stack.last() == Some(&"entity.name.type.ts")
        ));
        assert!(
            tm.iter()
                .any(|(word, stack)| *word == "ready" && !stack.contains(&"meta.var.expr.ts"))
        );
        super::check_prefixes(Vue, &src);
    }
}

#[test]
fn wxs_member_assignments_keep_grouped_and_single_arrow_parameters() {
    let src = "<wxs>obj.const \t= (x, y) => x + y; obj.next = value\t=> value;</wxs>";
    let zed = captures(Wxml, src);
    assert!(zed.contains(&("const", "property")));
    let tm = stacks(Wxml, src);
    let names = |scope| {
        tm.iter()
            .filter(|(_, stack)| stack.last() == Some(&scope))
            .map(|(word, _)| *word)
            .collect::<Vec<_>>()
    };
    assert_eq!(names("entity.name.function.js"), ["const", "next"]);
    assert_eq!(names("variable.parameter.js"), ["x", "y", "value"]);
    super::check_prefixes(Wxml, src);
}

#[test]
fn incomplete_bindings_preserve_comparison_and_arrow_operators() {
    for (op, scope) in [
        ("==", "keyword.operator.comparison.ts"),
        ("===", "keyword.operator.comparison.ts"),
        ("=>", "storage.type.function.arrow.ts"),
    ] {
        let src =
            format!(r#"<script lang="ts">const x {op} y; const ok: boolean = true;</script>"#);
        assert!(captures(Vue, &src).contains(&(op, "operator")));
        let tm = stacks(Vue, &src);
        assert!(
            tm.iter()
                .any(|(text, scopes)| *text == op && scopes.last() == Some(&scope))
        );
        assert!(tm.iter().any(|(text, scopes)| *text == "ok"
            && scopes.ends_with(&["meta.definition.variable.ts", "variable.other.constant.ts"])));
    }
}

#[test]
fn typed_parameters_resume_after_a_nested_default_value() {
    let src = r#"<script lang="ts">function 取(値: Amount, y: number = call(a,b), z?: string) { return 値; }</script>"#;
    let zed = captures(Vue, src);
    assert!(zed.contains(&("取", "function")));
    for word in ["値", "y", "z"] {
        assert!(zed.contains(&(word, "variable.parameter")));
    }
    let tm = stacks(Vue, src);
    let commas: Vec<_> = tm
        .iter()
        .filter(|(text, _)| *text == ",")
        .map(|(_, scopes)| *scopes.last().unwrap())
        .collect();
    assert_eq!(
        commas,
        [
            "punctuation.separator.parameter.ts",
            "punctuation.separator.comma.ts",
            "punctuation.separator.parameter.ts",
        ]
    );
    assert!(tm.iter().any(|(text, scopes)| *text == "値"
        && scopes.ends_with(&["meta.block.ts", "variable.other.readwrite.ts"])));
    super::check_prefixes(Vue, src);
}

#[test]
fn wxs_anonymous_parameters_end_before_the_function_body() {
    let src =
        r#"<wxs module="m">var f = function(x, $y, z) { return x; }; module.exports = f;</wxs>"#;
    let zed = captures(Wxml, src);
    for word in ["x", "$y", "z"] {
        assert!(zed.contains(&(word, "variable")));
    }
    let tm = stacks(Wxml, src);
    let params: Vec<_> = tm
        .iter()
        .filter(|(_, scopes)| scopes.ends_with(&["meta.parameters.js", "variable.parameter.js"]))
        .map(|(text, _)| *text)
        .collect();
    assert_eq!(params, ["x", "$y", "z"]);
    assert!(tm.iter().any(|(text, scopes)| *text == "exports"
        && scopes.ends_with(&["text.html.wxml", "support.type.object.module.js"])));
    super::check_prefixes(Wxml, src);
}

#[test]
fn wxs_arrow_declarations_share_javascript_scopes_and_preserve_module_exports() {
    let src =
        "<wxs module='loss'>const halve = (size) => size / 2; module.exports = { halve };</wxs>";
    let tm = stacks(Wxml, src);
    for (word, last) in [
        ("halve", "entity.name.function.js"),
        ("size", "variable.parameter.js"),
        ("exports", "support.type.object.module.js"),
    ] {
        assert!(
            tm.iter()
                .any(|(token, scopes)| *token == word && scopes.last() == Some(&last))
        );
    }
    super::check_prefixes(Wxml, src);
}

#[test]
fn arrow_bodies_do_not_overlap_the_space_owned_by_the_outer_arrow() {
    let source = r#"<script lang="ts">const pair = x => y => [x, y]</script>"#;
    let tm = stacks(Vue, source);
    for arg in ["x", "y"] {
        assert!(tm.iter().any(|(word, scopes)| *word == arg
            && scopes.ends_with(&["meta.arrow.ts", "variable.parameter.ts"])));
    }
    assert!(tm.iter().any(|(word, scopes)| *word == "["
        && scopes.ends_with(&["meta.array.literal.ts", "meta.brace.square.ts"])));
    super::check_prefixes(Vue, source);
    super::check_prefixes(Wxml, "<wxs>const fn = x => (y) => [y]</wxs>");
}
