use emmylua_parser::LuaTokenKind as T;
use lumink_core::ByteRange;

use super::{Builder, Scopes, scopes};

pub(super) fn classify(kind: T) -> Scopes {
    match kind {
        T::TkLocal => scopes!("keyword.local.lua"),
        T::TkGlobal => scopes!("keyword.global.lua"),
        T::TkBreak
        | T::TkDo
        | T::TkElse
        | T::TkElseIf
        | T::TkEnd
        | T::TkFor
        | T::TkFunction
        | T::TkGoto
        | T::TkIf
        | T::TkIn
        | T::TkRepeat
        | T::TkReturn
        | T::TkThen
        | T::TkUntil
        | T::TkWhile => scopes!("keyword.control.lua"),
        T::TkAnd | T::TkNot | T::TkOr => scopes!("keyword.operator.logical.lua"),
        T::TkNil | T::TkTrue | T::TkFalse | T::TkDots => scopes!("constant.language.lua"),
        T::TkPlus
        | T::TkMinus
        | T::TkMul
        | T::TkDiv
        | T::TkIDiv
        | T::TkConcat
        | T::TkAssign
        | T::TkEq
        | T::TkGe
        | T::TkLe
        | T::TkNe
        | T::TkShl
        | T::TkShr
        | T::TkLt
        | T::TkGt
        | T::TkMod
        | T::TkPow
        | T::TkLen => scopes!("keyword.operator.lua"),
        _ => scopes!(),
    }
}

pub(super) fn number(plan: &mut Builder, source: &str, range: ByteRange) {
    let text = &source[range.start as usize..range.end as usize];
    let digits = text
        .strip_suffix("ULL")
        .or_else(|| text.strip_suffix("LL"))
        .or_else(|| text.strip_suffix('i'))
        .unwrap_or(text);
    let hexadecimal = text.starts_with("0x") || text.starts_with("0X");
    let scopes: Scopes = if hexadecimal {
        scopes!("constant.numeric.float.hexadecimal.lua")
    } else {
        scopes!("constant.numeric.float.lua")
    };
    // The native token retains the complete valid number. The bundled grammar
    // splits positive decimal exponents, and recognizes hexadecimal exponents
    // only when their sign is explicit.
    if hexadecimal
        && let Some(exponent) = digits.find(['p', 'P'])
        && !matches!(digits.as_bytes().get(exponent + 1), Some(b'+' | b'-'))
    {
        plan.push_layer((range.start..range.start + exponent as u32).into(), scopes);
    } else if !hexadecimal
        && let Some(exponent) = digits.find(['e', 'E'])
        && digits.as_bytes().get(exponent + 1) == Some(&b'+')
    {
        let plus = range.start + exponent as u32 + 1;
        plan.push_layer((range.start..plus).into(), scopes);
        plan.push_layer((plus..plus + 1).into(), scopes!("keyword.operator.lua"));
        plan.push_layer((plus + 1..range.start + digits.len() as u32).into(), scopes);
    } else {
        plan.push_layer(
            (range.start..range.start + digits.len() as u32).into(),
            scopes,
        );
    }
}

pub(super) fn string(plan: &mut Builder, source: &str, range: ByteRange, long: bool) {
    let text = &source[range.start as usize..range.end as usize];
    let bytes = text.as_bytes();
    let mut end = range.end as usize;
    let delimiter = if long {
        bytes
            .iter()
            .skip(1)
            .take_while(|&&byte| byte == b'=')
            .count()
            + 2
    } else {
        1
    };
    let closed = if long {
        bytes.len() >= delimiter * 2
            && bytes[bytes.len() - delimiter] == b']'
            && bytes.last() == Some(&b']')
            && bytes[bytes.len() - delimiter + 1..bytes.len() - 1]
                .iter()
                .all(|byte| *byte == b'=')
    } else {
        bytes.len() > 1
            && bytes.last() == bytes.first()
            && bytes[..bytes.len() - 1]
                .iter()
                .rev()
                .take_while(|&&byte| byte == b'\\')
                .count()
                % 2
                == 0
    };
    if closed {
        while matches!(source.as_bytes().get(end), Some(b' ' | b'\t')) {
            end += 1;
        }
    }
    let scopes: Scopes = if long {
        scopes!("string.quoted.other.multiline.lua")
    } else if bytes.first() == Some(&b'\'') {
        scopes!("string.quoted.single.lua")
    } else {
        scopes!("string.quoted.double.lua")
    };
    plan.push_layer((range.start..end as u32).into(), scopes);
    plan.push_layer(
        (range.start..(range.start + delimiter as u32).min(range.end)).into(),
        scopes!("punctuation.definition.string.begin.lua"),
    );
    if !long {
        escapes(plan, text, range.start);
    }
    if closed {
        plan.push_layer(
            (range.end - delimiter as u32..end as u32).into(),
            scopes!("punctuation.definition.string.end.lua"),
        );
    }
}

