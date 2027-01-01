use super::{captures, stacks};
use lumink_scanners::surrealql::SurrealQl;

const ROOT: &str = "source.surrealql";
const KEYWORD: &[&str] = &[ROOT, "keyword.control", "keyword.control.surrealql"];
const RECORD: &str = "entity.name.class";
const ARGS: &str = "meta.function.arguments";
const TYPE: &str = "meta.type.annotation.surrealql";
const NAME: &str = "entity.name.type.surrealql";

#[test]
fn mixed_case_queries_preserve_names_and_parameter_paths() {
    let text = "SeLeCt name FROM person:tobie WHERE age >= $min";
    assert_eq!(
        captures(SurrealQl, text),
        [
            ("SeLeCt", "keyword"),
            ("name", "variable"),
            ("FROM", "keyword"),
            ("person:tobie", "variable.special"),
            (":", "punctuation.delimiter"),
            ("WHERE", "keyword"),
            ("age", "variable"),
            (">=", "operator"),
            ("$min", "attribute.special"),
        ]
    );
    assert_eq!(
        stacks(SurrealQl, text),
        [
            ("SeLeCt", KEYWORD.to_vec()),
            (" ", vec![ROOT]),
            ("name", vec![ROOT, "variable.other.surrealql"]),
            (" ", vec![ROOT]),
            ("FROM", KEYWORD.to_vec()),
            (" ", vec![ROOT]),
            ("person", vec![ROOT, RECORD]),
            (":", vec![ROOT]),
            ("tobie", vec![ROOT, RECORD]),
            (" ", vec![ROOT]),
            ("WHERE", KEYWORD.to_vec()),
            (" ", vec![ROOT]),
            ("age", vec![ROOT, "variable.other.surrealql"]),
            (" ", vec![ROOT]),
            (">=", vec![ROOT, "keyword.operator.more-or-equal.surrealql"]),
            (" ", vec![ROOT]),
            ("$min", vec![ROOT, "variable.name"]),
        ]
    );
}

#[test]
fn graph_paths_and_relate_targets_keep_their_own_boundaries() {
    assert_eq!(
        captures(SurrealQl, "->likes->post.title"),
        [
            ("->likes", "operator"),
            ("likes", "variable"),
            ("->post", "operator"),
            ("post", "variable"),
            ("title", "variable"),
        ]
    );
    let text = "RELATE person:alice->likes->post:⟨挪威 森林⟩";
    assert_eq!(
        captures(SurrealQl, text),
        [
            ("RELATE", "keyword"),
            ("person:alice", "variable.special"),
            (":", "punctuation.delimiter"),
            ("->", "operator"),
            ("likes", "variable"),
            ("->", "operator"),
            ("post:⟨挪威 森林⟩", "variable.special"),
            (":", "punctuation.delimiter"),
        ]
    );
    let arrow = "keyword.operator.arrow.surrealql";
    assert_eq!(
        stacks(SurrealQl, text),
        [
            ("RELATE", KEYWORD.to_vec()),
            (" ", vec![ROOT]),
            ("person", vec![ROOT, RECORD]),
            (":", vec![ROOT]),
            ("alice", vec![ROOT, RECORD]),
            ("->", vec![ROOT, arrow]),
            ("likes", vec![ROOT, "variable.other.surrealql"]),
            ("->", vec![ROOT, arrow]),
            ("post", vec![ROOT, RECORD]),
            (":⟨", vec![ROOT]),
            ("挪威 森林", vec![ROOT, RECORD]),
            ("⟩", vec![ROOT]),
        ]
    );
}

#[test]
fn object_keys_outrank_keywords_and_do_not_swallow_record_values() {
    let text = "{type:user:123, id:person:`a-b`}";
    assert_eq!(
        captures(SurrealQl, text),
        [
            ("{", "punctuation.bracket"),
            ("type", "property"),
            (":", "punctuation.delimiter"),
            ("user:123", "variable.special"),
            (":", "punctuation.delimiter"),
            ("123", "number"),
            (",", "punctuation.delimiter"),
            ("id", "property"),
            (":", "punctuation.delimiter"),
            ("person:`a-b`", "variable.special"),
            (":", "punctuation.delimiter"),
            ("}", "punctuation.bracket"),
        ]
    );
    let block = "surrealql.block";
    let key = "meta.object-literal.key";
    assert_eq!(
        stacks(SurrealQl, text),
        [
            ("{", vec![ROOT, block]),
            ("type", vec![ROOT, block, key]),
            (":", vec![ROOT, block]),
            ("user", vec![ROOT, block, RECORD]),
            (":", vec![ROOT, block]),
            ("123", vec![ROOT, block, RECORD]),
            (", ", vec![ROOT, block]),
            ("id", vec![ROOT, block, key]),
            (":", vec![ROOT, block]),
            ("person", vec![ROOT, block, RECORD]),
            (":`", vec![ROOT, block]),
            ("a-b", vec![ROOT, block, RECORD]),
            ("`}", vec![ROOT, block]),
        ]
    );
}

