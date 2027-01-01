//! Classify complete words at command and expression boundaries.

use super::{Op, Part};

pub(super) fn operator(word: &str) -> Option<Op> {
    Some(match word {
        "=" | "+=" | "-=" | "*=" | "/=" | "++=" => Op::Assignment,
        "==" | "!=" | "<" | ">" | "<=" | ">=" | "=~" | "!~" | "in" | "not-in" | "has"
        | "not-has" | "like" | "not-like" | "starts-with" | "ends-with" | "not-starts-with"
        | "not-ends-with" | "older-than" | "newer-than" => Op::Comparison,
        "and" | "or" | "xor" | "not" => Op::Logical,
        "+" | "-" | "*" | "/" | "//" | "**" | "++" | "mod" => Op::Arithmetic,
        "bit-and" | "bit-or" | "bit-xor" | "bit-shl" | "bit-shr" => Op::Bitwise,
        "=>" => Op::Arrow,
        _ if word.ends_with('>')
            && matches!(
                word.trim_end_matches('>'),
                "o" | "e" | "out" | "err" | "o+e" | "e+o" | "out+err" | "err+out"
            ) =>
        {
            Op::Redirect
        }
        _ => return None,
    })
}

// The Nu extension classifies command heads, including commands which VS Code
// treats as built-ins but which have no extra capture in the Zed query.
pub(super) fn builtin(name: &str) -> Option<Part> {
    Some(match name {
        "do" | "source" | "source-env" | "hide" | "hide-env" | "collect" | "run" => Part::Keyword,
        "echo" | "help" | "ignore" | "describe" | "scope" | "overlay" | "export-env" | "attr"
        | "commandline" | "polars" | "error" => Part::Head,
        "abbr" | "all" | "ansi" | "any" | "append" | "ast" | "bits" | "bytes" | "cal" | "cd"
        | "char" | "chunk-by" | "chunks" | "clear" | "columns" | "combinations" | "compact"
        | "complete" | "config" | "cp" | "date" | "debug" | "decode" | "default" | "detect"
        | "difference" | "drop" | "du" | "each" | "encode" | "enumerate" | "every" | "exec"
        | "exit" | "explain" | "explore" | "fill" | "find" | "first" | "flatten" | "format"
        | "from" | "generate" | "get" | "glob" | "grid" | "group-by" | "hash" | "headers"
        | "histogram" | "history" | "http" | "idx" | "input" | "insert" | "inspect"
        | "interleave" | "intersect" | "into" | "is-empty" | "is-not-empty" | "is-redirected"
        | "is-terminal" | "items" | "job" | "join" | "keybindings" | "kill" | "last" | "length"
        | "lines" | "load-env" | "ls" | "math" | "matrix" | "merge" | "metadata" | "mkdir"
        | "mktemp" | "move" | "mv" | "nu-check" | "nu-highlight" | "open" | "panic"
        | "par-each" | "parse" | "path" | "peek" | "permutations" | "plugin" | "port"
        | "prepend" | "print" | "ps" | "query" | "random" | "record" | "reduce" | "reject"
        | "rename" | "reverse" | "rm" | "roll" | "rotate" | "run-external" | "run-internal"
        | "save" | "schema" | "select" | "semver" | "seq" | "shuffle" | "skip" | "sleep"
        | "slice" | "sort" | "sort-by" | "split" | "start" | "stor" | "str" | "sys" | "table"
        | "take" | "tee" | "term" | "timeit" | "to" | "touch" | "transpose" | "tui" | "tutor"
        | "ulimit" | "umask" | "uname" | "union" | "uniq" | "uniq-by" | "unlet" | "update"
        | "upsert" | "url" | "values" | "version" | "view" | "watch" | "where" | "which"
        | "whoami" | "window" | "with-env" | "wrap" | "zip" => Part::Builtin,
        _ => return None,
    })
}

// Common two-word names are a single TextMate layer. Keep the word boundary
// as Zed highlights the head and the subcommand separately.
pub(super) fn subcommand(head: &str, next: &str) -> bool {
    match head {
        "str" => matches!(
            next,
            "contains"
                | "starts-with"
                | "ends-with"
                | "join"
                | "replace"
                | "length"
                | "trim"
                | "substring"
                | "downcase"
                | "upcase"
                | "capitalize"
                | "index-of"
                | "reverse"
                | "snake-case"
                | "kebab-case"
                | "title-case"
                | "expand"
        ),
        "path" => matches!(
            next,
            "basename"
                | "dirname"
                | "exists"
                | "expand"
                | "join"
                | "parse"
                | "relative-to"
                | "split"
                | "type"
                | "self"
        ),
        "from" | "to" => matches!(
            next,
            "json"
                | "csv"
                | "nuon"
                | "toml"
                | "yaml"
                | "yml"
                | "xml"
                | "tsv"
                | "text"
                | "md"
                | "html"
                | "msgpack"
                | "url"
                | "dotenv"
        ),
        "into" => matches!(
            next,
            "int"
                | "float"
                | "string"
                | "binary"
                | "bool"
                | "datetime"
                | "duration"
                | "filesize"
                | "record"
                | "value"
                | "sqlite"
        ),
        "math" => matches!(
            next,
            "sum"
                | "avg"
                | "abs"
                | "min"
                | "max"
                | "median"
                | "round"
                | "ceil"
                | "floor"
                | "sqrt"
                | "product"
                | "log"
        ),
        "date" => matches!(
            next,
            "now" | "diff" | "humanize" | "to-timezone" | "list-timezone"
        ),
        "http" => matches!(
            next,
            "get" | "post" | "put" | "head" | "delete" | "patch" | "options"
        ),
        "split" => matches!(next, "row" | "column" | "chars" | "list" | "words"),
        "format" => matches!(
            next,
            "date" | "duration" | "filesize" | "number" | "pattern"
        ),
        "error" => next == "make",
        "overlay" => matches!(next, "hide" | "list" | "new" | "use"),
        _ => false,
    }
}
