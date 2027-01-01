//! NeoCMake 1.0.0 (k0tran/zed_neocmake, languages/cmake/highlights.scm).
//! A variable name spans any nested references. The builtin rule applies
//! only to a complete name, never to a dynamic prefix.

use super::{CMake, Command, Kind, Part};

pub(super) fn zed(_: CMake, part: Part<'_>) -> Option<Kind> {
    Some(match part {
        Part::Command(
            Command::Condition
            | Command::Else
            | Command::While
            | Command::Foreach
            | Command::EndLoop
            | Command::LoopJump
            | Command::Return,
        ) => Kind::Control,
        Part::Command(Command::Definition | Command::EndDefinition) => Kind::DefinitionKeyword,
        Part::Command(Command::Block) => Kind::Keyword,
        Part::Command(Command::Other | Command::Extended | Command::FindArgs) => return None,
        Part::Command(_) => Kind::Builtin,
        Part::Identifier | Part::Invocation => Kind::Function,
        Part::Definition => Kind::Definition,
        Part::Open(_) | Part::Close(_) => Kind::Bracket,
        Part::Argument(_, text, _) => return argument(text),
        Part::OptionKeyword => Kind::Keyword,
        Part::LineComment | Part::BracketComment => Kind::Comment,
        Part::BracketArgument | Part::BracketBody | Part::Quoted => Kind::String,
        Part::Escape => Kind::Escape,
        Part::Special => Kind::Special,
        Part::VariableName => Kind::Property,
        Part::VariableWord(_, word) if builtin_variable(word) => Kind::Variable,
        _ => return None,
    })
}

#[rustfmt::skip]
fn argument(text: &str) -> Option<Kind> {
    let kind = match text {
        "ALIAS" | "AUTHOR_WARNING" | "CHECK_FAIL" | "CHECK_PASS" | "CHECK_START"
        | "COMPONENTS" | "CONFIG" | "DEBUG" | "DEPRECATION" | "EXCLUDE_FROM_ALL"
        | "FATAL_ERROR" | "GLOBAL" | "IMPORTED" | "INTERFACE" | "MACOSX_BUNDLE" | "MODULE"
        | "NOTICE" | "NO_MODULE" | "OBJECT" | "OPTIONAL_COMPONENTS" | "PRIVATE" | "PUBLIC"
        | "QUIET" | "REQUIRED" | "SEND_ERROR" | "SHARED" | "STATIC" | "STATUS" | "TRACE"
        | "VERBOSE" | "WARNING" | "WIN32" => Kind::Constant,
        "FALSE" | "NO" | "OFF" | "ON" | "TRUE" | "YES" => Kind::Boolean,
        "AND" | "COMMAND" | "DEFINED" | "EQUAL" | "EXISTS" | "GREATER" | "GREATER_EQUAL"
        | "IN_LIST" | "IS_ABSOLUTE" | "IS_DIRECTORY" | "IS_SYMLINK" | "LESS" | "LESS_EQUAL"
        | "MATCHES" | "NOT" | "OR" | "POLICY" | "STREQUAL" | "STRGREATER" | "STRGREATER_EQUAL"
        | "STRLESS" | "STRLESS_EQUAL" | "TARGET" | "TEST" | "VERSION_EQUAL"
        | "VERSION_GREATER" | "VERSION_GREATER_EQUAL" | "VERSION_LESS"
        | "VERSION_LESS_EQUAL" => Kind::Operator,
        "APPEND" | "APPEND_STRING" | "ARCHIVE" | "BOOL" | "BRIEF_DOCS" | "BUILD_INTERFACE"
        | "BUNDLE" | "CACHE" | "CHMOD" | "COMPILE_FEATURES" | "COMPILE_LANGUAGE" | "COMPONENT"
        | "CONFIGURATIONS" | "COPY" | "CXX_COMPILER_ID" | "C_COMPILER_ID" | "DESCRIPTION"
        | "DESTINATION" | "DIRECTORY" | "DOWNLOAD" | "EXPORT" | "FILEPATH" | "FILES"
        | "FILE_SET" | "FORCE" | "FRAMEWORK" | "FULL_DOCS" | "GENERATE" | "GLOB"
        | "GLOB_RECURSE" | "HOMEPAGE_URL" | "IN" | "INCLUDES" | "INHERITED"
        | "INSTALL_INTERFACE" | "INTERNAL" | "ITEMS" | "LANGUAGES" | "LIBRARY" | "LISTS"
        | "MAKE_DIRECTORY" | "NAMESPACE" | "OPTIONAL" | "PARENT_SCOPE" | "PATH"
        | "PERMISSIONS" | "PLATFORM_ID" | "PROGRAMS" | "PROPERTIES" | "PROPERTY" | "RANGE"
        | "READ" | "REMOVE" | "RENAME" | "RUNTIME" | "STRING" | "TARGETS" | "TARGET_FILE"
        | "TARGET_FILE_DIR" | "TARGET_FILE_NAME" | "TARGET_PROPERTY" | "TOUCH" | "UPLOAD"
        | "VERSION" | "WRITE" | "ZIP_LISTS" => Kind::Keyword,
        _ if setting(text) => Kind::Type,
        _ if number(text) => Kind::Number,
        _ => return None,
    };
    Some(kind)
}

