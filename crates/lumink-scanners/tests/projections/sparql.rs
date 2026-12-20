use super::{captures, stacks};
use lumink_scanners::{sparql::Sparql, turtle::Turtle};

#[test]
fn query_terms_and_relational_operators_keep_their_boundaries() {
    // The TextMate grammar takes <10&&$v> for one IRI. In this expression
    // both angle brackets are comparisons, as in the Zed grammar.
    let src = "PrEfIx ex: <urn:x#>\r\nSELECT ?名 WHERE { ?名 ex:SELECT $v . FILTER(?v<10&&$v>5) }";
    assert_eq!(
        captures(Sparql, src),
        [
            ("PrEfIx", "keyword"),
            ("ex", "namespace"),
            ("<urn:x#>", "string.special.uri"),
            ("<", "operator"),
            (">", "operator"),
            ("SELECT", "keyword"),
            ("?名", "variable"),
            ("WHERE", "keyword"),
            ("{", "punctuation.bracket"),
            ("?名", "variable"),
            ("ex", "namespace"),
            ("SELECT", "property"),
            ("$v", "variable"),
            (".", "punctuation.delimiter"),
            ("FILTER", "keyword"),
            ("?v", "variable"),
            ("<", "operator"),
            ("10", "number"),
            ("&&", "operator"),
            ("$v", "variable"),
            (">", "operator"),
            ("5", "number"),
            ("}", "punctuation.bracket"),
        ]
    );
    let root = "source.sparql";
    let var = "variable.parameter.sparql";
    let op = "keyword.operator.logical.sparql";
    let num = "constant.numeric.sparql";
    assert_eq!(
        stacks(Sparql, "FILTER(?v<10&&$v>5)"),
        [
            ("FILTER", vec![root, "keyword.control.sparql"]),
            ("(", vec![root]),
            ("?v", vec![root, var]),
            ("<", vec![root, op]),
            ("10", vec![root, num]),
            ("&&", vec![root, op]),
            ("$v", vec![root, var]),
            (">", vec![root, op]),
            ("5", vec![root, num]),
            (")", vec![root]),
        ]
    );
}

#[test]
fn query_calls_paths_and_iris_in_collections() {
    let src = "SELECT (count(*) AS ?n) WHERE { ?s :p/:q (<a> <b>) . FILTER(!BOUND(?x)) }";
    let tokens = captures(Sparql, src);
    assert!(tokens.contains(&("count", "function")));
    assert!(tokens.contains(&("BOUND", "function")));
    assert!(tokens.contains(&("/", "operator")));
    assert!(tokens.contains(&("<a>", "string.special.uri")));
    assert!(tokens.contains(&("<b>", "string.special.uri")));
    assert!(
        captures(Turtle, "SELECT ?s WHERE {}")
            .iter()
            .all(|(_, kind)| *kind == "punctuation.bracket")
    );
    assert_eq!(
        captures(Sparql, "sameTerm(?x,'text'@en)"),
        [
            ("sameTerm", "function"),
            ("?x", "variable"),
            (",", "punctuation.delimiter"),
            ("'text'", "string"),
            ("@en", "attribute"),
        ]
    );
}

