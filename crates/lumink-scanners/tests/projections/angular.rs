use super::{captures, stacks};
use lumink_scanners::angular_html::AngularHtml;

const ROOT: &str = "text.html.derivative";
const BLOCK: &str = "control.block.ng";
const HEAD: &str = "control.block.expression.ng";
const BODY: &str = "control.block.body.ng";
const EXPR: &str = "expression.ng";
const BRACE: &str = "punctuation.definition.block.ts";

#[test]
fn two_way_binding_keeps_the_key_and_expression_layers_distinct() {
    let tag = "meta.tag.structure.input.void.html";
    let binding = "meta.ng-binding.two-way.html";
    let attr = "entity.other.attribute-name.html";
    let key = "entity.other.ng-binding-name.two-way.html";
    let quoted = "string.quoted.html";
    let source = r#"<input [(ngModel)]="user">"#;
    assert_eq!(
        stacks(AngularHtml, source),
        [
            (
                "<",
                vec![ROOT, tag, "punctuation.definition.tag.begin.html"]
            ),
            ("input", vec![ROOT, tag, "entity.name.tag.html"]),
            (" ", vec![ROOT, tag]),
            (
                "[(",
                vec![
                    ROOT,
                    tag,
                    binding,
                    attr,
                    key,
                    "punctuation.definition.ng-binding-name.begin.html"
                ]
            ),
            (
                "ngModel",
                vec![
                    ROOT,
                    tag,
                    binding,
                    attr,
                    key,
                    "entity.other.ng-binding-name.ngModel.html"
                ]
            ),
            (
                ")]",
                vec![
                    ROOT,
                    tag,
                    binding,
                    attr,
                    key,
                    "punctuation.definition.ng-binding-name.end.html"
                ]
            ),
            (
                "=",
                vec![ROOT, tag, binding, "punctuation.separator.key-value.html"]
            ),
            (
                "\"",
                vec![
                    ROOT,
                    tag,
                    binding,
                    quoted,
                    "punctuation.definition.string.begin.html"
                ]
            ),
            (
                "user",
                vec![ROOT, tag, binding, EXPR, "variable.other.readwrite.ts"]
            ),
            (
                "\"",
                vec![
                    ROOT,
                    tag,
                    binding,
                    quoted,
                    "punctuation.definition.string.end.html"
                ]
            ),
            (">", vec![ROOT, tag, "punctuation.definition.tag.end.html"]),
        ]
    );
    assert_eq!(
        captures(AngularHtml, source),
        [
            ("<", "punctuation.bracket"),
            ("input", "tag"),
            ("[(", "property.binding"),
            ("ngModel", "property.binding"),
            (")]", "property.binding"),
            ("=", "operator"),
            ("user", "variable"),
            (">", "punctuation.bracket"),
        ]
    );
}