fn escapes(plan: &mut Builder, text: &str, start: u32) {
    let bytes = text.as_bytes();
    let mut cursor = 1;
    while cursor < bytes.len() {
        if bytes[cursor] != b'\\' {
            cursor += 1;
            continue;
        }
        let slash = cursor;
        cursor += 1;
        let Some(&first) = bytes.get(cursor) else {
            break;
        };
        let mut scopes: Scopes = scopes!("constant.character.escape.lua");
        cursor += 1;
        match first {
            b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v' | b'\\' | b'\'' | b'"' | b'\n' => {}
            b'z' => {
                // TextMate receives one line at a time. The next physical line
                // remains string content even when Lua's escape consumes it.
                while matches!(bytes.get(cursor), Some(b' ' | b'\t')) {
                    cursor += 1;
                }
            }
            b'0'..=b'9' => {
                scopes = scopes!("constant.character.escape.byte.lua");
                let limit = (slash + 4).min(bytes.len());
                while cursor < limit && bytes[cursor].is_ascii_digit() {
                    cursor += 1;
                }
            }
            b'x' if bytes
                .get(cursor..cursor + 2)
                .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit)) =>
            {
                scopes = scopes!("constant.character.escape.byte.lua");
                cursor += 2;
            }
            b'u' if bytes.get(cursor) == Some(&b'{') => {
                let mut closing = cursor + 1;
                while bytes.get(closing).is_some_and(u8::is_ascii_hexdigit) {
                    closing += 1;
                }
                if closing > cursor + 1 && bytes.get(closing) == Some(&b'}') {
                    scopes = scopes!("constant.character.escape.unicode.lua");
                    cursor = closing + 1;
                } else {
                    scopes = scopes!("invalid.illegal.character.escape.lua");
                }
            }
            _ => scopes = scopes!("invalid.illegal.character.escape.lua"),
        }
        // An invalid escaped Unicode character is still one complete UTF-8
        // scalar. Never expose a byte boundary inside that character.
        while cursor < bytes.len() && !text.is_char_boundary(cursor) {
            cursor += 1;
        }
        plan.push_layer((start + slash as u32..start + cursor as u32).into(), scopes);
    }
}

pub(super) fn builtin(name: &str) -> bool {
    matches!(
        name,
        "assert"
            | "collectgarbage"
            | "dofile"
            | "error"
            | "getfenv"
            | "getmetatable"
            | "ipairs"
            | "load"
            | "loadfile"
            | "loadstring"
            | "module"
            | "next"
            | "pairs"
            | "pcall"
            | "print"
            | "rawequal"
            | "rawget"
            | "rawlen"
            | "rawset"
            | "require"
            | "select"
            | "setfenv"
            | "setmetatable"
            | "tonumber"
            | "tostring"
            | "type"
            | "unpack"
            | "xpcall"
    )
}

pub(super) fn library(name: &str) -> Option<Scopes> {
    let (library, member) = name.split_once('.')?;
    let constant = match library {
        "math" => matches!(member, "pi" | "huge" | "maxinteger" | "mininteger"),
        "utf8" => member == "charpattern",
        "io" => matches!(member, "stdin" | "stdout" | "stderr"),
        "package" => matches!(
            member,
            "config" | "cpath" | "loaded" | "loaders" | "path" | "preload" | "searchers"
        ),
        _ => false,
    };
    if constant {
        return Some(scopes!("constant.language.lua"));
    }
    let function = match library {
        "coroutine" => matches!(
            member,
            "create" | "isyieldable" | "close" | "resume" | "running" | "status" | "wrap" | "yield"
        ),
        "string" => matches!(
            member,
            "byte"
                | "char"
                | "dump"
                | "find"
                | "format"
                | "gmatch"
                | "gsub"
                | "len"
                | "lower"
                | "match"
                | "pack"
                | "packsize"
                | "rep"
                | "reverse"
                | "sub"
                | "unpack"
                | "upper"
        ),
        "table" => matches!(
            member,
            "concat"
                | "create"
                | "insert"
                | "maxn"
                | "move"
                | "pack"
                | "remove"
                | "sort"
                | "unpack"
        ),
        "math" => matches!(
            member,
            "abs"
                | "acos"
                | "asin"
                | "atan"
                | "atan2"
                | "ceil"
                | "cos"
                | "cosh"
                | "deg"
                | "exp"
                | "floor"
                | "fmod"
                | "frexp"
                | "ldexp"
                | "log"
                | "log10"
                | "max"
                | "min"
                | "modf"
                | "pow"
                | "rad"
                | "random"
                | "randomseed"
                | "sin"
                | "sinh"
                | "sqrt"
                | "tan"
                | "tanh"
                | "tointeger"
                | "type"
        ),
        "io" => matches!(
            member,
            "close"
                | "flush"
                | "input"
                | "lines"
                | "open"
                | "output"
                | "popen"
                | "read"
                | "tmpfile"
                | "type"
                | "write"
        ),
        "os" => matches!(
            member,
            "clock"
                | "date"
                | "difftime"
                | "execute"
                | "exit"
                | "getenv"
                | "remove"
                | "rename"
                | "setlocale"
                | "time"
                | "tmpname"
        ),
        "package" => matches!(member, "loadlib" | "seeall" | "searchpath"),
        "debug" => matches!(
            member,
            "debug"
                | "getfenv"
                | "setfenv"
                | "gethook"
                | "sethook"
                | "getinfo"
                | "getlocal"
                | "setlocal"
                | "getmetatable"
                | "setmetatable"
                | "getregistry"
                | "getupvalue"
                | "setupvalue"
                | "getuservalue"
                | "setuservalue"
                | "setCstacklimit"
                | "setcstacklimit"
                | "traceback"
                | "upvalueid"
                | "upvaluejoin"
        ),
        "bit32" => matches!(
            member,
            "arshift"
                | "band"
                | "bnot"
                | "bor"
                | "btest"
                | "bxor"
                | "extract"
                | "replace"
                | "lrotate"
                | "lshift"
                | "rrotate"
                | "rshift"
        ),
        "utf8" => matches!(member, "char" | "codes" | "codepoint" | "len" | "offset"),
        _ => false,
    };
    function.then_some(scopes!("support.function.library.lua"))
}