// A dotted version such as 3.25.1 isn't a single number.
fn number(text: &str) -> bool {
    let (integer, fraction) = text.split_once('.').unwrap_or((text, ""));
    !integer.is_empty()
        && integer
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
}

#[rustfmt::skip]
fn setting(word: &str) -> bool {
    matches!(word,
        "BUILD_TESTING" | "CMAKE_ARCHIVE_OUTPUT_DIRECTORY" | "CMAKE_AUTOMOC" | "CMAKE_AUTORCC"
        | "CMAKE_AUTOUIC" | "CMAKE_BINARY_DIR" | "CMAKE_BUILD_TYPE"
        | "CMAKE_CONFIGURATION_TYPES" | "CMAKE_CURRENT_BINARY_DIR" | "CMAKE_CURRENT_LIST_DIR"
        | "CMAKE_CURRENT_SOURCE_DIR" | "CMAKE_CXX_COMPILER" | "CMAKE_CXX_COMPILER_ID"
        | "CMAKE_CXX_COMPILER_VERSION" | "CMAKE_CXX_EXTENSIONS" | "CMAKE_CXX_FLAGS"
        | "CMAKE_CXX_STANDARD" | "CMAKE_CXX_STANDARD_REQUIRED" | "CMAKE_C_COMPILER"
        | "CMAKE_C_COMPILER_ID" | "CMAKE_C_COMPILER_VERSION" | "CMAKE_C_EXTENSIONS"
        | "CMAKE_C_FLAGS" | "CMAKE_C_STANDARD" | "CMAKE_C_STANDARD_REQUIRED"
        | "CMAKE_DEBUG_POSTFIX" | "CMAKE_EXE_LINKER_FLAGS" | "CMAKE_EXPORT_COMPILE_COMMANDS"
        | "CMAKE_INSTALL_BINDIR" | "CMAKE_INSTALL_INCLUDEDIR" | "CMAKE_INSTALL_LIBDIR"
        | "CMAKE_INSTALL_PREFIX" | "CMAKE_INSTALL_RPATH" | "CMAKE_LIBRARY_OUTPUT_DIRECTORY"
        | "CMAKE_MACOSX_RPATH" | "CMAKE_MODULE_PATH" | "CMAKE_POSITION_INDEPENDENT_CODE"
        | "CMAKE_PREFIX_PATH" | "CMAKE_RUNTIME_OUTPUT_DIRECTORY" | "CMAKE_SHARED_LINKER_FLAGS"
        | "CMAKE_SOURCE_DIR" | "CMAKE_VERBOSE_MAKEFILE" | "PROJECT_BINARY_DIR"
        | "PROJECT_NAME" | "PROJECT_SOURCE_DIR" | "PROJECT_VERSION"
    )
}

