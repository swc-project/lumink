//! CMake Tools tests known variables and options within their command
//! context. Match complete words so filenames and target paths do not
//! acquire scopes just because a path segment happens to be a keyword.

use super::{Command, Scopes};
use crate::ascii;

const VARIABLE: Scopes = &["support.type.variable.cmake"];
const PROPERTY: Scopes = &["support.type.property.cmake"];
const OPERATOR: Scopes = &["keyword.operator.cmake"];

pub(super) fn variable(text: &str) -> Scopes {
    if let Some(word) = ascii::lowercase(text, &mut [0; 64])
        && known(word)
    {
        return VARIABLE;
    }
    &[]
}

pub(super) fn argument(cmd: Command, text: &str, first: bool) -> Scopes {
    let mut buf = [0; 64];
    let Some(word) = ascii::lowercase(text, &mut buf) else {
        return cmd.text();
    };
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
    if matches!(word, "true" | "false" | "on" | "off" | "yes" | "no") {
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
            "and"
                | "command"
                | "defined"
                | "equal"
                | "exists"
                | "greater"
                | "greater_equal"
                | "in_list"
                | "is_absolute"
                | "is_directory"
                | "is_newer_than"
                | "is_symlink"
                | "less"
                | "less_equal"
                | "matches"
                | "not"
                | "or"
                | "path_equal"
                | "policy"
                | "strequal"
                | "strgreater"
                | "strgreater_equal"
                | "strless"
                | "strless_equal"
                | "target"
                | "test"
                | "version_equal"
                | "version_greater"
                | "version_greater_equal"
                | "version_less"
                | "version_less_equal"
        )
    {
        return OPERATOR;
    }
    if !property_command && option(cmd, word) {
        return &["keyword.other.cmake"];
    }
    if cmd == Command::Project
        && matches!(
            text,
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

// CMake exposes several variables both with and without the CMAKE_ prefix.
#[rustfmt::skip]
fn known(word: &str) -> bool {
    let suffix = if let Some(rest) = word.strip_prefix("cmake_") {
        if matches!(
            rest,
            "ar" | "argc" | "argv0" | "binary_dir" | "build_rpath" | "build_rpath_use_origin"
            | "build_tool" | "c_compiler" | "c_compiler_id" | "c_flags" | "c_flags_debug"
            | "c_flags_minsizerel" | "c_flags_release" | "c_flags_relwithdebinfo"
            | "c_standard" | "c_standard_required" | "cache_major_version"
            | "cache_minor_version" | "cache_patch_version" | "cachefile_dir" | "cfg_intdir"
            | "cl_64" | "color_diagnostics" | "command" | "compile_warning_as_error"
            | "compiler_2005" | "crosscompiling" | "ctest_command" | "current_binary_dir"
            | "current_function" | "current_function_list_dir" | "current_function_list_file"
            | "current_function_list_line" | "current_list_dir" | "current_list_file"
            | "current_list_line" | "current_source_dir" | "cxx_compiler" | "cxx_compiler_id"
            | "cxx_flags" | "cxx_flags_debug" | "cxx_flags_minsizerel" | "cxx_flags_release"
            | "cxx_flags_relwithdebinfo" | "cxx_standard" | "cxx_standard_required"
            | "dl_libs" | "edit_command" | "executable_suffix" | "export_compile_commands"
            | "extra_generator" | "extra_shared_library_suffixes" | "find_root_path"
            | "find_root_path_mode_include" | "find_root_path_mode_library"
            | "find_root_path_mode_package" | "find_root_path_mode_program" | "generator"
            | "generator_platform" | "generator_toolset" | "home_directory" | "host_apple"
            | "host_system" | "host_system_name" | "host_system_processor"
            | "host_system_version" | "host_unix" | "host_win32" | "import_library_prefix"
            | "import_library_suffix" | "interprocedural_optimization"
            | "library_architecture" | "library_architecture_regex" | "link_library_suffix"
            | "link_what_you_use" | "major_version" | "make_program" | "minor_version"
            | "msvc_runtime_library" | "object_path_max" | "optimize_dependencies"
            | "parent_list_file" | "patch_version" | "ranlib" | "root" | "script_mode_file"
            | "shared_library_prefix" | "shared_library_suffix" | "shared_linker_flags"
            | "shared_module_prefix" | "shared_module_suffix" | "sizeof_void_p" | "skip_rpath"
            | "source_dir" | "staging_prefix" | "standard_libraries" | "static_library_prefix"
            | "static_library_suffix" | "sysroot" | "system" | "system_name"
            | "system_processor" | "system_version" | "toolchain_file" | "tweak_version"
            | "unity_build" | "using_vc_free_tools" | "verbose_makefile"
            | "verify_interface_header_sets" | "version"
        ) || rest.starts_with("unity_build_")
            || [
                "_compiler_version",
                "_compiler_frontend_variant",
                "_simulate_id",
                "_simulate_version",
                "_extensions",
                "_standard_required",
                "_compile_features",
            ]
            .iter()
            .any(|suffix| rest.ends_with(suffix))
        {
            return true;
        }
        rest
    } else {
        if matches!(
            word,
            "android" | "apple" | "borland" | "build_shared_libs" | "cygwin"
            | "executable_output_path" | "ios" | "library_output_path" | "linux" | "msvc"
            | "msvc_ide" | "msvc_toolset_version" | "msvc_version" | "msys"
            | "project_binary_dir" | "project_description" | "project_homepage_url"
            | "project_source_dir" | "project_version" | "project_version_major"
            | "project_version_minor" | "project_version_patch" | "project_version_tweak"
            | "unix" | "win32" | "wince" | "windows_phone" | "windows_store" | "xcode_version"
        ) {
            return true;
        }
        word
    };
    matches!(
        suffix,
        "absolute_destination_files" | "archive_output_directory" | "automoc"
        | "automoc_moc_options" | "automoc_relaxed_mode" | "backwards_compatibility"
        | "build_type" | "build_with_install_rpath" | "color_makefile"
        | "compile_pdb_output_directory" | "configuration_types" | "debug_postfix"
        | "debug_target_properties" | "exe_linker_flags" | "find_library_prefixes"
        | "find_library_suffixes" | "fortran_format" | "fortran_module_directory" | "gnutoms"
        | "ignore_path" | "include_current_dir" | "include_current_dir_in_interface"
        | "include_path" | "install_default_component_name" | "install_name_dir"
        | "install_prefix" | "install_rpath" | "install_rpath_use_link_path"
        | "library_output_directory" | "library_path" | "library_path_flag"
        | "link_def_file_flag" | "link_depends_no_shared" | "link_interface_libraries"
        | "link_library_file_flag" | "link_library_flag" | "macosx_bundle" | "mfc_flag"
        | "module_path" | "no_builtin_chrpath" | "not_using_config_flags"
        | "pdb_output_directory" | "position_independent_code" | "prefix_path"
        | "program_path" | "project_name" | "runtime_output_directory" | "skip_build_rpath"
        | "skip_install_all_dependency" | "skip_install_rpath" | "system_ignore_path"
        | "system_include_path" | "system_library_path" | "system_prefix_path"
        | "system_program_path" | "try_compile_configuration" | "use_relative_paths"
        | "user_make_rules_override" | "warn_on_absolute_install_destination"
        | "win32_executable"
    ) || suffix.starts_with("disable_find_package_")
        || suffix.starts_with("policy_default_cmp")
        || suffix.starts_with("exe_linker_flags_")
        || word.ends_with("_binary_dir")
        || word.ends_with("_source_dir")
        || word.ends_with("_postfix")
}

#[rustfmt::skip]
fn option(cmd: Command, word: &str) -> bool {
    match cmd {
        Command::Condition | Command::While | Command::Foreach => {
            matches!(word, "in" | "items" | "lists" | "range" | "zip_lists")
        }
        Command::Project => matches!(
            word,
            "compat_version" | "description" | "homepage_url" | "languages" | "spdx_license"
            | "version"
        ),
        Command::List => matches!(
            word,
            "append" | "ascending" | "at" | "case" | "compare" | "descending" | "exclude"
            | "filter" | "find" | "for" | "genex_strip" | "get" | "include" | "insert"
            | "join" | "length" | "natural" | "order" | "output_variable" | "pop_back"
            | "pop_front" | "prepend" | "regex" | "remove_at" | "remove_duplicates"
            | "remove_item" | "replace" | "reverse" | "sort" | "strip" | "sublist" | "tolower"
            | "toupper" | "transform"
        ),
        Command::String => matches!(
            word,
            "alphabet" | "append" | "ascii" | "compare" | "configure" | "error_variable"
            | "find" | "genex_strip" | "get" | "hex" | "join" | "json" | "length"
            | "make_c_identifier" | "match" | "matchall" | "md5" | "member" | "namespace"
            | "notequal" | "prepend" | "random" | "regex" | "remove" | "repeat" | "replace"
            | "set" | "sha1" | "sha224" | "sha256" | "sha384" | "sha3_224" | "sha3_256"
            | "sha3_384" | "sha3_512" | "sha512" | "strip" | "substring" | "timestamp"
            | "tolower" | "toupper" | "type" | "utc" | "uuid"
        ),
        Command::Message => matches!(
            word,
            "append" | "author_warning" | "check_fail" | "check_pass" | "check_start"
            | "configure_log" | "debug" | "deprecation" | "fatal_error" | "notice"
            | "send_error" | "status" | "trace" | "verbose" | "warning"
        ),
        Command::Set => matches!(
            word,
            "bool" | "cache" | "filepath" | "force" | "internal" | "parent_scope" | "path"
            | "string"
        ),
        Command::Install => matches!(
            word,
            "archive" | "bundle" | "code" | "component" | "configurations" | "cxx_modules_bmi"
            | "destination" | "directory" | "exclude_from_all" | "export"
            | "export_link_interface_libraries" | "file" | "file_set" | "files"
            | "files_matching" | "framework" | "includes" | "library" | "namelink_component"
            | "namelink_only" | "namelink_skip" | "namespace" | "objects" | "optional"
            | "pattern" | "permissions" | "private_header" | "programs" | "public_header"
            | "regex" | "rename" | "resource" | "runtime" | "runtime_dependencies"
            | "runtime_dependency_set" | "script" | "targets" | "type"
        ),
        Command::Target => matches!(
            word,
            "alias" | "exclude_from_all" | "global" | "imported" | "interface"
            | "macosx_bundle" | "module" | "object" | "shared" | "static" | "win32"
        ),
        Command::FindArgs => matches!(
            word,
            "config_mode" | "default_msg" | "fail_message" | "found_var" | "handle_components"
            | "handle_version_range" | "name_mismatched" | "reason_failure_message"
            | "required_vars" | "result_message_variable" | "version_var"
        ),
        Command::External => matches!(
            word,
            "always" | "binary_dir" | "build_always" | "build_byproducts" | "build_command"
            | "build_in_source" | "build_job_server_aware" | "byproducts" | "cmake_args"
            | "cmake_cache_args" | "cmake_cache_default_args" | "cmake_command"
            | "cmake_generator" | "cmake_generator_instance" | "cmake_generator_platform"
            | "cmake_generator_toolset" | "command" | "comment" | "configure_command"
            | "configure_handled_by_build" | "cvs_module" | "cvs_repository" | "cvs_tag"
            | "dependees" | "dependers" | "depends" | "download_command" | "download_dir"
            | "download_extract_timestamp" | "download_name" | "download_no_extract"
            | "download_no_progress" | "exclude_from_all" | "exclude_from_main"
            | "find_package_args" | "git_config" | "git_progress" | "git_remote_name"
            | "git_remote_update_strategy" | "git_repository" | "git_shallow"
            | "git_submodules" | "git_submodules_recurse" | "git_tag" | "hg_repository"
            | "hg_tag" | "http_header" | "http_password" | "http_username"
            | "inactivity_timeout" | "independent" | "independent_step_targets"
            | "install_byproducts" | "install_command" | "install_dir"
            | "install_job_server_aware" | "job_server_aware" | "list_separator" | "log"
            | "log_build" | "log_configure" | "log_dir" | "log_download" | "log_install"
            | "log_merged_stdouterr" | "log_output_on_failure" | "log_patch" | "log_test"
            | "log_update" | "netrc" | "netrc_file" | "override_find_package"
            | "patch_command" | "populated" | "prefix" | "quiet" | "source_dir"
            | "source_subdir" | "stamp_dir" | "step_targets" | "subbuild_dir" | "svn_password"
            | "svn_repository" | "svn_revision" | "svn_trust_cert" | "svn_username" | "system"
            | "test_after_install" | "test_before_install" | "test_command"
            | "test_exclude_from_main" | "timeout" | "tls_cainfo" | "tls_verify"
            | "tls_version" | "tmp_dir" | "update_command" | "update_disconnected" | "url"
            | "url_hash" | "url_md5" | "uses_terminal" | "uses_terminal_build"
            | "uses_terminal_configure" | "uses_terminal_download" | "uses_terminal_install"
            | "uses_terminal_patch" | "uses_terminal_test" | "uses_terminal_update"
            | "working_directory"
        ),
        Command::Property => matches!(
            word,
            "append" | "append_string" | "brief_docs" | "cache" | "directory" | "full_docs"
            | "global" | "inherited" | "install" | "properties" | "property" | "source"
            | "target" | "test"
        ),
        Command::TargetProperties => matches!(word, "properties"),
        _ => false,
    }
}

#[rustfmt::skip]
fn property(word: &str, scoped: bool) -> bool {
    match word {
        "archive_output_directory" | "archive_output_name" | "automoc" | "automoc_moc_options"
        | "build_with_install_rpath" | "bundle" | "bundle_extension"
        | "compatible_interface_bool" | "compatible_interface_string" | "compile_definitions"
        | "compile_flags" | "debug_postfix" | "define_symbol" | "enable_exports"
        | "exclude_from_all" | "folder" | "framework" | "generated" | "gnutoms" | "has_cxx"
        | "header_file_only" | "import_prefix" | "import_suffix" | "imported"
        | "install_name_dir" | "install_rpath" | "install_rpath_use_link_path"
        | "interface_compile_definitions" | "interface_include_directories"
        | "interprocedural_optimization" | "labels" | "language" | "library_output_directory"
        | "link_depends" | "link_flags" | "link_libraries" | "link_search_end_static"
        | "link_search_start_static" | "linker_language" | "macosx_bundle"
        | "macosx_bundle_info_plist" | "macosx_framework_info_plist"
        | "macosx_package_location" | "no_soname" | "object_depends" | "osx_architectures"
        | "output_name" | "pass_regular_expression" | "pdb_name" | "prefix" | "run_serial"
        | "runtime_output_directory" | "skip_build_rpath" | "sources" | "soversion"
        | "static_library_flags" | "suffix" | "symbolic" | "timeout" | "version"
        | "vs_dotnet_references" | "vs_scc_auxpath" | "vs_scc_localpath"
        | "vs_scc_projectname" | "vs_scc_provider" | "vs_winrt_extensions"
        | "vs_winrt_references" | "win32_executable" | "wrap_exclude" => true,
        "__cmake_delete_cache_change_vars_" | "abstract" | "additional_make_clean_files"
        | "advanced" | "allow_duplicate_custom_targets" | "cache_variables"
        | "clean_no_custom" | "compile_definitions_debug" | "debug_configurations"
        | "definitions" | "depends" | "disabled_features" | "echostring" | "enabled_features"
        | "enabled_languages" | "external_object" | "find_library_use_lib64_paths"
        | "find_library_use_openbsd_versioning" | "fortran_format"
        | "fortran_module_directory" | "generator_file_name" | "global_depends_debug_mode"
        | "global_depends_no_cycles" | "helpstring" | "implicit_depends_include_transform"
        | "imported_configurations" | "imported_implib" | "imported_link_dependent_libraries"
        | "imported_link_interface_languages" | "imported_link_interface_libraries"
        | "imported_link_interface_multiplicity" | "imported_location" | "imported_no_soname"
        | "imported_soname" | "in_try_compile" | "include_directories"
        | "include_regular_expression" | "interface" | "keep_extension"
        | "library_output_name" | "link_directories" | "link_interface_libraries"
        | "link_interface_multiplicity" | "listfile_stack" | "location" | "macros"
        | "modified" | "name" | "object_outputs" | "packages_found" | "packages_not_found"
        | "parent_directory" | "post_install_script" | "pre_install_script"
        | "predefined_targets_folder" | "private" | "private_header" | "project_label"
        | "public" | "public_header" | "report_undefined_properties" | "resource"
        | "rule_launch_compile" | "rule_launch_custom" | "rule_launch_link" | "rule_messages"
        | "run_tests" | "runtime_output_name" | "strings"
        | "target_archives_may_be_shared_libs" | "target_supports_shared_libs"
        | "test_include_file" | "type" | "use_folders" | "value" | "variables"
        | "vs_global_keyword" | "vs_global_project_types" | "vs_keyword" => !scoped,
        "autorcc" | "autouic" | "compatible_interface_number_max"
        | "compatible_interface_number_min" | "compile_features" | "compile_options" | "cost"
        | "export_file_name" | "fail_regular_expression" | "fixtures_cleanup"
        | "fixtures_required" | "fixtures_setup" | "header_sets"
        | "interface_compile_features" | "interface_compile_options" | "interface_header_sets"
        | "interface_link_libraries" | "interface_position_independent_code"
        | "interface_sources" | "interface_system_include_directories" | "link_options"
        | "link_what_you_use" | "macosx_rpath" | "optimize_dependencies"
        | "pdb_output_directory" | "position_independent_code" | "precompile_headers"
        | "processors" | "resource_lock" | "unity_build" | "verify_interface_header_sets"
        | "will_fail" | "working_directory" => scoped,
        _ => {
            const PREFIXES: &[&str] = &[
                "compile_definitions_",
                "interprocedural_optimization_",
                "archive_output_directory_",
                "archive_output_name_",
                "library_output_directory_",
                "link_flags_",
                "map_imported_config_",
                "osx_architectures_",
                "output_name_",
                "pdb_name_",
                "runtime_output_directory_",
                "static_library_flags_",
                "vs_global_",
                "xcode_attribute_",
            ];
            PREFIXES.iter().any(|prefix| word.starts_with(prefix))
                || word.starts_with("imported_")
                || word.ends_with("_postfix")
                || if scoped {
                    word.starts_with("unity_build_")
                } else {
                    word.ends_with("_output_name")
                        || word.starts_with("location_")
                        || word.starts_with("library_output_name_")
                        || word.starts_with("runtime_output_name_")
                        || word.starts_with("link_interface_libraries_")
                        || word.starts_with("link_interface_multiplicity_")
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
        "all" | "append" | "bool" | "build" | "byproducts" | "cache" | "capture_cmake_error"
        | "cmake_find_package_name" | "cmake_find_root_path_both" | "cmake_flags" | "command"
        | "command_expand_lists" | "comment" | "compile_output_variable" | "component"
        | "condition" | "configuration" | "configurations" | "content" | "copy_file"
        | "copy_file_error" | "copyonly" | "defect_count" | "depfile" | "destination"
        | "directory" | "doc" | "encoding" | "end" | "escape_quotes" | "exclude"
        | "exclude_fixture" | "exclude_fixture_cleanup" | "exclude_fixture_setup"
        | "exclude_label" | "expected_hash" | "expected_md" | "expr" | "filepath" | "files"
        | "filter" | "find" | "flags" | "get" | "global" | "hints" | "httpheader"
        | "implicit_depends" | "inactivity_timeout" | "include" | "include_label" | "input"
        | "input_file" | "insert" | "install" | "internal" | "length" | "length_maximum"
        | "length_minimum" | "limit_count" | "limit_input" | "limit_output" | "log"
        | "main_dependency" | "md" | "names" | "netrc" | "netrc_file" | "newline_consume"
        | "newline_style" | "no_cmake_find_root_path" | "no_hex_conversion" | "number_errors"
        | "number_warnings" | "only_cmake_find_root_path" | "optional" | "options" | "output"
        | "output_quiet" | "output_variable" | "package_find_name" | "package_version"
        | "parallel_level" | "parts" | "path" | "path_suffixes" | "permissions" | "pre_build"
        | "project_name" | "quiet" | "regex" | "regular_expression" | "remove_at"
        | "remove_duplicates" | "rename" | "result_variable" | "results_variable"
        | "retry_count" | "retry_delay" | "return_value" | "reverse" | "run_output_variable"
        | "schedule_random" | "show_progress" | "sort" | "source" | "start" | "static"
        | "status" | "stop_time" | "stride" | "string" | "target" | "test" | "test_load"
        | "tls_cainfo" | "tls_verify" | "tree" | "userpwd" | "uses_terminal" | "variable"
        | "verbatim" | "working_directory" => &["support.function.commandProperty.cmake"],
        "absolute" | "and" | "defined" | "equal" | "exists" | "greater" | "greater_equal"
        | "in_list" | "is_absolute" | "is_directory" | "is_newer_than" | "is_symlink"
        | "last_ext" | "less" | "less_equal" | "matches" | "name_we" | "name_wle" | "not"
        | "notfound" | "or" | "paths" | "policy" | "program" | "realpath" | "strequal"
        | "strgreater" | "strgreater_equal" | "strless" | "strless_equal" | "version_equal"
        | "version_greater" | "version_greater_equal" | "version_less" => OPERATOR,
        _ => &["string.unquoted.cmake"],
    }
}
