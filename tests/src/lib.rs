#![cfg(test)]

mod deviations;
mod invariants;
mod rendering;
mod semantic;
mod suite;
mod textmate;
mod themes;
mod zed;

use lumink_core::Language;
use lumink_language_graphql::{Graphql, GraphqlError};
use lumink_language_json::{Json, Jsonc};
use lumink_language_lua::{Lua, LuaVersion};
use lumink_language_typescript::{JavaScript, Jsx, Tsx, TypeScript};

use suite::Case;

macro_rules! scanner_tests {
    ($($module:ident::$ty:ident,)+) => {
        fn scanner_ids() -> Vec<&'static str> {
            vec![$(lumink_scanners::$module::$ty.metadata().language),+]
        }

        $(
            #[test]
            fn $module() {
                use lumink_scanners::$module::$ty;
                suite::run($ty.metadata().language, |case| case.check_scanner($ty));
            }
        )+
    }
}
lumink_test_support::scanners!(scanner_tests);

macro_rules! languages {
    ($($name:ident => $run:expr),+ $(,)?) => {
        $(
            #[test]
            fn $name() {
                suite::run(stringify!($name), $run);
            }
        )+

        #[test]
        fn every_language_has_a_suite() {
            suite::verify_languages(&[$(stringify!($name)),+], &scanner_ids());
        }
    }
}

languages! {
    dart => |case| case.check(lumink_language_dart::Dart),
    go => |case| case.check(lumink_language_go::Go),
    graphql => |case| case.check_without_export(Graphql, GraphqlError::UnsupportedSemantic),
    json => |case| match case.extension() {
        "json" => case.check(Json),
        "jsonc" => case.check(Jsonc),
        _ => unreachable!(),
    },
    lua => |case| {
        let version = match case.filename() {
            "dialect-51.lua" => LuaVersion::Lua51,
            "dialect-52.lua" => LuaVersion::Lua52,
            "dialect-53.lua" => LuaVersion::Lua53,
            "dialect-55.lua" => LuaVersion::Lua55,
            "dialect-jit.lua" => LuaVersion::LuaJit,
            _ if case.name().starts_with("upstream/lua55/") => LuaVersion::Lua55,
            _ => LuaVersion::Lua54,
        };
        case.check(Lua::new(version));
    },
    markdown => |case| case.check(lumink_language_markdown::Markdown),
    php => |case| case.check(lumink_language_php::Php),
    python => |case| case.check(lumink_language_python::Python),
    rust => |case| case.check(lumink_language_rust::Rust),
    toml => |case| case.check(lumink_language_toml::Toml),
    typescript => scripts,
    yaml => |case| case.check(lumink_language_yaml::Yaml),
}

// The tsgo reference project disables default libraries and module resolution.
fn scripts(case: &mut Case<'_>) {
    macro_rules! check {
        ($adapter:ty) => {{
            case.check(<$adapter>::without_builtins());
            case.check_behavior(<$adapter>::default());
        }};
    }
    match case.extension() {
        "ts" => check!(TypeScript),
        "tsx" => check!(Tsx),
        "js" => check!(JavaScript),
        "jsx" => check!(Jsx),
        _ => unreachable!(),
    }
}
