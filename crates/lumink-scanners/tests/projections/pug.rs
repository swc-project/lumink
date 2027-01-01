use super::{captures, stacks};
use lumink_scanners::pug::Pug;

const ROOT: &str = "text.pug";
const TAG: &str = "meta.tag.other";
const NAME: &str = "entity.name.tag.pug";
const ATTR: &str = "entity.other.attribute-name.tag.pug";
const VALUE: &str = "attribute_value";
const INLINE: &str = "inline.pug";
const VAR: &str = "variable.other.readwrite.js";

#[test]
fn selectors_and_attributes_preserve_pug_and_javascript_boundaries() {
    let source = "a#top.link(href='/x', disabled)= title";
    assert_eq!(
        captures(Pug, source),
        [
            ("a", "tag"),
            ("#top", "variable"),
            (".link", "selector"),
            ("href", "symbol"),
            ("'/x'", "string"),
            ("disabled", "symbol"),
            ("title", "variable"),
        ]
    );
    let paren = "constant.name.attribute.tag.pug";
    let quoted = "string.quoted.single.js";
    let begin = "punctuation.definition.string.begin.js";
    let end = "punctuation.definition.string.end.js";
    assert_eq!(
        stacks(Pug, source),
        [
            ("a", vec![ROOT, TAG, NAME]),
            (
                "#top",
                vec![
                    ROOT,
                    "meta.selector.css",
                    "entity.other.attribute-name.id.css.pug"
                ]
            ),
            (
                ".link",
                vec![
                    ROOT,
                    "meta.selector.css",
                    "entity.other.attribute-name.class.css.pug"
                ]
            ),
            ("(", vec![ROOT, TAG, paren]),
            ("href", vec![ROOT, TAG, ATTR]),
            ("=", vec![ROOT, TAG, VALUE]),
            ("'", vec![ROOT, TAG, VALUE, quoted, begin]),
            ("/x", vec![ROOT, TAG, VALUE, quoted]),
            ("'", vec![ROOT, TAG, VALUE, quoted, end]),
            (", ", vec![ROOT, TAG]),
            ("disabled", vec![ROOT, TAG, ATTR]),
            (")", vec![ROOT, TAG, paren]),
            ("=", vec![ROOT, "source.js", "constant"]),
            (" ", vec![ROOT, "source.js"]),
            ("title", vec![ROOT, "source.js", VAR]),
        ]
    );
}

#[test]
fn block_indentation_controls_comments_and_pipeless_text() {
    let source = "  //- hide\r\n    p#no\r\n\r\n    #{ignored}\r\n  p.\r\n    almost.a.tag #{ok}\r\n  // show\r\n    #no\r\n  a go";
    assert_eq!(
        captures(Pug, source),
        [
            ("//- hide\r\n    p#no\r\n\r\n    #{ignored}", "comment"),
            ("p", "tag"),
            ("ok", "variable"),
            ("// show\r\n    #no", "comment"),
            ("a", "tag"),
        ]
    );
    let runs = stacks(Pug, source);
    assert!(runs.contains(&("    p#no", vec![ROOT, "comment.unbuffered.block.pug"])));
    assert!(runs.contains(&("    #no", vec![ROOT, "string.comment.buffered.block.pug"])));
    assert!(runs.contains(&("    almost.a.tag ", vec![ROOT, "text.block.pug"])));
    assert!(runs.contains(&(
        "ok",
        vec![ROOT, "text.block.pug", "string.interpolated.pug", VAR]
    )));
}