#[test]
fn turtle_preserves_subject_predicate_and_shared_object_list() {
    let src = "@prefix ex: <urn:x#> .\n_:s ex:a \"1\"^^xsd:int, \"声\"@zh-Hant .";
    assert_eq!(
        captures(Turtle, src),
        [
            ("@prefix ex: <urn:x#> .", "keyword"),
            ("@prefix", "keyword"),
            ("ex:", "namespace"),
            ("ex", "namespace"),
            ("<urn:x#>", "string.special.url"),
            (".", "punctuation.delimiter"),
            ("_:s", "variable"),
            ("_:s", "variable.special"),
            ("ex:a", "function"),
            ("ex:a", "variable"),
            ("ex:", "namespace"),
            ("ex", "namespace"),
            ("a", "property"),
            ("\"1\"^^xsd:int, \"声\"@zh-Hant", "parameter"),
            ("\"1\"", "string"),
            ("\"1\"", "string"),
            ("^^", "operator"),
            ("xsd:int", "variable"),
            ("xsd:int", "type.builtin"),
            ("xsd:", "namespace"),
            ("xsd", "namespace"),
            ("int", "property"),
            (",", "punctuation.delimiter"),
            ("\"声\"", "string"),
            ("@zh-Hant", "attribute"),
            (".", "punctuation.delimiter"),
        ]
    );
    let root = "source.turtle";
    let prefix = vec![root, "storage.modifier", "storage.modifier.prefix.turtle"];
    let dtype = "entity.name.function.turtle";
    let string = "string.quoted.double.turtle";
    let dot = "punctuation.terminator.statement.turtle";
    assert_eq!(
        stacks(Turtle, src),
        [
            ("@prefix", vec![root, "keyword.control.directive.turtle"]),
            (" ", vec![root]),
            ("ex:", prefix.clone()),
            (" ", vec![root]),
            ("<urn:x#>", vec![root, "variable.other.constant.turtle"]),
            (" ", vec![root]),
            (".", vec![root, dot]),
            (
                "_:s",
                vec![root, "variable.other.blank-node.labeled.turtle"]
            ),
            (" ", vec![root]),
            ("ex:", prefix),
            ("a ", vec![root]),
            ("\"1\"", vec![root, string]),
            ("^^", vec![root, dtype, dtype]),
            ("xsd:int", vec![root, dtype, dtype]),
            (",", vec![root, "punctuation.separator.object-list.turtle"]),
            (" ", vec![root]),
            ("\"声\"", vec![root, string]),
            ("@zh-Hant", vec![root, dtype]),
            (" ", vec![root]),
            (".", vec![root, dot]),
        ]
    );
}

#[test]
fn property_lists_and_collections_restore_the_outer_object_position() {
    let src = "[] a [ :p (<u> 5) ; :q true , # n\n  :foo.bar ] ; :r .5, -1.e2, +3. # end";
    let tokens = captures(Turtle, src);
    let roles = tokens
        .iter()
        .copied()
        .filter(|(_, name)| matches!(*name, "function" | "parameter" | "comment" | "number"))
        .collect::<Vec<_>>();
    assert_eq!(
        roles,
        [
            ("a", "function"),
            ("[ :p (<u> 5) ; :q true , # n\n  :foo.bar ]", "parameter"),
            (":p", "function"),
            ("(<u> 5)", "parameter"),
            ("5", "number"),
            (":q", "function"),
            ("true , # n\n  :foo.bar", "parameter"),
            ("# n", "comment"),
            (":r", "function"),
            (".5, -1.e2, +3", "parameter"),
            (".5", "number"),
            ("-1.e2", "number"),
            ("+3", "number"),
            ("# end", "comment"),
        ]
    );
    assert!(tokens.contains(&("[]", "variable.special")));
    assert!(tokens.contains(&("a", "keyword.operator")));
    assert!(tokens.contains(&("true", "constant.builtin")));
    assert!(tokens.contains(&(".", "punctuation.delimiter")));
}

#[test]
fn escaped_local_names_keep_their_punctuation() {
    let tokens = captures(Turtle, r"例.子:x%2Fy :p _:a.b, :a\#b\,c\., :9:b.# c");
    assert!(tokens.contains(&("例.子:", "namespace")));
    assert!(tokens.contains(&("x%2Fy", "property")));
    assert!(tokens.contains(&("_:a.b", "variable.special")));
    assert!(tokens.contains(&(r"a\#b\,c\.", "property")));
    assert!(tokens.contains(&("9:b", "property")));
    assert_eq!(tokens.last(), Some(&("# c", "comment")));
}

