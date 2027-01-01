//! Commands choose the argument vocabulary. Expansion and quoting rules
//! are shared by all commands, including user-defined functions.

mod scan;
mod vscode;
mod zed;

use crate::{ascii, projection::Scopes};
use scan::scan;
use vscode::vscode;
use zed::zed;

crate::languages! {
    /// CMake build descriptions and scripts, including `CMakeLists.txt`.
    ///
    /// Highlights variable references and generator expressions syntactically,
    /// without evaluating a build or expanding the CMake cache.
    struct CMake => "cmake";
}

fn root(_: CMake) -> Scopes {
    &["source.cmake"]
}

crate::captures! {
    Comment => "comment",
    String => "string",
    Escape => "string.escape",
    Property => "property",
    Special => "punctuation.special",
    Bracket => "punctuation.bracket",
    Number => "number",
    Control => "keyword.control",
    DefinitionKeyword => "keyword.function",
    Keyword => "keyword",
    Definition => "function.definition",
    Builtin => "function.builtin",
    Function => "function",
    Constant => "constant",
    Boolean => "boolean",
    Operator => "keyword.operator",
    Type => "type",
    Variable => "variable.builtin",
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Condition,
    Else,
    While,
    Foreach,
    EndLoop,
    LoopJump,
    Return,
    Definition,
    EndDefinition,
    Block,
    List,
    String,
    Message,
    Project,
    Target,
    Set,
    Install,
    FindArgs,
    External,
    ExternalProperty,
    Property,
    TargetProperties,
    Builtin,
    // Standard modules recognized by NeoCMake and additional built-ins
    // from the CMake Tools vocabulary have different editor projections.
    Module,
    Extended,
    Other,
}

impl Command {
    #[rustfmt::skip]
    fn parse(name: &str) -> Self {
        // Command names are case-insensitive in cmake-language(7), even
        // where an editor query happens to list just one spelling.
        // Only identifiers followed by '(' are commands. Preserve the
        // spelling of arguments and variable references.
        match ascii::lowercase(name, &mut [0; 48]).unwrap_or_default() {
            "if" | "elseif" => Self::Condition,
            "else" | "endif" => Self::Else,
            "while" => Self::While,
            "foreach" => Self::Foreach,
            "endwhile" | "endforeach" => Self::EndLoop,
            "break" | "continue" => Self::LoopJump,
            "return" => Self::Return,
            "function" | "macro" => Self::Definition,
            "endfunction" | "endmacro" => Self::EndDefinition,
            "block" | "endblock" => Self::Block,
            "list" => Self::List,
            "string" => Self::String,
            "message" => Self::Message,
            "project" => Self::Project,
            "add_library" | "add_executable" => Self::Target,
            "set" | "unset" => Self::Set,
            "install" => Self::Install,
            "find_package_handle_standard_args" | "find_package_check_version" => Self::FindArgs,
            "fetchcontent_declare" | "fetchcontent_makeavailable" | "fetchcontent_populate"
            | "fetchcontent_getproperties" | "fetchcontent_setpopulated"
            | "externalproject_add" | "externalproject_add_step"
            | "externalproject_add_steptargets" | "externalproject_add_stepdependencies" => Self::External,
            "externalproject_get_property" => Self::ExternalProperty,
            "set_target_properties" => Self::TargetProperties,
            "set_property" | "get_property" | "define_property"
            | "set_source_files_properties" | "get_target_property" | "set_tests_properties"
            | "get_test_property" | "set_directory_properties" | "get_directory_property" => Self::Property,
            "add_compile_definitions" | "add_compile_options" | "add_custom_command"
            | "add_custom_target" | "add_dependencies" | "add_link_options"
            | "add_subdirectory" | "add_test" | "aux_source_directory"
            | "cmake_host_system_information" | "cmake_language" | "cmake_minimum_required"
            | "cmake_parse_arguments" | "cmake_path" | "cmake_policy" | "configure_file"
            | "ctest_build" | "ctest_configure" | "ctest_coverage" | "ctest_memcheck"
            | "ctest_start" | "ctest_submit" | "ctest_test" | "ctest_upload"
            | "enable_language" | "enable_testing" | "execute_process" | "export" | "file"
            | "find_file" | "find_library" | "find_package" | "find_path" | "find_program"
            | "get_cmake_property" | "get_filename_component" | "get_source_file_property"
            | "include" | "include_directories" | "include_guard" | "link_directories"
            | "link_libraries" | "mark_as_advanced" | "math" | "option" | "separate_arguments"
            | "source_group" | "target_compile_definitions" | "target_compile_features"
            | "target_compile_options" | "target_include_directories"
            | "target_link_directories" | "target_link_libraries" | "target_link_options"
            | "target_precompile_headers" | "target_sources" | "try_compile" | "try_run"
            | "variable_watch" | "write_file" => Self::Builtin,
            "add_definitions" | "build_command" | "build_name" | "cmake_file_api"
            | "cmake_pkg_config" | "create_test_sourcelist" | "ctest_empty_binary_directory"
            | "ctest_read_custom_files" | "ctest_run_script" | "ctest_sleep" | "ctest_update"
            | "exec_program" | "export_library_dependencies" | "fltk_wrap_ui"
            | "include_external_msproject" | "include_regular_expression" | "install_files"
            | "install_programs" | "install_targets" | "load_cache" | "load_command"
            | "make_directory" | "output_required_files" | "qt_wrap_cpp" | "qt_wrap_ui"
            | "remove" | "remove_definitions" | "site_name" | "subdir_depends" | "subdirs"
            | "use_mangled_mesa" | "utility_source" | "variable_requires" => Self::Extended,
            "cmake_dependent_option" | "cmake_print_properties" | "cmake_print_variables"
            | "cpack_add_component" | "cpack_add_component_group" | "cpack_add_install_type"
            | "cpack_configure_downloads" => Self::Module,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy)]
enum Reference {
    Normal,
    Env,
    Cache,
}

#[derive(Clone, Copy)]
enum Part<'src> {
    Command(Command),
    Invocation,
    Identifier,
    Definition,
    Open(Command),
    Close(Command),
    Argument(Command, &'src str, bool),
    OptionKeyword,
    Text(Command),
    LineComment,
    CommentBody,
    BracketComment,
    CommentOpen,
    CommentClose,
    BracketArgument,
    BracketBody,
    StringOpen,
    StringClose,
    Quoted,
    Escape,
    Variable(Reference),
    VariableBegin,
    VariableName,
    VariableWord(Reference, &'src str),
    VariableEnd,
    Special,
    Generator,
    GeneratorBegin,
    GeneratorEnd,
    GeneratorWord,
}
