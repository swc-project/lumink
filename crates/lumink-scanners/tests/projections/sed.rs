use super::{captures, stacks};
use lumink_scanners::sed::Sed;

const ROOT: &str = "source.sed";
const DELIMITER: &str = "punctuation.definition.delimiter.sed";
const COMMAND: &str = "keyword.control.command.sed";

#[test]
fn addresses_distinguish_steps_relative_offsets_and_negation() {
    assert_eq!(
        captures(Sed, "1~2p;3,+4!{d}\n0,$q42"),
        [
            ("1", "number"),
            ("~", "operator"),
            ("2", "number"),
            ("p", "keyword"),
            (";", "punctuation.delimiter"),
            ("3", "number"),
            (",", "punctuation.delimiter"),
            ("+", "operator"),
            ("4", "number"),
            ("!", "operator"),
            ("{", "punctuation.bracket"),
            ("d", "keyword"),
            ("}", "punctuation.bracket"),
            ("0", "number"),
            (",", "punctuation.delimiter"),
            ("$", "constant.builtin"),
            ("q", "keyword"),
            ("42", "number")
        ]
    );
    let address = "string.regexp.address.sed";
    assert_eq!(
        stacks(Sed, r"\%/usr/.*%IM!p"),
        [
            (r"\", vec![ROOT, DELIMITER]),
            ("%", vec![ROOT, DELIMITER]),
            ("/usr/", vec![ROOT, address]),
            (
                ".",
                vec![ROOT, address, "constant.character.wildcard.regexp"]
            ),
            (
                "*",
                vec![ROOT, address, "keyword.operator.quantifier.regexp"]
            ),
            ("%", vec![ROOT, DELIMITER]),
            ("IM", vec![ROOT, "storage.modifier.flag.sed"]),
            ("!", vec![ROOT, "keyword.operator.negation.sed"]),
            ("p", vec![ROOT, COMMAND]),
        ]
    );
}

#[test]
fn search_and_replacement_keep_separate_nested_paths() {
    let source = r"s|^\([a-z]\+\)$|\U\1\E&|gp";
    let pattern = "string.regexp.sed";
    let replacement = "string.other.replacement.sed";
    let group = "punctuation.definition.group.regexp";
    let anchor = "keyword.control.anchor.regexp";
    let case = "keyword.other.case.sed";
    assert_eq!(
        stacks(Sed, source),
        [
            ("s", vec![ROOT, COMMAND]),
            ("|", vec![ROOT, DELIMITER]),
            ("^", vec![ROOT, pattern, anchor]),
            (r"\(", vec![ROOT, pattern, group]),
            (
                "[a-z]",
                vec![ROOT, pattern, "constant.other.character-class.set.regexp"]
            ),
            (
                r"\+",
                vec![ROOT, pattern, "keyword.operator.quantifier.regexp"]
            ),
            (r"\)", vec![ROOT, pattern, group]),
            ("$", vec![ROOT, pattern, anchor]),
            ("|", vec![ROOT, DELIMITER]),
            (r"\U", vec![ROOT, replacement, case]),
            (
                r"\1",
                vec![ROOT, replacement, "variable.other.back-reference.sed"]
            ),
            (r"\E", vec![ROOT, replacement, case]),
            ("&", vec![ROOT, replacement, "variable.language.match.sed"]),
            ("|", vec![ROOT, DELIMITER]),
            ("gp", vec![ROOT, "storage.modifier.flag.sed"]),
        ]
    );
}

#[test]
fn an_escaped_delimiter_is_not_a_group_operator_or_a_reference() {
    assert_eq!(
        captures(Sed, r"s|a\|b|\&\1&|2g"),
        [
            ("s", "keyword"),
            ("|", "punctuation.delimiter"),
            ("a", "string.regexp"),
            (r"\|", "string.escape"),
            ("b", "string.regexp"),
            ("|", "punctuation.delimiter"),
            (r"\&", "string.escape"),
            (r"\1", "string.special.symbol"),
            ("&", "string.special.symbol"),
            ("|", "punctuation.delimiter"),
            ("2", "number"),
            ("g", "keyword.modifier"),
        ]
    );
}

#[test]
fn bracket_expressions_protect_separators_and_posix_character_classes() {
    assert_eq!(
        captures(Sed, r"/[]/[:digit:]]\{1,3\}/p"),
        [
            ("/", "punctuation.delimiter"),
            ("[", "punctuation.bracket"),
            ("]", "string.regexp"),
            ("/", "string.regexp"),
            ("[", "punctuation.bracket"),
            (":", "punctuation.delimiter"),
            ("digit", "character.special"),
            (":", "punctuation.delimiter"),
            ("]", "punctuation.bracket"),
            ("]", "punctuation.bracket"),
            (r"\{", "punctuation.bracket"),
            ("1", "number"),
            (",", "punctuation.delimiter"),
            ("3", "number"),
            (r"\}", "punctuation.bracket"),
            ("/", "punctuation.delimiter"),
            ("p", "keyword"),
        ]
    );
}

#[test]
fn a_sed_shebang_can_select_extended_grouping() {
    assert_eq!(
        captures(Sed, "#!/usr/bin/env -S sed -Enf\n/(猫)+/p"),
        [
            ("#!/usr/bin/env -S sed -Enf", "comment"),
            ("/", "punctuation.delimiter"),
            ("(", "punctuation.bracket"),
            ("猫", "string.regexp"),
            (")", "punctuation.bracket"),
            ("+", "operator"),
            ("/", "punctuation.delimiter"),
            ("p", "keyword"),
        ]
    );
    assert_eq!(
        captures(Sed, "/(猫)+/p")[1..5],
        [
            ("(", "string.regexp"),
            ("猫", "string.regexp"),
            (")", "string.regexp"),
            ("+", "string.regexp"),
        ]
    );
}

#[test]
fn wildcards_and_shorthand_classes_are_also_regex_operators() {
    assert_eq!(
        captures(Sed, r"/./s/\w[.]\././"),
        [
            ("/", "punctuation.delimiter"),
            (".", "operator"),
            (".", "character.special"),
            ("/", "punctuation.delimiter"),
            ("s", "keyword"),
            ("/", "punctuation.delimiter"),
            (r"\w", "operator"),
            (r"\w", "character.special"),
            ("[", "punctuation.bracket"),
            (".", "string.regexp"),
            ("]", "punctuation.bracket"),
            (r"\.", "string.escape"),
            ("/", "punctuation.delimiter"),
            (".", "string"),
            ("/", "punctuation.delimiter"),
        ]
    );
}

#[test]
fn basic_anchors_only_apply_at_branch_boundaries() {
    assert_eq!(
        captures(Sed, r"/^a$b\|^x^$/p"),
        [
            ("/", "punctuation.delimiter"),
            ("^", "operator"),
            ("a", "string.regexp"),
            ("$", "string.regexp"),
            ("b", "string.regexp"),
            (r"\|", "operator"),
            ("^", "operator"),
            ("x", "string.regexp"),
            ("^", "string.regexp"),
            ("$", "operator"),
            ("/", "punctuation.delimiter"),
            ("p", "keyword"),
        ]
    );
}

#[test]
fn transliteration_uses_character_lists_not_substitution_references() {
    let chars = "string.other.characters.sed";
    assert_eq!(
        stacks(Sed, r"y#a\#&#B&x#"),
        [
            ("y", vec![ROOT, COMMAND]),
            ("#", vec![ROOT, DELIMITER]),
            ("a", vec![ROOT, chars]),
            (r"\#", vec![ROOT, chars, "constant.character.escape.sed"]),
            ("&", vec![ROOT, chars]),
            ("#", vec![ROOT, DELIMITER]),
            ("B&x", vec![ROOT, chars]),
            ("#", vec![ROOT, DELIMITER]),
        ]
    );
}

#[test]
fn labels_and_comments_end_at_their_own_boundaries() {
    let source = "#n first\r\n:again;t again; #n next";
    assert_eq!(
        captures(Sed, source),
        [
            ("#n", "keyword.directive"),
            (" first", "comment"),
            (":", "keyword"),
            ("again", "label"),
            (";", "punctuation.delimiter"),
            ("t", "keyword"),
            ("again", "label"),
            (";", "punctuation.delimiter"),
            ("#n next", "comment")
        ]
    );
    let comment = "comment.line.number-sign.sed";
    let hash = "punctuation.definition.comment.sed";
    let end = "punctuation.terminator.command.sed";
    let label = "entity.name.label.sed";
    assert_eq!(
        stacks(Sed, source),
        [
            ("#", vec![ROOT, comment, hash]),
            ("n first", vec![ROOT, comment]),
            (":", vec![ROOT, "punctuation.definition.label.sed"]),
            ("again", vec![ROOT, label]),
            (";", vec![ROOT, end]),
            ("t", vec![ROOT, "keyword.control.branch.sed"]),
            (" ", vec![ROOT]),
            ("again", vec![ROOT, label]),
            (";", vec![ROOT, end]),
            (" ", vec![ROOT, comment]),
            ("#", vec![ROOT, comment, hash]),
            ("n next", vec![ROOT, comment]),
        ]
    );
}

#[test]
fn semicolons_and_hashes_in_multiline_text_and_filenames_are_data() {
    let source = "a\\\r\n你好; #1\\\r\nthere\nw x;#y\ns///w 日 志;p\np";
    assert_eq!(
        captures(Sed, source),
        [
            ("a", "keyword"),
            ("\\\r\n", "punctuation.special"),
            ("你好; #1", "string"),
            ("\\\r\n", "punctuation.special"),
            ("there", "string"),
            ("w", "keyword"),
            ("x;#y", "string.special.path"),
            ("s", "keyword"),
            ("/", "punctuation.delimiter"),
            ("/", "punctuation.delimiter"),
            ("/", "punctuation.delimiter"),
            ("w", "keyword.modifier"),
            ("日 志;p", "string.special.path"),
            ("p", "keyword"),
        ]
    );
}

#[test]
fn unfinished_patterns_and_replacements_recover_on_the_next_line() {
    let source = "s/[壱\r\ns/猫/\\\r\n&\n$p";
    super::check_prefixes(Sed, source);
    let tokens = captures(Sed, source);
    assert!(tokens.ends_with(&[
        ("\\\r\n", "punctuation.special"),
        ("&", "string.special.symbol"),
        ("$", "constant.builtin"),
        ("p", "keyword"),
    ]));
}