#[test]
fn numeric_record_keys_stop_before_ranges_and_exclude_string_ids() {
    let text = "log:3..=5, log:42x, log:`7`";
    let zed = captures(SurrealQl, text);
    let numbers = zed
        .iter()
        .filter(|(_, kind)| *kind == "number")
        .map(|(text, _)| *text)
        .collect::<Vec<_>>();
    assert_eq!(numbers, ["3", "5"]);
    assert!(zed.contains(&("log:42x", "variable.special")));
    assert!(stacks(SurrealQl, text).contains(&("3", vec![ROOT, RECORD])));
}

#[test]
fn set_targets_keep_the_variable_before_the_property() {
    let text = "SET x = y, z = 2";
    assert_eq!(
        captures(SurrealQl, text),
        [
            ("SET", "keyword"),
            ("x", "variable"),
            ("x", "property"),
            ("=", "operator"),
            ("y", "variable"),
            (",", "punctuation.delimiter"),
            ("z", "variable"),
            ("z", "property"),
            ("=", "operator"),
            ("2", "number"),
        ]
    );
    let runs = stacks(SurrealQl, text);
    for name in ["x", "y", "z"] {
        assert!(runs.contains(&(name, vec![ROOT, "variable.other.surrealql"])));
    }
}

#[test]
fn compound_record_ranges_contain_their_values() {
    let text = "log:[1,$city]..=[8,$city]";
    assert_eq!(
        captures(SurrealQl, text),
        [
            (text, "variable.special"),
            (":", "punctuation.delimiter"),
            ("[", "punctuation.bracket"),
            ("1", "number"),
            (",", "punctuation.delimiter"),
            ("$city", "attribute.special"),
            ("]", "punctuation.bracket"),
            ("..", "operator"),
            ("=", "operator"),
            ("[", "punctuation.bracket"),
            ("8", "number"),
            (",", "punctuation.delimiter"),
            ("$city", "attribute.special"),
            ("]", "punctuation.bracket"),
        ]
    );
    let vs = stacks(SurrealQl, text);
    assert_eq!(vs[0], ("log", vec![ROOT, RECORD]));
    assert_eq!(vs[3], (",", vec![ROOT, "punctuation.separator.array"]));
    assert_eq!(
        vs[6],
        ("..", vec![ROOT, "keyword.operator.range.surrealql"])
    );
}

#[test]
fn qualified_functions_keep_each_argument_scope_open() {
    let text = "fn::ok(array::len(tags), $user.id)";
    assert_eq!(
        captures(SurrealQl, text),
        [
            ("fn::ok", "function"),
            ("(", "punctuation.bracket"),
            ("array::len", "function"),
            ("(", "punctuation.bracket"),
            ("tags", "variable"),
            (")", "punctuation.bracket"),
            (",", "punctuation.delimiter"),
            ("$user", "attribute.special"),
            ("id", "variable"),
            (")", "punctuation.bracket"),
        ]
    );
    assert_eq!(
        stacks(SurrealQl, text),
        [
            ("fn::ok", vec![ROOT, "support.function"]),
            ("(", vec![ROOT, ARGS]),
            ("array::len", vec![ROOT, ARGS, "support.function"]),
            ("(", vec![ROOT, ARGS, ARGS]),
            ("tags", vec![ROOT, ARGS, ARGS, "variable.other.surrealql"]),
            (")", vec![ROOT, ARGS, ARGS]),
            (", ", vec![ROOT, ARGS]),
            ("$user", vec![ROOT, ARGS, "variable.name"]),
            (".", vec![ROOT, ARGS]),
            ("id", vec![ROOT, ARGS, "variable.other.property.surrealql"]),
            (")", vec![ROOT, ARGS]),
        ]
    );
}

#[test]
fn table_kinds_and_field_types_use_different_zed_roles() {
    let text = "DEFINE TABLE IF NOT EXISTS links TYPE ReLaTiOn IN a OUT b; \
                ALTER TABLE notes TYPE NORMAL; DEFINE TABLE misc TYPE ANY; \
                DEFINE FIELD body ON TABLE misc TYPE any;";
    let zed = captures(SurrealQl, text);
    let runs = stacks(SurrealQl, text);
    for name in ["ReLaTiOn", "NORMAL", "ANY"] {
        assert!(zed.contains(&(name, "keyword")));
        assert!(runs.contains(&(name, vec![ROOT, TYPE, NAME])));
    }
    assert!(zed.contains(&("any", "type")));
}