#[test]
fn expressions_in_attributes_keep_html_and_angular_parents() {
    let source = r#"<div title="Hi {{user}}" [title]="user.name" (click)="send($event)" *ngIf="visible"></div>"#;
    let zed = captures(AngularHtml, source);
    assert!(zed.contains(&(r#"[title]="user.name""#, "property-binding")));
    assert!(zed.contains(&(r#"(click)="send($event)""#, "event-binding")));
    let items = stacks(AngularHtml, source);
    let tag = "meta.tag.structure.div.start.html";
    assert!(items.contains(&(
        "user",
        vec![
            ROOT,
            tag,
            "meta.attribute.title.html",
            "string.quoted.double.html",
            EXPR,
            "variable.other.readwrite.ts"
        ]
    )));
    assert!(items.contains(&(
        "name",
        vec![
            ROOT,
            tag,
            "meta.ng-binding.property.html",
            EXPR,
            "variable.other.property.ts"
        ]
    )));
    assert!(items.contains(&(
        "send",
        vec![
            ROOT,
            tag,
            "meta.ng-binding.event.html",
            EXPR,
            "entity.name.function.ts"
        ]
    )));
    assert!(items.contains(&(
        "visible",
        vec![
            ROOT,
            tag,
            "meta.ng-binding.template.html",
            EXPR,
            "variable.other.readwrite.ts"
        ]
    )));
}

#[test]
fn structural_directive_and_legacy_bindings_do_not_affect_ordinary_attributes() {
    let source = r#"<app-row *ngFor="let row of items; index as i" bind-title='row' on-save="save(i)" bindon-value="value" label="let i">"#;
    let items = captures(AngularHtml, source);
    assert!(items.contains(&("app-row", "type")));
    for key in [
        "*", "ngFor", "bind-", "title", "on-", "save", "bindon-", "value",
    ] {
        assert!(items.contains(&(key, "property.binding")), "{items:?}");
    }
    for keyword in ["let", "of", "as"] {
        assert!(items.contains(&(keyword, "keyword.special")), "{items:?}");
    }
    assert!(items.contains(&("let i", "string")));
}

#[test]
fn interpolation_has_an_outer_capture_and_a_distinct_pipe_name() {
    let source = "{{ x | uppercase }}";
    assert_eq!(
        captures(AngularHtml, source),
        [
            (source, "punctuation.special"),
            ("x", "variable"),
            ("|", "operator"),
            ("uppercase", "function"),
        ]
    );
    assert_eq!(
        stacks(AngularHtml, source),
        [
            ("{{", vec![ROOT, BRACE]),
            (" ", vec![ROOT, EXPR]),
            ("x", vec![ROOT, EXPR, "variable.other.readwrite.ts"]),
            (" ", vec![ROOT, EXPR]),
            ("|", vec![ROOT, EXPR, "keyword.operator.logical.ts"]),
            (" ", vec![ROOT, EXPR]),
            (
                "uppercase",
                vec![ROOT, EXPR, "entity.name.function.pipe.ng"]
            ),
            (" ", vec![ROOT, EXPR]),
            ("}}", vec![ROOT, BRACE]),
        ]
    );
}

#[test]
fn strings_objects_and_boolean_or_do_not_end_or_start_a_pipe() {
    let source = r#"{{ {name: "}}", other: (ok || fallback) } | json }}!"#;
    let items = captures(AngularHtml, source);
    assert_eq!(
        items[0],
        (&source[..source.len() - 1], "punctuation.special")
    );
    assert!(items.contains(&("json", "function")));
    assert!(!items.contains(&("fallback", "function")));
    let items = stacks(AngularHtml, source);
    assert_eq!(items.last().unwrap(), &("!", vec![ROOT]));
}

#[test]
fn block_headers_and_bodies_nest_around_markup() {
    let source = "@for (item of items; track item.id; let i = $index) { @if (item) {<p>{{i}}</p>} } @empty {none} done";
    let items = stacks(AngularHtml, source);
    assert!(items.contains(&(
        "item",
        vec![ROOT, BLOCK, HEAD, "variable.other.constant.ng"]
    )));
    assert!(items.contains(&(
        "of",
        vec![ROOT, BLOCK, HEAD, "keyword.operator.expression.of.ng"]
    )));
    assert!(items.contains(&("track", vec![ROOT, BLOCK, HEAD, "keyword.control.track.ng"])));
    assert!(items.contains(&("let", vec![ROOT, BLOCK, HEAD, "storage.type.ng"])));
    assert!(items.contains(&(
        "if",
        vec![ROOT, BLOCK, BODY, BLOCK, "keyword.control.block.kind.ng"]
    )));
    assert!(items.contains(&(
        "i",
        vec![
            ROOT,
            BLOCK,
            BODY,
            BLOCK,
            BODY,
            EXPR,
            "variable.other.readwrite.ts"
        ]
    )));
    assert!(items.contains(&("none", vec![ROOT, BLOCK, BODY])));
    assert_eq!(items.last().unwrap(), &(" done", vec![ROOT]));
}

#[test]
fn let_and_deferred_switch_blocks_are_limited_to_text() {
    let source = r#"@let x = label('x;y');
@defer (on viewport; when x) {
  @switch (x) { @case (1) { yes } @default { no } }
} @loading (after 5ms) {} @error { <i title="@if (fake)">{{x}}</i> }
<!-- @else { {{ignored}} } -->
mail@example.com not@if (no) {literal}"#;
    let items = captures(AngularHtml, source);
    let keywords: Vec<_> = items
        .iter()
        .filter(|(_, k)| *k == "keyword.control")
        .map(|(s, _)| *s)
        .collect();
    assert_eq!(
        keywords,
        [
            "let", "defer", "switch", "case", "default", "loading", "error"
        ]
    );
    for word in ["on", "when", "after"] {
        assert!(items.contains(&(word, "keyword.special")));
    }
    let items = stacks(AngularHtml, source);
    assert!(items.contains(&(
        "x",
        vec![
            ROOT,
            "meta.definition.variable.ng",
            "variable.other.constant.ng"
        ]
    )));
    assert!(items.contains(&(
        ";",
        vec![
            ROOT,
            "meta.definition.variable.ng",
            "punctuation.terminator.statement.ng"
        ]
    )));
}

#[test]
fn nested_conditional_does_not_take_a_pipe_or_object_colon() {
    let source = "{{ ok ? {name: users[i]} : (user?.name | fallback:'-') }}";
    let items = stacks(AngularHtml, source);
    assert!(items.contains(&(
        "i",
        vec![
            ROOT,
            EXPR,
            "meta.array.literal.ts",
            "variable.other.readwrite.ts"
        ]
    )));
    assert!(items.contains(&("?.", vec![ROOT, EXPR, "punctuation.accessor.ts"])));
    assert!(items.contains(&("fallback", vec![ROOT, EXPR, "entity.name.function.pipe.ng"])));
    assert_eq!(
        items
            .iter()
            .filter(|(_, scope)| scope.last() == Some(&"keyword.operator.ternary.ts"))
            .map(|(text, _)| *text)
            .collect::<Vec<_>>(),
        ["?", ":"]
    );
}

#[test]
fn nested_template_substitutions_preserve_outer_arrays() {
    let source = "{{ ok ? [`${users[i]}`, next] : fallback }}";
    let items = stacks(AngularHtml, source);
    let array = "meta.array.literal.ts";
    let variable = "variable.other.readwrite.ts";
    assert!(items.contains(&(
        "i",
        vec![
            ROOT,
            EXPR,
            array,
            "string.template.ts",
            "meta.template.expression.ts",
            "meta.embedded.line.ts",
            array,
            variable,
        ]
    )));
    assert!(items.contains(&("next", vec![ROOT, EXPR, array, variable])));
    assert!(items.contains(&(":", vec![ROOT, EXPR, "keyword.operator.ternary.ts"])));
    assert!(items.contains(&("fallback", vec![ROOT, EXPR, variable])));

    for input in ["{{[`${]>", "{{[`${]} tail`, next] }}", "{{`${[名"] {
        super::check_prefixes(AngularHtml, input);
    }
}

#[test]
fn else_if_uses_two_zed_keywords_and_one_textmate_scope() {
    let source = "@if (a) {} @else if (b) { @let x = y } outside";
    let zed = captures(AngularHtml, source);
    assert_eq!(
        zed.iter()
            .filter(|(_, name)| *name == "keyword.control")
            .map(|(s, _)| *s)
            .collect::<Vec<_>>(),
        ["if", "else", "if", "let"]
    );
    let items = stacks(AngularHtml, source);
    assert!(items.contains(&(
        "else if",
        vec![ROOT, BLOCK, "keyword.control.block.kind.ng"]
    )));
    assert_eq!(items.last().unwrap(), &(" outside", vec![ROOT]));
}

#[test]
fn incomplete_interpolations_stop_at_the_attribute_boundary() {
    let source = "<p title=\"{{broken\" [title]\r\n= 'name'>{{a}}{{b}}字</p>";
    let items = captures(AngularHtml, source);
    for text in ["{{broken", "{{a}}", "{{b}}"] {
        assert!(items.contains(&(text, "punctuation.special")), "{items:?}");
    }
    assert!(items.contains(&("name", "variable")));
    super::check_prefixes(AngularHtml, source);
}

#[test]
fn ordinary_attributes_and_dotted_bindings_keep_their_property_names() {
    let source = r#"<button title='Edit' disabled [attr.aria-label]="label" [style.width.px]="width" (keydown.enter)="edit()">"#;
    let zed = captures(AngularHtml, source);
    for name in ["title", "disabled"] {
        assert!(zed.contains(&(name, "attribute")));
    }
    assert_eq!(
        zed.iter()
            .filter_map(|&(s, k)| (k == "property").then_some(s))
            .collect::<Vec<_>>(),
        ["title", "disabled", "aria-label", "width", "enter"]
    );
    assert!(zed.contains(&("Edit", "string")));
    assert!(!zed.contains(&("'", "string")));
    assert!(
        stacks(AngularHtml, source).iter().any(
            |(s, p)| *s == "'" && p.last() == Some(&"punctuation.definition.string.begin.html")
        )
    );
}

#[test]
fn argument_captures_exclude_delimiters_and_follow_single_token_roles() {
    let source = r#"{{ view.save( f(值), 1 ) + (x) + clear() + label('yes') }}"#;
    let zed = captures(AngularHtml, source);
    assert_eq!(
        zed.iter()
            .filter_map(|&(s, k)| (k == "parameter").then_some(s))
            .collect::<Vec<_>>(),
        ["f(值), 1", "值", "'yes'"]
    );
    assert!(
        zed.windows(2)
            .any(|pair| pair == [("值", "variable"), ("值", "parameter")])
    );
    for input in [
        source,
        "{{ f( ] }}",
        "{{ f([a, g(b)], h(",
        "{{ f(`a${g(x)}`, b) }}",
    ] {
        super::check_prefixes(AngularHtml, input);
    }
}