#[rustfmt::skip]
fn builtin_variable(word: &str) -> bool {
    match word {
        "ANDROID" | "APPLE" | "ARGC" | "ARGN" | "ARGV" | "ARGV0" | "ARGV1" | "ARGV2" | "ARGV3"
        | "ARGV4" | "ARGV5" | "ARGV6" | "ARGV7" | "ARGV8" | "ARGV9" | "CACHE"
        | "CMAKE_BUILD_WITH_INSTALL_RPATH" | "CMAKE_COLOR_MAKEFILE" | "CMAKE_CROSSCOMPILING"
        | "CMAKE_CTEST_COMMAND" | "CMAKE_CURRENT_FUNCTION" | "CMAKE_CURRENT_FUNCTION_LIST_DIR"
        | "CMAKE_CURRENT_FUNCTION_LIST_FILE" | "CMAKE_CURRENT_FUNCTION_LIST_LINE"
        | "CMAKE_CURRENT_LIST_FILE" | "CMAKE_CURRENT_LIST_LINE" | "CMAKE_CXX_FLAGS_DEBUG"
        | "CMAKE_CXX_FLAGS_MINSIZEREL" | "CMAKE_CXX_FLAGS_RELEASE"
        | "CMAKE_CXX_FLAGS_RELWITHDEBINFO" | "CMAKE_C_FLAGS_DEBUG"
        | "CMAKE_C_FLAGS_MINSIZEREL" | "CMAKE_C_FLAGS_RELEASE"
        | "CMAKE_C_FLAGS_RELWITHDEBINFO" | "CMAKE_FIND_ROOT_PATH"
        | "CMAKE_FIND_ROOT_PATH_MODE_INCLUDE" | "CMAKE_FIND_ROOT_PATH_MODE_LIBRARY"
        | "CMAKE_FIND_ROOT_PATH_MODE_PACKAGE" | "CMAKE_FIND_ROOT_PATH_MODE_PROGRAM"
        | "CMAKE_GENERATOR" | "CMAKE_GENERATOR_PLATFORM" | "CMAKE_GENERATOR_TOOLSET"
        | "CMAKE_HOST_SYSTEM" | "CMAKE_HOST_SYSTEM_NAME" | "CMAKE_HOST_SYSTEM_PROCESSOR"
        | "CMAKE_HOST_SYSTEM_VERSION" | "CMAKE_INCLUDE_CURRENT_DIR"
        | "CMAKE_INCLUDE_CURRENT_DIR_IN_INTERFACE" | "CMAKE_INSTALL_DATADIR"
        | "CMAKE_INSTALL_RPATH_USE_LINK_PATH" | "CMAKE_MAJOR_VERSION" | "CMAKE_MAKE_PROGRAM"
        | "CMAKE_MINOR_VERSION" | "CMAKE_MODULE_LINKER_FLAGS" | "CMAKE_PARENT_LIST_FILE"
        | "CMAKE_PATCH_VERSION" | "CMAKE_POLICY_DEFAULT_CMP0077" | "CMAKE_SIZEOF_VOID_P"
        | "CMAKE_SKIP_BUILD_RPATH" | "CMAKE_SKIP_RPATH" | "CMAKE_STATIC_LINKER_FLAGS"
        | "CMAKE_SYSTEM" | "CMAKE_SYSTEM_NAME" | "CMAKE_SYSTEM_PROCESSOR"
        | "CMAKE_SYSTEM_VERSION" | "CMAKE_VERSION" | "CYGWIN" | "IOS" | "LINUX" | "MINGW"
        | "MSVC" | "PROJECT_DESCRIPTION" | "PROJECT_HOMEPAGE_URL" | "PROJECT_VERSION_MAJOR"
        | "PROJECT_VERSION_MINOR" | "PROJECT_VERSION_PATCH" | "PROJECT_VERSION_TWEAK" | "UNIX"
        | "WIN32" => true,
        _ => setting(word),
    }
}
