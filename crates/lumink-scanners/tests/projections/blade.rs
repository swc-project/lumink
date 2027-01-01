use super::{captures, stacks};
use lumink_scanners::blade::Blade;

const ROOT: &str = "text.html.php.blade";
const ECHO: &str = "meta.function.echo.blade";
const PHP: &str = "source.php";
const VARIABLE: &str = "variable.other.php";
const DOLLAR: &str = "punctuation.definition.variable.php";

#[test]
fn directives_and_php_arguments_keep_their_own_ranges() {
    let source = "@foreach ($users as $user){{ $user->name ?? 'guest' }}@endforeach";
    assert_eq!(
        captures(Blade, source),
        [
            ("@foreach", "keyword"),
            ("(", "punctuation.bracket"),
            ("$users as $user", "variable.parameter"),
            ("$users", "variable"),
            ("as", "keyword.operator"),
            ("$user", "variable"),
            (")", "punctuation.bracket"),
            ("{{", "punctuation.bracket"),
            ("$user", "variable"),
            ("->", "operator"),
            ("name", "variable.member"),
            ("??", "keyword.conditional"),
            ("'guest'", "string"),
            ("}}", "punctuation.bracket"),
            ("@endforeach", "keyword"),
        ]
    );
}

#[test]
fn comments_and_echoes_preserve_the_textmate_stack() {
    let comment = "comment.block.blade";
    assert_eq!(
        stacks(Blade, "{{-- @if --}}{{ $user->name }}"),
        [
            (
                "{{--",
                vec![ROOT, comment, "punctuation.definition.comment.begin.blade"]
            ),
            (" @if ", vec![ROOT, comment]),
            (
                "--}}",
                vec![ROOT, comment, "punctuation.definition.comment.end.blade"]
            ),
            (
                "{{",
                vec![ROOT, ECHO, "support.function.construct.begin.blade"]
            ),
            (" ", vec![ROOT, ECHO, PHP]),
            ("$", vec![ROOT, ECHO, PHP, VARIABLE, DOLLAR]),
            ("user", vec![ROOT, ECHO, PHP, VARIABLE]),
            ("->", vec![ROOT, ECHO, PHP, "keyword.operator.class.php"]),
            ("name", vec![ROOT, ECHO, PHP, "variable.other.property.php"]),
            (" ", vec![ROOT, ECHO, PHP]),
            (
                "}}",
                vec![ROOT, ECHO, "support.function.construct.end.blade"]
            ),
        ]
    );
}

#[test]
fn a_nested_call_does_not_end_the_outer_directive() {
    let dir = "meta.directive.blade";
    let call = "meta.function-call.php";
    assert_eq!(
        stacks(Blade, "@if (count($rows))@endif"),
        [
            ("@if ", vec![ROOT, dir, "keyword.blade"]),
            ("(", vec![ROOT, dir, "begin.bracket.round.blade.php"]),
            (
                "count",
                vec![ROOT, dir, PHP, call, "support.function.array.php"]
            ),
            (
                "(",
                vec![
                    ROOT,
                    dir,
                    PHP,
                    call,
                    "punctuation.definition.arguments.begin.bracket.round.php"
                ]
            ),
            ("$", vec![ROOT, dir, PHP, call, VARIABLE, DOLLAR]),
            ("rows", vec![ROOT, dir, PHP, call, VARIABLE]),
            (
                ")",
                vec![
                    ROOT,
                    dir,
                    PHP,
                    call,
                    "punctuation.definition.arguments.end.bracket.round.php"
                ]
            ),
            (")", vec![ROOT, dir, "end.bracket.round.blade.php"]),
            ("@endif", vec![ROOT, "keyword.blade"]),
        ]
    );
    let source = r#"@date(format(')', $user->createdAt()) /* ) */)@csrf"#;
    let args = captures(Blade, source);
    assert!(args.contains(&(
        "format(')', $user->createdAt()) /* ) */",
        "variable.parameter"
    )));
    assert!(args.contains(&("createdAt", "function.method.call")));
    assert_eq!(args.last(), Some(&("@csrf", "constant")));
    assert_eq!(
        stacks(Blade, source)[0],
        (
            "@date",
            vec![
                ROOT,
                "meta.directive.custom.blade",
                "entity.name.function.blade"
            ]
        )
    );
}