#[test]
fn field_types_close_before_the_following_clause() {
    let text = "TYPE option<record<user>> DEFAULT NONE";
    assert_eq!(
        captures(SurrealQl, text),
        [
            ("TYPE", "keyword"),
            ("option<record<user>>", "type"),
            ("option", "type"),
            ("<", "punctuation.bracket"),
            ("record<user>", "type"),
            ("record", "type"),
            ("<", "punctuation.bracket"),
            ("user", "type"),
            (">", "punctuation.bracket"),
            (">", "punctuation.bracket"),
            ("DEFAULT", "keyword"),
            ("NONE", "constant"),
        ]
    );
    let bracket = "punctuation.definition.type.surrealql";
    assert_eq!(
        stacks(SurrealQl, text),
        [
            ("TYPE", vec![ROOT, TYPE, "keyword.control.surrealql"]),
            (" ", vec![ROOT, TYPE]),
            ("option", vec![ROOT, TYPE, NAME]),
            ("<", vec![ROOT, TYPE, bracket]),
            ("record", vec![ROOT, TYPE, NAME]),
            ("<", vec![ROOT, TYPE, bracket]),
            ("user", vec![ROOT, TYPE, NAME]),
            (">", vec![ROOT, TYPE, bracket]),
            (">", vec![ROOT, TYPE, bracket]),
            (" ", vec![ROOT, TYPE]),
            ("DEFAULT", KEYWORD.to_vec()),
            (" ", vec![ROOT]),
            ("NONE", vec![ROOT, "constant.language.void"]),
        ]
    );
}

#[test]
fn signature_parameter_ends_at_its_own_top_level_comma() {
    let text = "DEFINE FUNCTION fn::map($a: array<int, 8>, $b: bool) -> string {RETURN $b;}";
    let vs = stacks(SurrealQl, text);
    for name in ["$a", "$b"] {
        assert!(vs.contains(&(name, vec![ROOT, ARGS, TYPE, "variable.name"])));
    }
    assert!(vs.contains(&("string", vec![ROOT, TYPE, NAME])));
    assert!(vs.contains(&("$b", vec![ROOT, "surrealql.block", "variable.name"])));
    assert!(captures(SurrealQl, text).contains(&("array<int, 8>", "type")));
    assert!(captures(SurrealQl, "fn::owner()->owns").contains(&("->owns", "operator")));
}

#[test]
fn comments_strings_and_numbers_do_not_leak() {
    let text = "-- 跨行\r\n# notes\n/*x*/ // ok\r\nr'person:a',d\"2025-01-01\",'a\\'b',1h30m5µs,1.5e-3dec,3u32";
    assert_eq!(
        captures(SurrealQl, text),
        [
            ("-- 跨行", "comment"),
            ("# notes", "comment"),
            ("/*x*/", "comment"),
            ("// ok", "comment"),
            ("r'person:a'", "string"),
            (",", "punctuation.delimiter"),
            ("d\"2025-01-01\"", "string"),
            (",", "punctuation.delimiter"),
            ("'a\\'b'", "string"),
            (",", "punctuation.delimiter"),
            ("1h30m5µs", "number"),
            (",", "punctuation.delimiter"),
            ("1.5e-3dec", "number"),
            (",", "punctuation.delimiter"),
            ("3u32", "number"),
        ]
    );
    let vs = stacks(SurrealQl, text);
    assert!(vs.contains(&(
        "\\'",
        vec![
            ROOT,
            "string.quoted.single",
            "constant.character.escape.surrealql"
        ]
    )));
    assert!(vs.contains(&("1h30m5µs", vec![ROOT, "constant.other"])));
    assert!(vs.contains(&("1.5e-3dec", vec![ROOT, "constant.numeric.decimal"])));
    assert!(vs.contains(&("3u32", vec![ROOT, "constant.numeric.int"])));
}

#[test]
fn operator_width_and_context_separate_equality_regex_and_division() {
    let text = "a / b / c == 2 AND name ~ /a[\\/]b/";
    let vs = stacks(SurrealQl, text);
    assert!(vs.contains(&("==", vec![ROOT, "keyword.operator.equal.surrealql"])));
    assert!(vs.contains(&("/a[\\/]b/", vec![ROOT, "string.regexp.surrealql"])));
    assert_eq!(vs.iter().filter(|(t, _)| *t == "/").count(), 2);
    assert_eq!(
        captures(SurrealQl, text),
        [
            ("a", "variable"),
            ("/", "operator"),
            ("b", "variable"),
            ("/", "operator"),
            ("c", "variable"),
            ("==", "operator"),
            ("2", "number"),
            ("AND", "operator"),
            ("AND", "keyword"),
            ("name", "variable"),
            ("~", "operator"),
            ("/a[\\/]b/", "string"),
        ]
    );
}

#[test]
fn search_arguments_keep_the_enclosing_operator_scope() {
    let text = "@1,AND@";
    let search = "keyword.operator.matches.surrealql";
    assert_eq!(
        captures(SurrealQl, text),
        [(text, "operator"), ("1", "number"), ("AND", "operator")]
    );
    assert_eq!(
        stacks(SurrealQl, text),
        [
            ("@", vec![ROOT, search]),
            ("1", vec![ROOT, search, "constant.numeric.int"]),
            (",", vec![ROOT, search]),
            ("AND", vec![ROOT, search, "keyword.operator.word.surrealql"]),
            ("@", vec![ROOT, search]),
        ]
    );
}

#[test]
fn truncated_nested_links_leave_balanced_projections() {
    let text = "SELECT fn::f({id:[person:⟨雪⟩, $param, '😀\\é']}) FROM t;";
    super::check_prefixes(SurrealQl, text);
    let long = "fn::f({id:[".repeat(128);
    captures(SurrealQl, &long);
    stacks(SurrealQl, &long);
}
