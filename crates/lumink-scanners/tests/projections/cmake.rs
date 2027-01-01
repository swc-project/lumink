use super::{captures, stacks};
use lumink_scanners::cmake::CMake;

const ROOT: &str = "source.cmake";
const BUILTIN: &str = "support.function.cmake";
const OPEN: &str = "punctuation.section.arguments.begin.cmake";
const CLOSE: &str = "punctuation.section.arguments.end.cmake";
const BARE: &str = "string.unquoted.cmake";
const OTHER: &str = "keyword.other.cmake";
const STRING: &str = "string.quoted.double.cmake";
const VARIABLE: &str = "variable.other.cmake";
const START: &str = "punctuation.section.variable.begin.cmake";
const END: &str = "punctuation.section.variable.end.cmake";

#[test]
fn command_names_are_case_insensitive_and_arguments_do_not_start_commands() {
    // NeoCMake has overlapping normal_command and identifier captures.
    let source =
        "function(tool src)\n  SET(CMAKE_CXX_STANDARD 20)\nendfunction()\ntool(set include)";
    assert_eq!(
        captures(CMake, source),
        [
            ("function", "keyword.function"),
            ("(", "punctuation.bracket"),
            ("tool", "function.definition"),
            (")", "punctuation.bracket"),
            ("SET", "function.builtin"),
            ("SET", "function"),
            ("SET", "function"),
            ("(", "punctuation.bracket"),
            ("CMAKE_CXX_STANDARD", "type"),
            ("20", "number"),
            (")", "punctuation.bracket"),
            ("endfunction", "keyword.function"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
            ("tool", "function"),
            ("tool", "function"),
            ("(", "punctuation.bracket"),
            (")", "punctuation.bracket"),
        ]
    );
    assert_eq!(
        stacks(CMake, "SET(CMAKE_CXX_STANDARD 20)"),
        [
            ("SET", vec![ROOT, BUILTIN]),
            ("(", vec![ROOT, OPEN]),
            (
                "CMAKE_CXX_STANDARD",
                vec![ROOT, "support.type.variable.cmake"]
            ),
            (" 20", vec![ROOT]),
            (")", vec![ROOT, CLOSE]),
        ]
    );
}

#[test]
fn argument_vocabulary_preserves_spelling_and_property_suffixes() {
    let property = "support.type.property.cmake";
    let known = "support.type.variable.cmake";
    let src = "function(build name NAME Name On)\nendfunction()\n\
               emit(CMAKE_Fortran_FORMAT Fortran_FORMAT fortran_format)\n\
               set_target_properties(lib PROPERTIES OUTPUT_NAME_Debug output_name IMPORTED_LOCATION path)";
    let runs = stacks(CMake, src);
    for text in ["name", "Name", "fortran_format", "output_name"] {
        assert!(runs.contains(&(text, vec![ROOT, BARE])), "{text}");
    }
    for text in [
        "NAME",
        "Fortran_FORMAT",
        "OUTPUT_NAME_Debug",
        "IMPORTED_LOCATION",
    ] {
        assert!(runs.contains(&(text, vec![ROOT, property])), "{text}");
    }
    assert!(runs.contains(&("CMAKE_Fortran_FORMAT", vec![ROOT, known])));
    assert!(runs.contains(&("On", vec![ROOT, "constant.language.boolean.cmake"])));
}

#[test]
fn external_project_property_lookup_alone_folds_option_names() {
    let src = "ExternalProject_Get_Property(lib source_dir)\nExternalProject_Add(lib source_dir SOURCE_DIR)";
    let runs = stacks(CMake, src);
    assert!(runs.contains(&("source_dir", vec![ROOT, OTHER])));
    assert!(runs.contains(&("lib source_dir ", vec![ROOT])));
    assert!(runs.contains(&("SOURCE_DIR", vec![ROOT, OTHER])));
}

#[test]
fn nested_references_keep_the_outer_name_open() {
    let source = r#"set(X "${pre_${i}}:$ENV{HOME}:$CACHE{x}")"#;
    assert_eq!(
        stacks(CMake, source),
        [
            ("set", vec![ROOT, BUILTIN]),
            ("(", vec![ROOT, OPEN]),
            ("X ", vec![ROOT]),
            ("\"", vec![ROOT, STRING]),
            ("${", vec![ROOT, STRING, VARIABLE, START]),
            ("pre_", vec![ROOT, STRING, VARIABLE]),
            ("${", vec![ROOT, STRING, VARIABLE, VARIABLE, START]),
            ("i", vec![ROOT, STRING, VARIABLE, VARIABLE]),
            ("}", vec![ROOT, STRING, VARIABLE, VARIABLE, END]),
            ("}", vec![ROOT, STRING, VARIABLE, END]),
            (":", vec![ROOT, STRING]),
            ("$ENV{HOME}", vec![ROOT, STRING, "variable.other.env.cmake"]),
            (":", vec![ROOT, STRING]),
            (
                "$CACHE{x}",
                vec![ROOT, STRING, "variable.other.cache.cmake"]
            ),
            ("\"", vec![ROOT, STRING]),
            (")", vec![ROOT, CLOSE]),
        ]
    );
    assert_eq!(
        captures(CMake, r#"set(x "${p_${PROJECT_NAME}}")"#),
        [
            ("set", "function.builtin"),
            ("set", "function"),
            ("set", "function"),
            ("(", "punctuation.bracket"),
            (r#""${p_${PROJECT_NAME}}""#, "string"),
            ("$", "punctuation.special"),
            ("{", "punctuation.special"),
            ("p_${PROJECT_NAME}", "property"),
            ("$", "punctuation.special"),
            ("{", "punctuation.special"),
            ("PROJECT_NAME", "property"),
            ("PROJECT_NAME", "variable.builtin"),
            ("}", "punctuation.special"),
            ("}", "punctuation.special"),
            (")", "punctuation.bracket"),
        ]
    );
}

#[test]
fn generator_expressions_retain_their_own_scope_at_each_level() {
    let genex = "meta.generator-expression.cmake";
    let open = "punctuation.definition.generator-expression.begin.cmake";
    let close = "punctuation.definition.generator-expression.end.cmake";
    let name = "keyword.other.generator-expression.cmake";
    let source = "target_link_libraries(a PRIVATE $<$<CONFIG:Debug>:${lib}>)";
    assert_eq!(
        stacks(CMake, source),
        [
            ("target_link_libraries", vec![ROOT, BUILTIN]),
            ("(", vec![ROOT]),
            ("a", vec![ROOT, BARE]),
            (" ", vec![ROOT]),
            ("PRIVATE", vec![ROOT, "support.type.property.cmake"]),
            (" ", vec![ROOT]),
            ("$<", vec![ROOT, genex, open]),
            ("$<", vec![ROOT, genex, genex, open]),
            ("CONFIG", vec![ROOT, genex, genex, name]),
            (":", vec![ROOT, genex, genex]),
            ("Debug", vec![ROOT, genex, genex, name]),
            (">", vec![ROOT, genex, genex, close]),
            (":", vec![ROOT, genex]),
            ("${", vec![ROOT, genex, VARIABLE, START]),
            ("lib", vec![ROOT, genex, VARIABLE]),
            ("}", vec![ROOT, genex, VARIABLE, END]),
            (">", vec![ROOT, genex, close]),
            (")", vec![ROOT]),
        ]
    );
}

#[test]
fn bracket_arguments_and_comments_require_the_exact_closing_delimiter() {
    let source = "#[=[${v} ]] ]=]\r\nmessage(STATUS [==[\n  # \\n ${x} ]=]==]) # end";
    assert_eq!(
        captures(CMake, source),
        [
            ("#[=[${v} ]] ]=]", "comment"),
            ("message", "function.builtin"),
            ("message", "function"),
            ("message", "function"),
            ("(", "punctuation.bracket"),
            ("STATUS", "constant"),
            ("[==[\n  # \\n ${x} ]=]==]", "string"),
            ("# \\n ${x} ]=", "string"),
            (")", "punctuation.bracket"),
            ("# end", "comment"),
        ]
    );
    let block = "comment.block.bracket.cmake";
    let param = "variable.parameter.cmake";
    let line = "comment.line.number-sign.cmake";
    assert_eq!(
        stacks(CMake, source),
        [
            (
                "#[=[",
                vec![ROOT, block, "punctuation.definition.comment.begin.cmake"]
            ),
            ("${v} ]] ", vec![ROOT, block]),
            (
                "]=]",
                vec![ROOT, block, "punctuation.definition.comment.end.cmake"]
            ),
            ("message", vec![ROOT, BUILTIN]),
            ("(", vec![ROOT, OPEN]),
            ("STATUS", vec![ROOT, OTHER]),
            (" ", vec![ROOT]),
            (
                "[==[",
                vec![ROOT, param, "punctuation.definition.string.begin.cmake"]
            ),
            ("  # \\n ${x} ]=", vec![ROOT, param]),
            (
                "]==]",
                vec![ROOT, param, "punctuation.definition.string.end.cmake"]
            ),
            (")", vec![ROOT, CLOSE]),
            (" ", vec![ROOT]),
            ("#", vec![ROOT, line]),
            (" end", vec![ROOT, line, "comment.line.cmake"]),
        ]
    );
}

#[test]
fn conditions_and_ordinary_arguments_use_different_vocabularies() {
    let operator = "keyword.operator.cmake";
    let known = "support.type.variable.cmake";
    assert_eq!(
        stacks(CMake, "if((WIN32 OR UNIX) AND NOT X)"),
        [
            ("if", vec![ROOT, "keyword.control.conditional.cmake"]),
            ("(", vec![ROOT, OPEN]),
            ("(", vec![ROOT]),
            ("WIN32", vec![ROOT, known]),
            (" ", vec![ROOT]),
            ("OR", vec![ROOT, operator]),
            (" ", vec![ROOT]),
            ("UNIX", vec![ROOT, known]),
            (") ", vec![ROOT]),
            ("AND", vec![ROOT, operator]),
            (" ", vec![ROOT]),
            ("NOT", vec![ROOT, operator]),
            (" X", vec![ROOT]),
            (")", vec![ROOT, CLOSE]),
        ]
    );
    assert_eq!(
        stacks(CMake, "add_library(STATIC STATIC src/set.cpp)"),
        [
            ("add_library", vec![ROOT, BUILTIN]),
            ("(", vec![ROOT, OPEN]),
            ("STATIC", vec![ROOT, BARE]),
            (" ", vec![ROOT]),
            ("STATIC", vec![ROOT, OTHER]),
            (" ", vec![ROOT]),
            ("src/set.cpp", vec![ROOT, BARE]),
            (")", vec![ROOT, CLOSE]),
        ]
    );
}

#[test]
fn escaped_separators_never_change_command_or_comment_state() {
    let text = "set(x 2.04 2.04.1 \\# \\( \\) \\\" a\\;b \"\\${no}\\n\") # ok";
    assert_eq!(
        captures(CMake, text),
        [
            ("set", "function.builtin"),
            ("set", "function"),
            ("set", "function"),
            ("(", "punctuation.bracket"),
            ("2.04", "number"),
            ("\\#", "string.escape"),
            ("\\(", "string.escape"),
            ("\\)", "string.escape"),
            ("\\\"", "string.escape"),
            ("\\;", "string.escape"),
            ("\"\\${no}\\n\"", "string"),
            ("\\$", "string.escape"),
            ("\\n", "string.escape"),
            (")", "punctuation.bracket"),
            ("# ok", "comment"),
        ]
    );
    let runs = stacks(CMake, text);
    assert_eq!(
        runs.last(),
        Some(&(
            " ok",
            vec![ROOT, "comment.line.number-sign.cmake", "comment.line.cmake"]
        ))
    );
    assert!(runs.contains(&("\\#", vec![ROOT, "constant.character.escape.cmake"])));
}

#[test]
fn list_separators_and_make_placeholders_stay_literal() {
    let source = r#"emit(a;b "x;y" \; -DNAME=$(NAME))"#;
    assert_eq!(
        captures(CMake, source),
        [
            ("emit", "function"),
            ("emit", "function"),
            ("(", "punctuation.bracket"),
            ("\"x;y\"", "string"),
            ("\\;", "string.escape"),
            (")", "punctuation.bracket"),
        ]
    );
    assert!(stacks(CMake, source).contains(&("-DNAME=$(NAME)", vec![ROOT, BARE])));
}

#[test]
fn recover_at_quote_or_command_boundary_and_tolerate_truncated_input() {
    let source = "set(x \"$<JOIN:${遗漏\")\r\nmessage(STATUS 你好)";
    assert!(stacks(CMake, source).contains(&("message", vec![ROOT, BUILTIN])));
    let example =
        "function(某甲)\n#[==[文]]]==]\r\nset(x \"$<BOOL:${v_${k}}>\\🎯\")\nendfunction()";
    super::check_prefixes(CMake, example);
    let equals = "=".repeat(256);
    let block = format!("#[{equals}[\\#]{equals}]");
    assert_eq!(captures(CMake, &block), [(block.as_str(), "comment")]);
    for pattern in ["${", "$<", "("] {
        let input = pattern.repeat(1000);
        captures(CMake, &input);
        stacks(CMake, &input);
    }
}