#[test]
fn control_flow_and_template_directives_keep_specific_zed_captures() {
    let source = "extends layout\nblock main\n  include:markdown-it notes.md\n  each v, i in list\n    if v\n      p= v";
    assert_eq!(
        captures(Pug, source),
        [
            ("extends", "keyword"),
            ("block", "keyword"),
            ("block", "keyword.function"),
            ("include", "keyword"),
            ("include", "include"),
            (":", "punctuation.delimiter"),
            ("markdown-it", "method.call"),
            ("each", "keyword"),
            ("each", "repeat"),
            ("v", "variable"),
            ("i", "variable"),
            ("in", "keyword"),
            ("in", "repeat"),
            ("list", "variable"),
            ("if", "keyword"),
            ("if", "conditional"),
            ("v", "variable"),
            ("p", "tag"),
            ("v", "variable"),
        ]
    );
    let each = "meta.control.flow.pug.each";
    let condition = "js.embedded.control.flow.pug";
    let runs = stacks(Pug, source);
    assert!(runs.contains(&("each", vec![ROOT, each, "storage.type.function.pug"])));
    assert!(runs.contains(&("v, i", vec![ROOT, each, "variable.other.pug.each-var"])));
    assert!(runs.contains(&("list", vec![ROOT, each, condition, VAR])));
}

#[test]
fn mixins_distinguish_parameters_arguments_and_forwarded_attributes() {
    let source = "mixin row(label, i)\n  li&attributes(attributes)= label\n+row('Hi', 4)";
    let zed = captures(Pug, source);
    assert_eq!(
        &zed[..5],
        &[
            ("mixin", "keyword"),
            ("mixin", "keyword.function"),
            ("row", "function"),
            ("label", "symbol"),
            ("i", "symbol"),
        ]
    );
    assert!(zed.contains(&("row", "method.call")));
    let runs = stacks(Pug, source);
    assert!(runs.contains(&("label, i", vec![ROOT, "variable.parameter.function.js"])));
    assert!(runs.contains(&("attributes", vec![ROOT, TAG, "storage.type.keyword.pug"])));
    assert!(runs.contains(&(
        "4",
        vec![ROOT, "args.mixin.pug", "constant.numeric.decimal.js"]
    )));
}

#[test]
fn inline_tags_and_interpolations_nest_inside_piped_text() {
    let source = r"| Hello #[b [x] #[em !{user}]] &amp; \#{ignored}";
    assert_eq!(
        captures(Pug, source),
        [
            ("|", "punctuation.delimiter"),
            ("b", "tag"),
            ("em", "tag"),
            ("user", "variable")
        ]
    );
    let pipe = "text.block.pipe.pug";
    let runs = stacks(Pug, source);
    assert!(runs.contains(&(
        "em",
        vec![ROOT, pipe, INLINE, INLINE, "tag.inline.pug", TAG, NAME]
    )));
    assert!(runs.contains(&(
        "user",
        vec![ROOT, pipe, INLINE, INLINE, "string.interpolated.pug", VAR]
    )));
    assert!(runs.contains(&(
        "&amp;",
        vec![ROOT, pipe, "constant.character.entity.html.text.pug"]
    )));
}

#[test]
fn multiline_arguments_and_case_expansion_skip_nested_delimiters() {
    let source = "case key\n  when fn(':'): a(\n    href=url(')')\n    title=x ? 'a' : 'b'\n    data={ nested: [1,2] }\n    hidden\n  ): b go\n  default: p none";
    let zed = captures(Pug, source);
    let attrs: Vec<_> = zed
        .iter()
        .filter_map(|&(s, k)| (k == "symbol").then_some(s))
        .collect();
    assert_eq!(attrs, ["href", "title", "data", "hidden"]);
    let runs = stacks(Pug, source);
    let flow = "meta.control.flow.pug";
    let body = "tag.case.control.flow.pug";
    for tag in ["a", "b", "p"] {
        assert!(runs.contains(&(tag, vec![ROOT, flow, body, TAG, NAME])));
    }
}

#[test]
fn raw_blocks_delegate_to_children_without_consuming_siblings() {
    let source = "script(type='module',\n  defer).\n  const counter = 42\nstyle.\n  h1 { color: red; }\n:markdown\n  # Raw\np <em>Done</em>";
    let zed = captures(Pug, source);
    assert!(zed.contains(&("42", "number")));
    assert!(zed.contains(&("color", "property")));
    assert!(zed.contains(&("em", "tag")));
    assert!(!zed.iter().any(|&(s, _)| s == "Raw"));
    let runs = stacks(Pug, source);
    assert!(runs.contains(&("p", vec![ROOT, TAG, NAME])));
    assert!(runs.contains(&(
        "em",
        vec![
            ROOT,
            "html",
            "meta.tag.inline.em.start.html",
            "entity.name.tag.html"
        ]
    )));
}

