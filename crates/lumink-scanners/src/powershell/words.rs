//! Case-insensitive names with bounded, allocation-free ASCII folding.

use crate::ascii::lowercase;

use super::{Operator, Part, Variable};

pub(super) fn keyword(word: &str) -> Option<Part> {
    Some(match lowercase(word, &mut [0; 16])? {
        "begin" | "break" | "catch" | "clean" | "continue" | "data" | "default" | "define"
        | "do" | "dynamicparam" | "else" | "elseif" | "end" | "exit" | "finally" | "for"
        | "foreach" | "from" | "if" | "in" | "inlinescript" | "parallel" | "param" | "process"
        | "return" | "sequence" | "switch" | "throw" | "trap" | "try" | "until" | "var"
        | "while" => Part::Keyword,
        "using" => Part::Using,
        "static" | "hidden" => Part::Modifier,
        "class" | "enum" | "function" | "filter" | "configuration" | "workflow" => {
            Part::Declaration
        }
        _ => return None,
    })
}

pub(super) fn attribute(word: &str) -> bool {
    matches!(
        lowercase(word, &mut [0; 24]),
        Some(
            "cmdletbinding"
                | "alias"
                | "outputtype"
                | "parameter"
                | "validatenotnull"
                | "validatenotnullorempty"
                | "validatecount"
                | "validateset"
                | "allownull"
                | "allowemptycollection"
                | "allowemptystring"
                | "validatescript"
                | "validaterange"
                | "validatepattern"
                | "validatelength"
                | "supportswildcards"
        )
    )
}

pub(super) fn scope(word: &str) -> bool {
    matches!(
        lowercase(word, &mut [0; 8]),
        Some("global" | "local" | "private" | "script" | "using" | "workflow")
    )
}

// EditorSyntax recognizes its approved verbs, a few reserved verbs, and
// native executables. Plain command names (including aliases) remain bare.
pub(super) fn cmdlet(name: &str) -> bool {
    if let Some((_, ext)) = name.rsplit_once('.')
        && matches!(
            lowercase(ext, &mut [0; 3]),
            Some("exe" | "bat" | "cmd" | "com")
        )
    {
        return true;
    }
    let Some((verb, noun)) = name.split_once('-') else {
        return false;
    };
    let mut buffer = [0; 12];
    let Some(verb) = lowercase(verb, &mut buffer) else {
        return false;
    };
    match verb {
        "foreach" | "where" | "sort" | "tee" => noun.eq_ignore_ascii_case("object"),
        "add" | "approve" | "assert" | "backup" | "block" | "build" | "checkpoint" | "clear"
        | "close" | "compare" | "complete" | "compress" | "confirm" | "connect" | "convert"
        | "convertfrom" | "convertto" | "copy" | "debug" | "deny" | "deploy" | "disable"
        | "disconnect" | "dismount" | "edit" | "enable" | "enter" | "exit" | "expand"
        | "export" | "find" | "format" | "get" | "grant" | "group" | "hide" | "import"
        | "initialize" | "install" | "invoke" | "join" | "limit" | "lock" | "measure" | "merge"
        | "mount" | "move" | "new" | "open" | "optimize" | "out" | "ping" | "pop" | "protect"
        | "publish" | "push" | "read" | "receive" | "redo" | "register" | "remove" | "rename"
        | "repair" | "request" | "reset" | "resize" | "resolve" | "restart" | "restore"
        | "resume" | "revoke" | "save" | "search" | "select" | "send" | "set" | "show" | "skip"
        | "split" | "start" | "step" | "stop" | "submit" | "suspend" | "switch" | "sync"
        | "test" | "trace" | "unblock" | "undo" | "uninstall" | "unlock" | "unprotect"
        | "unpublish" | "unregister" | "update" | "use" | "wait" | "watch" | "write" => {
            !noun.is_empty()
        }
        _ => false,
    }
}

pub(super) fn variable(word: &str) -> Variable {
    let mut buffer = [0; 40];
    let Some(name) = lowercase(word, &mut buffer) else {
        return Variable::Named;
    };
    match name {
        "true" | "false" | "null" => Variable::Language,
        "error" | "executioncontext" | "host" | "home" | "pid" | "pshome" | "psversiontable"
        | "shellid" => Variable::Constant,
        "$" | "^" | "?" | "_" | "args" | "consolefilename" | "event" | "eventargs"
        | "eventsubscriber" | "foreach" | "input" | "lastexitcode" | "matches" | "myinvocation"
        | "nestedpromptlevel" | "profile" | "psboundparameters" | "pscmdlet" | "psculture"
        | "psdebugcontext" | "psitem" | "pscommandpath" | "psscriptroot" | "psuiculture"
        | "pwd" | "sender" | "sourceargs" | "sourceeventargs" | "stacktrace" | "switch"
        | "this" => Variable::Automatic,
        "confirmpreference"
        | "debugpreference"
        | "erroractionpreference"
        | "errorview"
        | "formatenumerationlimit"
        | "informationpreference"
        | "logcommandhealthevent"
        | "logcommandlifecycleevent"
        | "logenginehealthevent"
        | "logenginelifecycleevent"
        | "logproviderhealthevent"
        | "logproviderlifecycleevent"
        | "maximumaliascount"
        | "maximumdrivecount"
        | "maximumerrorcount"
        | "maximumfunctioncount"
        | "maximumhistorycount"
        | "maximumvariablecount"
        | "ofs"
        | "outputencoding"
        | "psdefaultparametervalues"
        | "psemailserver"
        | "psmoduleautoloadingpreference"
        | "pssenderinfo"
        | "pssessionapplicationname"
        | "pssessionconfigurationname"
        | "pssessionoption"
        | "progresspreference"
        | "verbosepreference"
        | "warningpreference"
        | "whatifpreference" => Variable::Preference,
        _ => Variable::Named,
    }
}

pub(super) fn operator(word: &str) -> Option<Operator> {
    let mut buffer = [0; 12];
    let op = lowercase(word, &mut buffer)?;
    Some(match op {
        "and" | "or" | "not" | "xor" => Operator::Logic,
        "band" | "bor" | "bnot" | "bxor" | "shl" | "shr" => Operator::Bits,
        "f" => Operator::Format,
        "join" | "split" | "isplit" | "csplit" => Operator::Unary,
        "as" | "is" | "isnot" | "in" | "contains" => Operator::Comparison,
        _ => match op.strip_prefix(['c', 'i']).unwrap_or(op) {
            "eq" | "ne" | "gt" | "ge" | "lt" | "le" | "like" | "notlike" | "match" | "notmatch"
            | "contains" | "notcontains" | "in" | "notin" | "replace" => Operator::Comparison,
            _ => return None,
        },
    })
}