#[test]
fn strings_and_datatypes_keep_distinct_textmate_layers() {
    let root = "source.sparql";
    let quoted = "string.quoted.triple.single.sparql";
    let escape = "constant.character.escape.sparql";
    let dtype = "entity.name.function.sparql";
    let src = "'''#\\n\r\nx'\\u00E9'''^^<urn:type#> # n";
    assert_eq!(
        stacks(Sparql, src),
        [
            ("'''#", vec![root, quoted]),
            ("\\n", vec![root, quoted, escape]),
            ("x'", vec![root, quoted]),
            ("\\u00E9", vec![root, quoted, escape]),
            ("'''", vec![root, quoted]),
            ("^^", vec![root, dtype, dtype]),
            ("<urn:type#>", vec![root, dtype]),
            (" ", vec![root]),
            ("# n", vec![root, "comment.line.number-sign.sparql"]),
        ]
    );
    assert_eq!(
        captures(Sparql, src),
        [
            ("'''#\\n\r\nx'\\u00E9'''", "string"),
            ("<urn:type#>", "string.special.uri"),
            ("<urn:type#>", "attribute"),
            ("<", "operator"),
            (">", "operator"),
            ("# n", "comment"),
        ]
    );
}

#[test]
fn triple_terms_and_annotations_close_independently() {
    let root = "source.sparql";
    let triple = "meta.triple-term.sparql";
    let annotation = "meta.annotation.sparql";
    let iri = "variable.other.constant.sparql";
    let var = "variable.parameter.sparql";
    let prefix = "storage.modifier.prefix.sparql";
    assert_eq!(
        stacks(Sparql, "<< ?s :p \"a\" >> {| :who $x |}"),
        [
            ("<<", vec![root, triple, iri]),
            (" ", vec![root, triple]),
            ("?s", vec![root, triple, var]),
            (" ", vec![root, triple]),
            (":", vec![root, triple, "storage.modifier", prefix]),
            ("p ", vec![root, triple]),
            ("\"a\"", vec![root, triple, "string.quoted.double.sparql"]),
            (" ", vec![root, triple]),
            (">>", vec![root, triple, iri]),
            (" ", vec![root]),
            (
                "{|",
                vec![
                    root,
                    annotation,
                    "punctuation.definition.annotation.begin.sparql"
                ]
            ),
            (" ", vec![root, annotation]),
            (":", vec![root, annotation, "storage.modifier", prefix]),
            ("who ", vec![root, annotation]),
            ("$x", vec![root, annotation, var]),
            (" ", vec![root, annotation]),
            (
                "|}",
                vec![
                    root,
                    annotation,
                    "punctuation.definition.annotation.end.sparql"
                ]
            ),
        ]
    );
}

#[test]
fn updates_and_partial_iri_fragments_leave_real_comments_visible() {
    let src = "\u{feff}INSERT DATA { <urn:例> :p -2.4E+3 . }\n# note\nPREFIX : <urn:名#未";
    assert_eq!(
        captures(Sparql, src),
        [
            ("INSERT", "keyword"),
            ("DATA", "keyword"),
            ("{", "punctuation.bracket"),
            ("<urn:例>", "string.special.uri"),
            ("<", "operator"),
            (">", "operator"),
            ("p", "property"),
            ("-2.4E+3", "number"),
            (".", "punctuation.delimiter"),
            ("}", "punctuation.bracket"),
            ("# note", "comment"),
            ("PREFIX", "keyword"),
            ("<urn:名#未", "string.special.uri"),
            ("<", "operator"),
        ]
    );
    assert_eq!(
        stacks(Sparql, src).last(),
        Some(&(
            "<urn:名#未",
            vec!["source.sparql", "variable.other.constant.sparql"]
        ))
    );
}

#[test]
fn short_strings_recover_at_the_line_break_and_long_strings_reach_eof() {
    let src = "\"unfinished\\\r\n# normal\n'''unterminated\n# inside";
    assert_eq!(
        captures(Sparql, src),
        [
            ("\"unfinished\\", "string"),
            ("# normal", "comment"),
            ("'''unterminated\n# inside", "string"),
        ]
    );
    let nested = "<<:s :p ".repeat(512);
    captures(Sparql, &nested);
    stacks(Sparql, &nested);
    captures(Turtle, &nested);
    stacks(Turtle, &nested);
}
