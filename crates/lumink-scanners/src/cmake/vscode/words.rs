//! CMake Tools tests known variables and options within their command
//! context. Match complete words so filenames and target paths do not
//! acquire scopes just because a path segment happens to be a keyword.

use super::{Command, Scopes};
use crate::ascii;

const VARIABLE: Scopes = &["support.type.variable.cmake"];
const PROPERTY: Scopes = &["support.type.property.cmake"];
const OPERATOR: Scopes = &["keyword.operator.cmake"];

pub(super) fn variable(word: &str) -> Scopes {
    if known(word) { VARIABLE } else { &[] }
}

pub(super) fn argument(cmd: Command, word: &str, first: bool) -> Scopes {
    if ascii::word_len(word.as_bytes()) != word.len() {
        return cmd.text();
    }
    let property_command = matches!(cmd, Command::Property | Command::TargetProperties);
    if property_command {
        if option(cmd, word) {
            return &["keyword.other.cmake"];
        }
        if property(word, true) {
            return PROPERTY;
        }
    }
    if known(word) {
        return VARIABLE;
    }
    if matches!(
        ascii::lowercase(word, &mut [0; 5]),
        Some("true" | "false" | "on" | "off" | "yes" | "no")
    ) {
        return &["constant.language.boolean.cmake"];
    }
    if !cmd.scoped() {
        return fallback(word);
    }
    if cmd == Command::Target && first {
        return cmd.text();
    }
    if matches!(cmd, Command::Condition | Command::Foreach | Command::While)
        && matches!(
            word,
            "AND"
                | "COMMAND"
                | "DEFINED"
                | "EQUAL"
                | "EXISTS"
                | "GREATER"
                | "GREATER_EQUAL"
                | "IN_LIST"
                | "IS_ABSOLUTE"
                | "IS_DIRECTORY"
                | "IS_NEWER_THAN"
                | "IS_SYMLINK"
                | "LESS"
                | "LESS_EQUAL"
                | "MATCHES"
                | "NOT"
                | "OR"
                | "PATH_EQUAL"
                | "POLICY"
                | "STREQUAL"
                | "STRGREATER"
                | "STRGREATER_EQUAL"
                | "STRLESS"
                | "STRLESS_EQUAL"
                | "TARGET"
                | "TEST"
                | "VERSION_EQUAL"
                | "VERSION_GREATER"
                | "VERSION_GREATER_EQUAL"
                | "VERSION_LESS"
                | "VERSION_LESS_EQUAL"
        )
    {
        return OPERATOR;
    }
    if !property_command && option(cmd, word) {
        return &["keyword.other.cmake"];
    }
    if cmd == Command::Project
        && matches!(
            word,
            "ASM"
                | "ASM_MARMASM"
                | "ASM_MASM"
                | "ASM_NASM"
                | "C"
                | "CSharp"
                | "CUDA"
                | "CXX"
                | "Fortran"
                | "HIP"
                | "ISPC"
                | "Java"
                | "NONE"
                | "OBJC"
                | "OBJCXX"
                | "Swift"
        )
    {
        return &["constant.language.cmake"];
    }
    cmd.text()
}

