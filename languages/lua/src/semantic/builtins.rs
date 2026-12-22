//! Standard-library declaration identities from LuaLS 3.19.2's `meta/template`.
//! A spelling is consulted only after lexical binding has failed.

use crate::LuaVersion;

use super::values::{ValueId, Values};

pub(super) fn collect(values: &mut Values, version: LuaVersion) -> Vec<(&'static str, ValueId)> {
    let mut globals = Vec::with_capacity(48);
    let unknown = values.unknown();
    let function = values.function(unknown);
    for name in [
        "assert",
        "collectgarbage",
        "dofile",
        "error",
        "getmetatable",
        "ipairs",
        "next",
        "pairs",
        "pcall",
        "print",
        "rawequal",
        "rawget",
        "rawset",
        "require",
        "select",
        "setmetatable",
        "tonumber",
        "tostring",
        "type",
        "xpcall",
    ] {
        globals.push((name, function));
    }
    // The loader declarations return an optional callable chunk.
    let loader = values.function(function);
    for name in ["load", "loadfile", "loadstring"] {
        globals.push((name, loader));
    }
    // LuaLS retains version-marked basic declarations as deprecated meta
    // definitions. They still classify as library functions in newer runtimes.
    for name in [
        "getfenv", "setfenv", "unpack", "newproxy", "module", "rawlen", "warn",
    ] {
        globals.push((name, function));
    }
    let arguments = values.table();
    globals.push(("arg", arguments));
    globals.push(("_VERSION", unknown));
    let global_table = values.table();
    globals.push(("_G", global_table));
    for (name, members) in [
        (
            "coroutine",
            "create isyieldable resume running status wrap yield close",
        ),
        (
            "debug",
            "debug gethook getinfo getlocal getmetatable getregistry getupvalue getuservalue sethook setlocal setmetatable setupvalue setuservalue traceback upvalueid upvaluejoin getfenv setfenv",
        ),
        (
            "io",
            "close flush input lines open output popen read tmpfile type write",
        ),
        (
            "math",
            "abs acos asin atan atan2 ceil cos cosh deg exp floor fmod frexp ldexp log log10 max min modf pow rad random randomseed sin sinh sqrt tan tanh tointeger type ult",
        ),
        (
            "os",
            "clock date difftime execute exit getenv remove rename setlocale time tmpname",
        ),
        ("package", "loadlib searchpath seeall"),
        (
            "string",
            "byte char dump find format gmatch gsub len lower match pack packsize rep reverse sub unpack upper",
        ),
        (
            "table",
            if version == LuaVersion::Lua55 {
                "concat create foreach foreachi getn insert maxn move pack remove sort unpack"
            } else {
                "concat foreach foreachi getn insert maxn move pack remove sort unpack"
            },
        ),
    ] {
        globals.push((name, values.library(members, function)));
    }
    if !matches!(
        version,
        LuaVersion::Lua51 | LuaVersion::Lua52 | LuaVersion::LuaJit
    ) {
        globals.push((
            "utf8",
            values.library("char codepoint codes len offset", function),
        ));
    }
    let bit_members = match version {
        LuaVersion::Lua52 => Some((
            "bit32",
            "arshift band bnot bor btest bxor extract replace lrotate lshift rrotate rshift",
        )),
        LuaVersion::LuaJit => Some((
            "bit",
            "arshift band bnot bor bxor lshift rshift rol ror bswap tobit tohex",
        )),
        _ => None,
    };
    if let Some((name, members)) = bit_members {
        globals.push((name, values.library(members, function)));
    }
    if version == LuaVersion::LuaJit {
        for name in ["jit", "ffi"] {
            let table = values.table();
            globals.push((name, table));
        }
    }
    globals
}