#[test]
fn unfinished_unicode_fragments_have_balanced_projections() {
    let source = "\u{feff}//- 注释\r\n  p #no\r\nmixin 你好(名)\r\n  li#页.blue(\r\n    href=fn({name: '汉😃)'})\r\n  ) #[a= list[i]] #{user.名} !{html}\r\n:scss\r\n  $x: red;\r\n";
    for end in source
        .char_indices()
        .map(|(at, _)| at)
        .chain([source.len()])
    {
        let prefix = &source[..end];
        let _ = captures(Pug, prefix);
        let rendered: String = stacks(Pug, prefix)
            .into_iter()
            .map(|(text, _)| text)
            .collect();
        assert_eq!(rendered, prefix.replace(['\r', '\n'], ""));
    }
}

#[test]
fn computed_tags_and_default_arguments_preserve_child_expressions() {
    let source = "mixin card(name, count = fn(1, 2))\n  #{tag}.hero= count\n+card(name='A', count=3)(hidden)";
    let runs = stacks(Pug, source);
    assert!(runs.contains(&("count", vec![ROOT, "args.mixin.pug", TAG, ATTR])));
    assert!(runs.contains(&("tag", vec![ROOT, TAG, NAME, TAG, NAME, VAR])));
    assert!(runs.contains(&("hidden", vec![ROOT, TAG, ATTR])));
    assert!(captures(Pug, source).contains(&("count", "symbol")));
}

#[test]
fn text_inside_html_retains_the_host_across_pug_interpolations() {
    let source = "p <em>hello #{name}</em>!\np {{value}}";
    let runs = stacks(Pug, source);
    assert!(runs.contains(&("hello ", vec![ROOT, "html"])));
    assert!(runs.contains(&("name", vec![ROOT, "html", "string.interpolated.pug", VAR])));
    assert!(runs.contains(&(" {{value}}", vec![ROOT])));
    assert!(captures(Pug, source).ends_with(&[
        ("{{", "punctuation.delimiter"),
        ("value", "variable"),
        ("}}", "punctuation.delimiter")
    ]));
}

#[test]
fn class_objects_distinguish_keys_shorthand_and_conditional_values() {
    let source = "a(class={default: ok ? pick(x,y) : {off: id}, active, ...rest}, title=next)";
    let tokens = captures(Pug, source);
    let keys: Vec<_> = tokens
        .iter()
        .filter_map(|&(word, role)| (role == "property").then_some(word))
        .collect();
    assert_eq!(keys, ["default", "off"]);
    for variable in ["ok", "x", "y", "id", "active", "rest", "next"] {
        assert!(tokens.contains(&(variable, "variable")));
    }
    let runs = stacks(Pug, source);
    let path = |word| &runs.iter().find(|(text, _)| *text == word).unwrap().1;
    let literal = "meta.objectliteral.js";
    let member = "meta.object.member.js";
    let key = "meta.object-literal.key.js";
    assert_eq!(path("default"), &[ROOT, TAG, VALUE, literal, member, key]);
    assert_eq!(
        path("off"),
        &[ROOT, TAG, VALUE, literal, member, literal, member, key]
    );
    assert_eq!(path("active"), &[ROOT, TAG, VALUE, literal, member, VAR]);
    assert_eq!(path("next"), &[ROOT, TAG, VALUE, VAR]);
    let colons: Vec<_> = runs
        .iter()
        .filter(|(text, _)| *text == ":")
        .map(|(_, path)| *path.last().unwrap())
        .collect();
    assert_eq!(
        colons,
        [
            "punctuation.separator.key-value.js",
            "keyword.operator.ternary.js",
            "punctuation.separator.key-value.js"
        ]
    );
    super::check_prefixes(Pug, source);
}