#[rustfmt::skip]
fn known(word: &str) -> bool {
    if word.ends_with("_BINARY_DIR") || word.ends_with("_SOURCE_DIR") {
        return true;
    }
    let Some(rest) = word.strip_prefix("CMAKE_") else {
        return matches!(
            word,
            "ANDROID" | "APPLE" | "BORLAND" | "BUILD_SHARED_LIBS" | "CYGWIN"
            | "EXECUTABLE_OUTPUT_PATH" | "IOS" | "LIBRARY_OUTPUT_PATH" | "LINUX" | "MSVC"
            | "MSVC_IDE" | "MSVC_TOOLSET_VERSION" | "MSVC_VERSION" | "MSYS"
            | "PROJECT_DESCRIPTION" | "PROJECT_HOMEPAGE_URL" | "PROJECT_NAME"
            | "PROJECT_VERSION" | "PROJECT_VERSION_MAJOR"
            | "PROJECT_VERSION_MINOR" | "PROJECT_VERSION_PATCH" | "PROJECT_VERSION_TWEAK"
            | "UNIX" | "WIN32" | "WINCE" | "WINDOWS_PHONE" | "WINDOWS_STORE" | "XCODE_VERSION"
        );
    };
    matches!(
        rest,
        "ABSOLUTE_DESTINATION_FILES" | "AR" | "ARCHIVE_OUTPUT_DIRECTORY" | "ARGC" | "ARGV0"
        | "AUTOMOC" | "AUTOMOC_MOC_OPTIONS" | "AUTOMOC_RELAXED_MODE"
        | "BACKWARDS_COMPATIBILITY" | "BUILD_RPATH" | "BUILD_RPATH_USE_ORIGIN" | "BUILD_TOOL"
        | "BUILD_TYPE" | "BUILD_WITH_INSTALL_RPATH" | "CACHEFILE_DIR" | "CACHE_MAJOR_VERSION"
        | "CACHE_MINOR_VERSION" | "CACHE_PATCH_VERSION" | "CFG_INTDIR" | "CL_64"
        | "COLOR_DIAGNOSTICS" | "COLOR_MAKEFILE" | "COMMAND" | "COMPILER_2005"
        | "COMPILE_PDB_OUTPUT_DIRECTORY" | "COMPILE_WARNING_AS_ERROR" | "CONFIGURATION_TYPES"
        | "CROSSCOMPILING" | "CTEST_COMMAND" | "CURRENT_FUNCTION"
        | "CURRENT_FUNCTION_LIST_DIR" | "CURRENT_FUNCTION_LIST_FILE"
        | "CURRENT_FUNCTION_LIST_LINE" | "CURRENT_LIST_DIR" | "CURRENT_LIST_FILE"
        | "CURRENT_LIST_LINE" | "CXX_COMPILER" | "CXX_COMPILER_ID" | "CXX_FLAGS"
        | "CXX_FLAGS_DEBUG" | "CXX_FLAGS_MINSIZEREL" | "CXX_FLAGS_RELEASE"
        | "CXX_FLAGS_RELWITHDEBINFO" | "CXX_STANDARD" | "CXX_STANDARD_REQUIRED" | "C_COMPILER"
        | "C_COMPILER_ID" | "C_FLAGS" | "C_FLAGS_DEBUG" | "C_FLAGS_MINSIZEREL"
        | "C_FLAGS_RELEASE" | "C_FLAGS_RELWITHDEBINFO" | "C_STANDARD" | "C_STANDARD_REQUIRED"
        | "DEBUG_POSTFIX" | "DEBUG_TARGET_PROPERTIES" | "DL_LIBS" | "EDIT_COMMAND"
        | "EXECUTABLE_SUFFIX" | "EXE_LINKER_FLAGS" | "EXPORT_COMPILE_COMMANDS"
        | "EXTRA_GENERATOR" | "EXTRA_SHARED_LIBRARY_SUFFIXES" | "FIND_LIBRARY_PREFIXES"
        | "FIND_LIBRARY_SUFFIXES" | "FIND_ROOT_PATH" | "FIND_ROOT_PATH_MODE_INCLUDE"
        | "FIND_ROOT_PATH_MODE_LIBRARY" | "FIND_ROOT_PATH_MODE_PACKAGE"
        | "FIND_ROOT_PATH_MODE_PROGRAM" | "Fortran_FORMAT" | "Fortran_MODULE_DIRECTORY"
        | "GENERATOR" | "GENERATOR_PLATFORM" | "GENERATOR_TOOLSET" | "GNUtoMS"
        | "HOME_DIRECTORY" | "HOST_APPLE" | "HOST_SYSTEM" | "HOST_SYSTEM_NAME"
        | "HOST_SYSTEM_PROCESSOR" | "HOST_SYSTEM_VERSION" | "HOST_UNIX" | "HOST_WIN32"
        | "IGNORE_PATH" | "IMPORT_LIBRARY_PREFIX" | "IMPORT_LIBRARY_SUFFIX"
        | "INCLUDE_CURRENT_DIR" | "INCLUDE_CURRENT_DIR_IN_INTERFACE" | "INCLUDE_PATH"
        | "INSTALL_DEFAULT_COMPONENT_NAME" | "INSTALL_NAME_DIR" | "INSTALL_PREFIX"
        | "INSTALL_RPATH" | "INSTALL_RPATH_USE_LINK_PATH" | "INTERPROCEDURAL_OPTIMIZATION"
        | "LIBRARY_ARCHITECTURE" | "LIBRARY_ARCHITECTURE_REGEX" | "LIBRARY_OUTPUT_DIRECTORY"
        | "LIBRARY_PATH" | "LIBRARY_PATH_FLAG" | "LINK_DEF_FILE_FLAG"
        | "LINK_DEPENDS_NO_SHARED" | "LINK_INTERFACE_LIBRARIES" | "LINK_LIBRARY_FILE_FLAG"
        | "LINK_LIBRARY_FLAG" | "LINK_LIBRARY_SUFFIX" | "LINK_WHAT_YOU_USE" | "MACOSX_BUNDLE"
        | "MAJOR_VERSION" | "MAKE_PROGRAM" | "MFC_FLAG" | "MINOR_VERSION" | "MODULE_PATH"
        | "MSVC_RUNTIME_LIBRARY" | "NOT_USING_CONFIG_FLAGS" | "NO_BUILTIN_CHRPATH"
        | "OBJECT_PATH_MAX" | "OPTIMIZE_DEPENDENCIES" | "PARENT_LIST_FILE" | "PATCH_VERSION"
        | "PDB_OUTPUT_DIRECTORY" | "POSITION_INDEPENDENT_CODE" | "PREFIX_PATH"
        | "PROGRAM_PATH" | "PROJECT_NAME" | "RANLIB" | "ROOT" | "RUNTIME_OUTPUT_DIRECTORY"
        | "SCRIPT_MODE_FILE" | "SHARED_LIBRARY_PREFIX" | "SHARED_LIBRARY_SUFFIX"
        | "SHARED_LINKER_FLAGS" | "SHARED_MODULE_PREFIX" | "SHARED_MODULE_SUFFIX"
        | "SIZEOF_VOID_P" | "SKIP_BUILD_RPATH" | "SKIP_INSTALL_ALL_DEPENDENCY"
        | "SKIP_INSTALL_RPATH" | "SKIP_RPATH" | "STAGING_PREFIX" | "STANDARD_LIBRARIES"
        | "STATIC_LIBRARY_PREFIX" | "STATIC_LIBRARY_SUFFIX" | "SYSROOT" | "SYSTEM"
        | "SYSTEM_IGNORE_PATH" | "SYSTEM_INCLUDE_PATH" | "SYSTEM_LIBRARY_PATH" | "SYSTEM_NAME"
        | "SYSTEM_PREFIX_PATH" | "SYSTEM_PROCESSOR" | "SYSTEM_PROGRAM_PATH" | "SYSTEM_VERSION"
        | "TOOLCHAIN_FILE" | "TRY_COMPILE_CONFIGURATION" | "TWEAK_VERSION" | "UNITY_BUILD"
        | "USER_MAKE_RULES_OVERRIDE" | "USE_RELATIVE_PATHS" | "USING_VC_FREE_TOOLS"
        | "VERBOSE_MAKEFILE" | "VERIFY_INTERFACE_HEADER_SETS" | "VERSION"
        | "WARN_ON_ABSOLUTE_INSTALL_DESTINATION" | "WIN32_EXECUTABLE"
    ) || rest.starts_with("UNITY_BUILD_")
        || [
            "_COMPILER_VERSION",
            "_COMPILER_FRONTEND_VARIANT",
            "_SIMULATE_ID",
            "_SIMULATE_VERSION",
            "_EXTENSIONS",
            "_STANDARD_REQUIRED",
            "_COMPILE_FEATURES",
        ]
        .iter()
        .any(|suffix| rest.ends_with(suffix))
        || rest.starts_with("DISABLE_FIND_PACKAGE_")
        || rest.starts_with("POLICY_DEFAULT_CMP")
        || rest.starts_with("EXE_LINKER_FLAGS_")
        || rest.ends_with("_POSTFIX")
}