#[test]
fn math_builtins_are_case_insensitive_and_do_not_match_methods() {
    let source = "{{ MAX(round($cart->min()), Price::floor()) }}";
    let scopes = stacks(Blade, source);
    let names: Vec<_> = scopes
        .iter()
        .filter_map(|(text, stack)| match *stack.last()? {
            role @ ("support.function.math.php" | "entity.name.function.php") => {
                Some((*text, role))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        names,
        [
            ("MAX", "support.function.math.php"),
            ("round", "support.function.math.php"),
            ("min", "entity.name.function.php"),
            ("floor", "entity.name.function.php"),
        ]
    );
}

#[test]
fn arguments_and_body_directives_project_different_roles() {
    let source = "@extends('app') @section('title') @auth @vite('x') @else @endauth @endsection @php($id = 1)";
    let roles: Vec<_> = captures(Blade, source)
        .into_iter()
        .filter(|(text, _)| text.starts_with('@'))
        .collect();
    assert_eq!(
        roles,
        [
            ("@extends", "function.call"),
            ("@section", "function.method"),
            ("@auth", "keyword"),
            ("@vite", "function.call"),
            ("@else", "keyword"),
            ("@endauth", "keyword"),
            ("@endsection", "function.method"),
            ("@php", "function.macro"),
        ]
    );
}

#[test]
fn escaped_markers_and_verbatim_disable_blade_but_keep_html() {
    let source = "mail@example.com @@if @{{ $js }} @{!! $raw !!} @verbatim<b>{{ $also_js }}</b>@endverbatim{!! $html !!}";
    assert_eq!(
        captures(Blade, source),
        [
            ("@@", "string.escape"),
            ("@{{", "string.escape"),
            ("@{!!", "string.escape"),
            ("@verbatim", "function.method"),
            ("<", "punctuation.bracket"),
            ("b", "tag"),
            (">", "punctuation.bracket"),
            ("</", "punctuation.bracket"),
            ("b", "tag"),
            (">", "punctuation.bracket"),
            ("@endverbatim", "function.method"),
            ("{!!", "punctuation.bracket"),
            ("$html", "variable"),
            ("!!}", "punctuation.bracket"),
        ]
    );
    let php_vars: Vec<_> = stacks(Blade, source)
        .into_iter()
        .filter_map(|(text, path)| (path.last() == Some(&VARIABLE)).then_some(text))
        .collect();
    assert_eq!(php_vars, ["html"]);
}

#[test]
fn template_echoes_and_php_tags_use_different_closing_rules() {
    let source = "{{ '}}' }}<?php echo '?>'; // ?>@php $n = true; @endphp";
    assert_eq!(
        captures(Blade, source),
        [
            ("{{", "punctuation.bracket"),
            ("'", "string"),
            ("}}", "punctuation.bracket"),
            ("<?php", "punctuation.bracket"),
            ("echo", "keyword"),
            ("'?>'", "string"),
            (";", "punctuation.delimiter"),
            ("// ", "comment"),
            ("?>", "punctuation.bracket"),
            ("@php", "function.macro"),
            ("$n", "variable"),
            ("=", "operator"),
            ("true", "boolean"),
            (";", "punctuation.delimiter"),
            ("@endphp", "function.macro"),
        ]
    );
    let paths = stacks(Blade, source);
    assert!(paths.contains(&("n", vec![ROOT, "meta.embedded.block.blade", PHP, VARIABLE])));
    assert_eq!(
        paths.last(),
        Some(&(
            "@endphp",
            vec![ROOT, "punctuation.section.embedded.end.php"]
        ))
    );
}

#[test]
fn php_and_javascript_bindings_in_component_tags() {
    let source = r#"<x-alert :user-id="$row->id" :$title ::class="active" @disabled($loading) />"#;
    let roles = captures(Blade, source);
    assert!(roles.contains(&("x-alert", "tag")));
    assert!(roles.contains(&(":user-id", "attribute")));
    assert!(roles.contains(&("id", "variable.member")));
    assert!(roles.contains(&(":$title", "attribute")));
    assert!(roles.contains(&("$title", "variable")));
    assert!(roles.contains(&("@disabled", "attribute")));
    let tag = "meta.tag.custom.start.html";
    let paths = stacks(Blade, source);
    assert!(paths.contains(&("row", vec![ROOT, tag, PHP, VARIABLE])));
    assert!(paths.contains(&("id", vec![ROOT, tag, PHP, "variable.other.property.php"])));
    assert!(paths.contains(&(
        "active",
        vec![ROOT, tag, "source.js", "variable.other.readwrite.js"]
    )));
    assert!(paths.contains(&(
        "@disabled",
        vec![ROOT, tag, "meta.directive.blade", "keyword.blade"]
    )));
}

#[test]
fn php_grouping_and_static_class_constants_are_distinct() {
    let source = "{{ User::class }}{{ $user?->profile()->photo() }}";
    let roles = captures(Blade, source);
    assert!(roles.contains(&("User", "type")));
    assert!(roles.contains(&("?->", "operator")));
    assert!(roles.contains(&("profile", "function.method")));
    assert!(roles.contains(&("photo", "function.method.call")));
    assert!(
        stacks(Blade, source)
            .contains(&("class", vec![ROOT, ECHO, PHP, "keyword.other.class.php"]))
    );
}

#[test]
fn a_quoted_html_attribute_surrounds_the_whole_echo() {
    let source = r#"<div title="你好 {{ $name }}">🌱</div>"#;
    assert!(stacks(Blade, source).contains(&(
        "name",
        vec![
            ROOT,
            "meta.tag.structure.div.start.html",
            "meta.attribute.title.html",
            "string.quoted.double.html",
            ECHO,
            PHP,
            VARIABLE
        ]
    )));
}

#[test]
fn truncated_components_and_deep_calls_keep_both_projections_balanced() {
    let source = "<x-slot:title :name=\"$用户\" @class(['x' => ok()])>\r\n{{--🌱--}}@if ($a->f(\")\")){{{ $a }}}@endif <?= $b ?>";
    super::check_prefixes(Blade, source);
    let deep = format!("@if({}$ok{})@endif", "f(".repeat(512), ")".repeat(512));
    assert_eq!(captures(Blade, &deep).last(), Some(&("@endif", "keyword")));
    assert_eq!(
        stacks(Blade, &deep).last(),
        Some(&("@endif", vec![ROOT, "keyword.blade"]))
    );
}