#[rustfmt::skip]
fn option(cmd: Command, word: &str) -> bool {
    match cmd {
        Command::Condition | Command::While | Command::Foreach => {
            matches!(word, "IN" | "ITEMS" | "LISTS" | "RANGE" | "ZIP_LISTS")
        }
        Command::Project => matches!(
            word,
            "COMPAT_VERSION" | "DESCRIPTION" | "HOMEPAGE_URL" | "LANGUAGES" | "SPDX_LICENSE"
            | "VERSION"
        ),
        Command::List => matches!(
            word,
            "APPEND" | "ASCENDING" | "AT" | "CASE" | "COMPARE" | "DESCENDING" | "EXCLUDE"
            | "FILTER" | "FIND" | "FOR" | "GENEX_STRIP" | "GET" | "INCLUDE" | "INSERT"
            | "JOIN" | "LENGTH" | "NATURAL" | "ORDER" | "OUTPUT_VARIABLE" | "POP_BACK"
            | "POP_FRONT" | "PREPEND" | "REGEX" | "REMOVE_AT" | "REMOVE_DUPLICATES"
            | "REMOVE_ITEM" | "REPLACE" | "REVERSE" | "SORT" | "STRIP" | "SUBLIST" | "TOLOWER"
            | "TOUPPER" | "TRANSFORM"
        ),
        Command::String => matches!(
            word,
            "ALPHABET" | "APPEND" | "ASCII" | "COMPARE" | "CONFIGURE" | "ERROR_VARIABLE"
            | "FIND" | "GENEX_STRIP" | "GET" | "HEX" | "JOIN" | "JSON" | "LENGTH"
            | "MAKE_C_IDENTIFIER" | "MATCH" | "MATCHALL" | "MD5" | "MEMBER" | "NAMESPACE"
            | "NOTEQUAL" | "PREPEND" | "RANDOM" | "REGEX" | "REMOVE" | "REPEAT" | "REPLACE"
            | "SET" | "SHA1" | "SHA224" | "SHA256" | "SHA384" | "SHA3_224" | "SHA3_256"
            | "SHA3_384" | "SHA3_512" | "SHA512" | "STRIP" | "SUBSTRING" | "TIMESTAMP"
            | "TOLOWER" | "TOUPPER" | "TYPE" | "UTC" | "UUID"
        ),
        Command::Message => matches!(
            word,
            "APPEND" | "AUTHOR_WARNING" | "CHECK_FAIL" | "CHECK_PASS" | "CHECK_START"
            | "CONFIGURE_LOG" | "DEBUG" | "DEPRECATION" | "FATAL_ERROR" | "NOTICE"
            | "SEND_ERROR" | "STATUS" | "TRACE" | "VERBOSE" | "WARNING"
        ),
        Command::Set => matches!(
            word,
            "BOOL" | "CACHE" | "FILEPATH" | "FORCE" | "INTERNAL" | "PARENT_SCOPE" | "PATH"
            | "STRING"
        ),
        Command::Install => matches!(
            word,
            "ARCHIVE" | "BUNDLE" | "CODE" | "COMPONENT" | "CONFIGURATIONS" | "CXX_MODULES_BMI"
            | "DESTINATION" | "DIRECTORY" | "EXCLUDE_FROM_ALL" | "EXPORT"
            | "EXPORT_LINK_INTERFACE_LIBRARIES" | "FILE" | "FILE_SET" | "FILES"
            | "FILES_MATCHING" | "FRAMEWORK" | "INCLUDES" | "LIBRARY" | "NAMELINK_COMPONENT"
            | "NAMELINK_ONLY" | "NAMELINK_SKIP" | "NAMESPACE" | "OBJECTS" | "OPTIONAL"
            | "PATTERN" | "PERMISSIONS" | "PRIVATE_HEADER" | "PROGRAMS" | "PUBLIC_HEADER"
            | "REGEX" | "RENAME" | "RESOURCE" | "RUNTIME" | "RUNTIME_DEPENDENCIES"
            | "RUNTIME_DEPENDENCY_SET" | "SCRIPT" | "TARGETS" | "TYPE"
        ),
        Command::Target => matches!(
            word,
            "ALIAS" | "EXCLUDE_FROM_ALL" | "GLOBAL" | "IMPORTED" | "INTERFACE"
            | "MACOSX_BUNDLE" | "MODULE" | "OBJECT" | "SHARED" | "STATIC" | "WIN32"
        ),
        Command::FindArgs => matches!(
            word,
            "CONFIG_MODE" | "DEFAULT_MSG" | "FAIL_MESSAGE" | "FOUND_VAR" | "HANDLE_COMPONENTS"
            | "HANDLE_VERSION_RANGE" | "NAME_MISMATCHED" | "REASON_FAILURE_MESSAGE"
            | "REQUIRED_VARS" | "RESULT_MESSAGE_VARIABLE" | "VERSION_VAR"
        ),
        Command::External => external_option(word.as_bytes()),
        Command::ExternalProperty => {
            let mut scratch = [0; 32];
            let Some(bytes) = scratch.get_mut(..word.len()) else {
                return false;
            };
            bytes.copy_from_slice(word.as_bytes());
            bytes.make_ascii_uppercase();
            external_option(bytes)
        }
        Command::Property => matches!(
            word,
            "APPEND" | "APPEND_STRING" | "BRIEF_DOCS" | "CACHE" | "DIRECTORY" | "FULL_DOCS"
            | "GLOBAL" | "INHERITED" | "INSTALL" | "PROPERTIES" | "PROPERTY" | "SOURCE"
            | "TARGET" | "TEST"
        ),
        Command::TargetProperties => matches!(word, "PROPERTIES"),
        _ => false,
    }
}

#[rustfmt::skip]
fn external_option(word: &[u8]) -> bool {
    matches!(
        word,
        b"ALWAYS" | b"BINARY_DIR" | b"BUILD_ALWAYS" | b"BUILD_BYPRODUCTS" | b"BUILD_COMMAND"
        | b"BUILD_IN_SOURCE" | b"BUILD_JOB_SERVER_AWARE" | b"BYPRODUCTS" | b"CMAKE_ARGS"
        | b"CMAKE_CACHE_ARGS" | b"CMAKE_CACHE_DEFAULT_ARGS" | b"CMAKE_COMMAND"
        | b"CMAKE_GENERATOR" | b"CMAKE_GENERATOR_INSTANCE" | b"CMAKE_GENERATOR_PLATFORM"
        | b"CMAKE_GENERATOR_TOOLSET" | b"COMMAND" | b"COMMENT" | b"CONFIGURE_COMMAND"
        | b"CONFIGURE_HANDLED_BY_BUILD" | b"CVS_MODULE" | b"CVS_REPOSITORY" | b"CVS_TAG"
        | b"DEPENDEES" | b"DEPENDERS" | b"DEPENDS" | b"DOWNLOAD_COMMAND" | b"DOWNLOAD_DIR"
        | b"DOWNLOAD_EXTRACT_TIMESTAMP" | b"DOWNLOAD_NAME" | b"DOWNLOAD_NO_EXTRACT"
        | b"DOWNLOAD_NO_PROGRESS" | b"EXCLUDE_FROM_ALL" | b"EXCLUDE_FROM_MAIN"
        | b"FIND_PACKAGE_ARGS" | b"GIT_CONFIG" | b"GIT_PROGRESS" | b"GIT_REMOTE_NAME"
        | b"GIT_REMOTE_UPDATE_STRATEGY" | b"GIT_REPOSITORY" | b"GIT_SHALLOW"
        | b"GIT_SUBMODULES" | b"GIT_SUBMODULES_RECURSE" | b"GIT_TAG" | b"HG_REPOSITORY"
        | b"HG_TAG" | b"HTTP_HEADER" | b"HTTP_PASSWORD" | b"HTTP_USERNAME"
        | b"INACTIVITY_TIMEOUT" | b"INDEPENDENT" | b"INDEPENDENT_STEP_TARGETS"
        | b"INSTALL_BYPRODUCTS" | b"INSTALL_COMMAND" | b"INSTALL_DIR"
        | b"INSTALL_JOB_SERVER_AWARE" | b"JOB_SERVER_AWARE" | b"LIST_SEPARATOR" | b"LOG"
        | b"LOG_BUILD" | b"LOG_CONFIGURE" | b"LOG_DIR" | b"LOG_DOWNLOAD" | b"LOG_INSTALL"
        | b"LOG_MERGED_STDOUTERR" | b"LOG_OUTPUT_ON_FAILURE" | b"LOG_PATCH" | b"LOG_TEST"
        | b"LOG_UPDATE" | b"NETRC" | b"NETRC_FILE" | b"OVERRIDE_FIND_PACKAGE"
        | b"PATCH_COMMAND" | b"POPULATED" | b"PREFIX" | b"QUIET" | b"SOURCE_DIR"
        | b"SOURCE_SUBDIR" | b"STAMP_DIR" | b"STEP_TARGETS" | b"SUBBUILD_DIR" | b"SVN_PASSWORD"
        | b"SVN_REPOSITORY" | b"SVN_REVISION" | b"SVN_TRUST_CERT" | b"SVN_USERNAME" | b"SYSTEM"
        | b"TEST_AFTER_INSTALL" | b"TEST_BEFORE_INSTALL" | b"TEST_COMMAND"
        | b"TEST_EXCLUDE_FROM_MAIN" | b"TIMEOUT" | b"TLS_CAINFO" | b"TLS_VERIFY"
        | b"TLS_VERSION" | b"TMP_DIR" | b"UPDATE_COMMAND" | b"UPDATE_DISCONNECTED" | b"URL"
        | b"URL_HASH" | b"URL_MD5" | b"USES_TERMINAL" | b"USES_TERMINAL_BUILD"
        | b"USES_TERMINAL_CONFIGURE" | b"USES_TERMINAL_DOWNLOAD" | b"USES_TERMINAL_INSTALL"
        | b"USES_TERMINAL_PATCH" | b"USES_TERMINAL_TEST" | b"USES_TERMINAL_UPDATE"
        | b"WORKING_DIRECTORY"
    )
}

#[rustfmt::skip]
fn property(word: &str, scoped: bool) -> bool {
    match word {
        "ARCHIVE_OUTPUT_DIRECTORY" | "ARCHIVE_OUTPUT_NAME" | "AUTOMOC" | "AUTOMOC_MOC_OPTIONS"
        | "BUILD_WITH_INSTALL_RPATH" | "BUNDLE" | "BUNDLE_EXTENSION"
        | "COMPATIBLE_INTERFACE_BOOL" | "COMPATIBLE_INTERFACE_STRING" | "COMPILE_DEFINITIONS"
        | "COMPILE_FLAGS" | "DEBUG_POSTFIX" | "DEFINE_SYMBOL" | "ENABLE_EXPORTS"
        | "EXCLUDE_FROM_ALL" | "FOLDER" | "Fortran_FORMAT" | "Fortran_MODULE_DIRECTORY"
        | "FRAMEWORK" | "GENERATED" | "GNUtoMS" | "HAS_CXX" | "HEADER_FILE_ONLY" | "IMPORTED"
        | "IMPORT_PREFIX" | "IMPORT_SUFFIX" | "INSTALL_NAME_DIR" | "INSTALL_RPATH"
        | "INSTALL_RPATH_USE_LINK_PATH" | "INTERFACE_COMPILE_DEFINITIONS"
        | "INTERFACE_INCLUDE_DIRECTORIES" | "INTERPROCEDURAL_OPTIMIZATION" | "LABELS"
        | "LANGUAGE" | "LIBRARY_OUTPUT_DIRECTORY" | "LINKER_LANGUAGE" | "LINK_DEPENDS"
        | "LINK_FLAGS" | "LINK_INTERFACE_LIBRARIES" | "LINK_LIBRARIES"
        | "LINK_SEARCH_END_STATIC" | "LINK_SEARCH_START_STATIC" | "MACOSX_BUNDLE"
        | "MACOSX_BUNDLE_INFO_PLIST" | "MACOSX_FRAMEWORK_INFO_PLIST"
        | "MACOSX_PACKAGE_LOCATION" | "NO_SONAME" | "OBJECT_DEPENDS" | "OSX_ARCHITECTURES"
        | "OUTPUT_NAME" | "PASS_REGULAR_EXPRESSION" | "PDB_NAME" | "PREFIX"
        | "RUNTIME_OUTPUT_DIRECTORY" | "RUN_SERIAL" | "SKIP_BUILD_RPATH" | "SOURCES"
        | "SOVERSION" | "STATIC_LIBRARY_FLAGS" | "SUFFIX" | "SYMBOLIC" | "TIMEOUT" | "VERSION"
        | "VS_DOTNET_REFERENCES" | "VS_SCC_AUXPATH" | "VS_SCC_LOCALPATH"
        | "VS_SCC_PROJECTNAME" | "VS_SCC_PROVIDER" | "VS_WINRT_EXTENSIONS"
        | "VS_WINRT_REFERENCES" | "WIN32_EXECUTABLE" | "WRAP_EXCLUDE" => true,
        "ABSTRACT" | "ADDITIONAL_MAKE_CLEAN_FILES" | "ADVANCED"
        | "ALLOW_DUPLICATE_CUSTOM_TARGETS" | "CACHE_VARIABLES" | "CLEAN_NO_CUSTOM"
        | "DEBUG_CONFIGURATIONS" | "DEFINITIONS" | "DEPENDS" | "DISABLED_FEATURES"
        | "EchoString" | "ENABLED_FEATURES" | "ENABLED_LANGUAGES" | "EXTERNAL_OBJECT"
        | "FIND_LIBRARY_USE_LIB64_PATHS" | "FIND_LIBRARY_USE_OPENBSD_VERSIONING"
        | "GENERATOR_FILE_NAME" | "GLOBAL_DEPENDS_DEBUG_MODE" | "GLOBAL_DEPENDS_NO_CYCLES"
        | "HELPSTRING" | "IMPLICIT_DEPENDS_INCLUDE_TRANSFORM" | "INCLUDE_DIRECTORIES"
        | "INCLUDE_REGULAR_EXPRESSION" | "INTERFACE" | "IN_TRY_COMPILE" | "KEEP_EXTENSION"
        | "LIBRARY_OUTPUT_NAME" | "LINK_DIRECTORIES" | "LINK_INTERFACE_MULTIPLICITY"
        | "LISTFILE_STACK" | "LOCATION" | "MACROS" | "MODIFIED" | "NAME" | "OBJECT_OUTPUTS"
        | "PACKAGES_FOUND" | "PACKAGES_NOT_FOUND" | "PARENT_DIRECTORY" | "POST_INSTALL_SCRIPT"
        | "PREDEFINED_TARGETS_FOLDER" | "PRE_INSTALL_SCRIPT" | "PRIVATE" | "PRIVATE_HEADER"
        | "PROJECT_LABEL" | "PUBLIC" | "PUBLIC_HEADER" | "REPORT_UNDEFINED_PROPERTIES"
        | "RESOURCE" | "RULE_LAUNCH_COMPILE" | "RULE_LAUNCH_CUSTOM" | "RULE_LAUNCH_LINK"
        | "RULE_MESSAGES" | "RUNTIME_OUTPUT_NAME" | "RUN_TESTS" | "STRINGS"
        | "TARGET_ARCHIVES_MAY_BE_SHARED_LIBS" | "TARGET_SUPPORTS_SHARED_LIBS"
        | "TEST_INCLUDE_FILE" | "TYPE" | "USE_FOLDERS" | "VALUE" | "VARIABLES" | "VS_KEYWORD"
        | "__CMAKE_DELETE_CACHE_CHANGE_VARS_" => !scoped,
        "AUTORCC" | "AUTOUIC" | "COMPATIBLE_INTERFACE_NUMBER_MAX"
        | "COMPATIBLE_INTERFACE_NUMBER_MIN" | "COMPILE_FEATURES" | "COMPILE_OPTIONS"
        | "COMPILE_PDB_OUTPUT_DIRECTORY" | "COST" | "EXPORT_FILE_NAME"
        | "FAIL_REGULAR_EXPRESSION" | "FIXTURES_CLEANUP" | "FIXTURES_REQUIRED"
        | "FIXTURES_SETUP" | "HEADER_SETS" | "INTERFACE_COMPILE_FEATURES"
        | "INTERFACE_COMPILE_OPTIONS" | "INTERFACE_HEADER_SETS" | "INTERFACE_LINK_LIBRARIES"
        | "INTERFACE_POSITION_INDEPENDENT_CODE" | "INTERFACE_SOURCES"
        | "INTERFACE_SYSTEM_INCLUDE_DIRECTORIES" | "LINK_DEPENDS_NO_SHARED" | "LINK_OPTIONS"
        | "LINK_WHAT_YOU_USE" | "MACOSX_RPATH" | "OPTIMIZE_DEPENDENCIES"
        | "PDB_OUTPUT_DIRECTORY" | "POSITION_INDEPENDENT_CODE" | "PRECOMPILE_HEADERS"
        | "PROCESSORS" | "RESOURCE_LOCK" | "UNITY_BUILD" | "VERIFY_INTERFACE_HEADER_SETS"
        | "WILL_FAIL" | "WORKING_DIRECTORY" => scoped,
        _ => {
            const PREFIXES: &[&str] = &[
                "COMPILE_DEFINITIONS_",
                "INTERPROCEDURAL_OPTIMIZATION_",
                "ARCHIVE_OUTPUT_DIRECTORY_",
                "ARCHIVE_OUTPUT_NAME_",
                "LIBRARY_OUTPUT_DIRECTORY_",
                "LINK_FLAGS_",
                "MAP_IMPORTED_CONFIG_",
                "OSX_ARCHITECTURES_",
                "OUTPUT_NAME_",
                "PDB_NAME_",
                "RUNTIME_OUTPUT_DIRECTORY_",
                "STATIC_LIBRARY_FLAGS_",
                "VS_GLOBAL_",
                "XCODE_ATTRIBUTE_",
            ];
            PREFIXES.iter().any(|prefix| word.starts_with(prefix))
                || word.starts_with("IMPORTED_")
                || word.ends_with("_POSTFIX")
                || if scoped {
                    word.starts_with("UNITY_BUILD_")
                } else {
                    word.ends_with("_OUTPUT_NAME")
                        || word.starts_with("LOCATION_")
                        || word.starts_with("LIBRARY_OUTPUT_NAME_")
                        || word.starts_with("RUNTIME_OUTPUT_NAME_")
                        || word.starts_with("LINK_INTERFACE_LIBRARIES_")
                        || word.starts_with("LINK_INTERFACE_MULTIPLICITY_")
                }
        }
    }
}

#[rustfmt::skip]
fn fallback(word: &str) -> Scopes {
    if property(word, false) {
        return PROPERTY;
    }
    match word {
        "ALL" | "APPEND" | "BOOL" | "BUILD" | "BYPRODUCTS" | "CACHE" | "CAPTURE_CMAKE_ERROR"
        | "CMAKE_FIND_PACKAGE_NAME" | "CMAKE_FIND_ROOT_PATH_BOTH" | "CMAKE_FLAGS" | "COMMAND"
        | "COMMAND_EXPAND_LISTS" | "COMMENT" | "COMPILE_OUTPUT_VARIABLE" | "COMPONENT"
        | "CONDITION" | "CONFIGURATION" | "CONFIGURATIONS" | "CONTENT" | "COPY_FILE"
        | "COPY_FILE_ERROR" | "COPYONLY" | "DEFECT_COUNT" | "DEPFILE" | "DESTINATION"
        | "DIRECTORY" | "DOC" | "ENCODING" | "END" | "ESCAPE_QUOTES" | "EXCLUDE"
        | "EXCLUDE_FIXTURE" | "EXCLUDE_FIXTURE_CLEANUP" | "EXCLUDE_FIXTURE_SETUP"
        | "EXCLUDE_LABEL" | "EXPECTED_HASH" | "EXPECTED_MD" | "EXPR" | "FILEPATH" | "FILES"
        | "FILTER" | "FIND" | "FLAGS" | "GET" | "GLOBAL" | "HINTS" | "HTTPHEADER"
        | "IMPLICIT_DEPENDS" | "INACTIVITY_TIMEOUT" | "INCLUDE" | "INCLUDE_LABEL" | "INPUT"
        | "INPUT_FILE" | "INSERT" | "INSTALL" | "INTERNAL" | "LENGTH" | "LENGTH_MAXIMUM"
        | "LENGTH_MINIMUM" | "LIMIT_COUNT" | "LIMIT_INPUT" | "LIMIT_OUTPUT" | "LOG"
        | "MAIN_DEPENDENCY" | "MD" | "NAMES" | "NETRC" | "NETRC_FILE" | "NEWLINE_CONSUME"
        | "NEWLINE_STYLE" | "NO_CMAKE_FIND_ROOT_PATH" | "NO_HEX_CONVERSION" | "NUMBER_ERRORS"
        | "NUMBER_WARNINGS" | "ONLY_CMAKE_FIND_ROOT_PATH" | "OPTIONAL" | "OPTIONS" | "OUTPUT"
        | "OUTPUT_QUIET" | "OUTPUT_VARIABLE" | "PACKAGE_FIND_NAME" | "PACKAGE_VERSION"
        | "PARALLEL_LEVEL" | "PARTS" | "PATH" | "PATH_SUFFIXES" | "PERMISSIONS" | "PRE_BUILD"
        | "PROJECT_NAME" | "QUIET" | "REGEX" | "REGULAR_EXPRESSION" | "REMOVE_AT"
        | "REMOVE_DUPLICATES" | "RENAME" | "RESULT_VARIABLE" | "RESULTS_VARIABLE"
        | "RETRY_COUNT" | "RETRY_DELAY" | "RETURN_VALUE" | "REVERSE" | "RUN_OUTPUT_VARIABLE"
        | "SCHEDULE_RANDOM" | "SHOW_PROGRESS" | "SORT" | "SOURCE" | "START" | "STATIC"
        | "STATUS" | "STOP_TIME" | "STRIDE" | "STRING" | "TARGET" | "TEST" | "TEST_LOAD"
        | "TLS_CAINFO" | "TLS_VERIFY" | "TREE" | "USERPWD" | "USES_TERMINAL" | "VARIABLE"
        | "VERBATIM" | "WORKING_DIRECTORY" => &["support.function.commandProperty.cmake"],
        "ABSOLUTE" | "AND" | "DEFINED" | "EQUAL" | "EXISTS" | "GREATER" | "GREATER_EQUAL"
        | "IN_LIST" | "IS_ABSOLUTE" | "IS_DIRECTORY" | "IS_NEWER_THAN" | "IS_SYMLINK"
        | "LAST_EXT" | "LESS" | "LESS_EQUAL" | "MATCHES" | "NAME_WE" | "NAME_WLE" | "NOT"
        | "NOTFOUND" | "OR" | "PATHS" | "POLICY" | "PROGRAM" | "REALPATH" | "STREQUAL"
        | "STRGREATER" | "STRGREATER_EQUAL" | "STRLESS" | "STRLESS_EQUAL" | "VERSION_EQUAL"
        | "VERSION_GREATER" | "VERSION_GREATER_EQUAL" | "VERSION_LESS" => OPERATOR,
        _ => &["string.unquoted.cmake"],
    }
}
