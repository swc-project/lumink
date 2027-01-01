//! Editor vocabularies from bajrangCoder/zed-laravel-blade 0.2.9
//! (both blade and php_only) and laravel/vs-code-extension 2.0.1
//! (syntaxes/blade.tmLanguage.json, blob 09de264f).

use super::{
    Blade, Directive, Part, Scopes,
    php::{Call, Token},
};
use crate::{ascii, markup::Kind};

pub(super) fn zed(_: Blade, part: Part<'_>) -> Option<Kind> {
    Some(match part {
        Part::Html(f) => match f.zed()? {
            Kind::HtmlBracket => Kind::Bracket,
            Kind::HtmlDelimiter => Kind::Delimiter,
            kind => kind,
        },
        Part::Comment => Kind::Comment,
        Part::Escape => Kind::Escape,
        Part::EchoStart
        | Part::EchoEnd
        | Part::Open
        | Part::Close
        | Part::TagStart
        | Part::TagEnd => Kind::Bracket,
        Part::Name(d) | Part::HeadName(d) => match d {
            Directive::Control => Kind::Keyword,
            Directive::Constant => Kind::Constant,
            Directive::Method => Kind::Method,
            Directive::Macro => Kind::Macro,
            Directive::Attribute => Kind::Attribute,
            Directive::Inline | Directive::Custom => Kind::Call,
        },
        Part::Attribute => Kind::Attribute,
        Part::Equals => Kind::Delimiter,
        Part::Quote(_, _) => Kind::String,
        Part::Argument => Kind::Parameter,
        Part::BlockStart | Part::BlockEnd => Kind::Macro,
        Part::Code(token) => return php_kind(token),
        Part::CommentStart
        | Part::CommentEnd
        | Part::Echo
        | Part::Directive(_)
        | Part::Head(_)
        | Part::Php
        | Part::Block
        | Part::Tag { .. }
        | Part::Binding => return None,
    })
}

fn php_kind(token: Token<'_>) -> Option<Kind> {
    Some(match token {
        Token::String(_) => Kind::String,
        Token::Escape => Kind::Escape,
        Token::Variable { this: true } => Kind::BuiltinVariable,
        Token::Variable { this: false } => Kind::Variable,
        Token::Comment(_) => Kind::Comment,
        Token::Number { float: true, .. } => Kind::Float,
        Token::Number { float: false, .. } => Kind::Number,
        Token::Callable(Call::Method, _) => Kind::FunctionMethodCall,
        Token::Callable(Call::Nullsafe, _) => Kind::Method,
        Token::Callable(Call::Function, "array" | "list" | "exit") => Kind::Builtin,
        Token::Callable(..) => Kind::Call,
        Token::Class => Kind::Type,
        Token::ClassConstant(_) => Kind::Constant,
        Token::Constructor => Kind::Constructor,
        Token::Property => Kind::VariableMember,
        Token::ArgumentStart
        | Token::ArgumentEnd
        | Token::Symbol("(" | ")" | "[" | "]" | "{" | "}" | "#[") => Kind::Bracket,
        Token::Symbol("," | ";" | ":" | "\\") => Kind::Delimiter,
        Token::Symbol("??" | "?") => Kind::Conditional,
        Token::Symbol(_) => Kind::Operator,
        Token::Word(word) => match word {
            "as" | "instanceof" | "and" | "or" | "xor" => Kind::KeywordOperator,
            "true" | "false" | "TRUE" | "FALSE" => Kind::Boolean,
            "null" | "NULL" => Kind::BuiltinConstant,
            "function" | "fn" => Kind::Function,
            "if" | "elseif" | "else" | "switch" | "case" | "match" => Kind::Conditional,
            "for" | "foreach" | "while" | "do" | "break" | "continue" => Kind::Repeat,
            "try" | "throw" | "catch" | "finally" => Kind::Exception,
            "return" | "yield" | "exit" => Kind::Return,
            "include" | "require" | "use" | "include_once" | "require_once" => Kind::Import,
            "class" | "enum" | "interface" | "trait" | "namespace" => Kind::Type,
            "echo" | "new" | "print" | "unset" | "clone" | "default" | "global" | "const"
            | "public" | "private" | "protected" | "static" => Kind::Keyword,
            _ if word.starts_with("__") && word.ends_with("__") => Kind::BuiltinConstant,
            _ if word.bytes().all(|b| !b.is_ascii_lowercase()) => Kind::Constant,
            _ => return None,
        },
        Token::Dollar
        | Token::Call(_)
        | Token::QuoteStart
        | Token::QuoteEnd
        | Token::Period
        | Token::CommentMark => return None,
    })
}

pub(super) fn vscode(_: Blade, part: Part<'_>) -> Scopes {
    match part {
        Part::Html(f) => f.vscode(),
        Part::Comment => &["comment.block.blade"],
        Part::CommentStart => &["punctuation.definition.comment.begin.blade"],
        Part::CommentEnd => &["punctuation.definition.comment.end.blade"],
        Part::Echo => &["meta.function.echo.blade"],
        Part::EchoStart => &["support.function.construct.begin.blade"],
        Part::EchoEnd => &["support.function.construct.end.blade"],
        Part::Escape => &["constant.character.escape.php"],
        Part::Directive(Directive::Custom) => &["meta.directive.custom.blade"],
        Part::Directive(_) => &["meta.directive.blade"],
        Part::Name(Directive::Custom) | Part::Head(Directive::Custom) => {
            &["entity.name.function.blade"]
        }
        Part::Name(_) | Part::Head(_) => &["keyword.blade"],
        Part::HeadName(_) => &[],
        Part::Open => &["begin.bracket.round.blade.php"],
        Part::Close => &["end.bracket.round.blade.php"],
        Part::Argument => &[],
        Part::Php => &["source.php"],
        Part::Block => &["meta.embedded.block.blade"],
        Part::BlockStart | Part::TagStart => &["punctuation.section.embedded.begin.php"],
        Part::BlockEnd | Part::TagEnd => &["punctuation.section.embedded.end.php"],
        Part::Tag { multiline: true } => &["meta.embedded.block.php"],
        Part::Tag { multiline: false } => &["meta.embedded.line.php"],
        // User-defined binding names keep the static prefix of the dynamic scope.
        Part::Binding => &["meta.attribute.unrecognized.html"],
        Part::Attribute => &["entity.other.attribute-name.html"],
        Part::Equals => &["punctuation.separator.key-value.html"],
        Part::Quote(b'"', false) => &["string.quoted.double.html"],
        Part::Quote(b'"', true) => &[
            "string.quoted.double.html",
            "punctuation.definition.string.end.html",
        ],
        Part::Quote(_, false) => &["string.quoted.single.html"],
        Part::Quote(_, true) => &[
            "string.quoted.single.html",
            "punctuation.definition.string.end.html",
        ],
        Part::Code(token) => php_scopes(token),
    }
}

fn php_scopes(token: Token<'_>) -> Scopes {
    match token {
        Token::Variable { this: true } => &["variable.language.this.php"],
        Token::Variable { this: false } => &["variable.other.php"],
        Token::Dollar => &["punctuation.definition.variable.php"],
        Token::String(b'\'') => &["string.quoted.single.php"],
        Token::String(b'"') => &["string.quoted.double.php"],
        Token::String(_) => &["string.interpolated.php"],
        Token::QuoteStart => &["punctuation.definition.string.begin.php"],
        Token::QuoteEnd => &["punctuation.definition.string.end.php"],
        Token::Escape => &["constant.character.escape.php"],
        Token::Comment(b'*') => &["comment.block.php"],
        Token::Comment(b'/') => &["comment.line.double-slash.php"],
        Token::Comment(_) => &["comment.line.number-sign.php"],
        Token::CommentMark => &["punctuation.definition.comment.php"],
        Token::Number { radix: 16, .. } => &["constant.numeric.hex.php"],
        Token::Number { radix: 8, .. } => &["constant.numeric.octal.php"],
        Token::Number { radix: 2, .. } => &["constant.numeric.binary.php"],
        Token::Number { .. } => &["constant.numeric.decimal.php"],
        Token::Period => &["punctuation.separator.decimal.period.php"],
        Token::Class => &["entity.name.class.php"],
        Token::ClassConstant("class") => &["keyword.other.class.php"],
        Token::ClassConstant(_) => &["constant.other.class.php"],
        Token::Constructor => &["support.class.php"],
        Token::Property => &["variable.other.property.php"],
        Token::Call(Call::Method | Call::Nullsafe) => &["meta.method-call.php"],
        Token::Call(Call::Static) => &["meta.method-call.static.php"],
        Token::Call(Call::Function) => &["meta.function-call.php"],
        Token::ArgumentStart => &["punctuation.definition.arguments.begin.bracket.round.php"],
        Token::ArgumentEnd => &["punctuation.definition.arguments.end.bracket.round.php"],
        Token::Callable(Call::Function, name) => php_function(name),
        Token::Callable(..) => &["entity.name.function.php"],
        Token::Word(name) => match name {
            "true" | "false" | "null" | "TRUE" | "FALSE" | "NULL" => &["constant.language.php"],
            "echo" | "print" => &["support.function.construct.output.php"],
            "if" => &["keyword.control.if.php"],
            "elseif" => &["keyword.control.elseif.php"],
            "else" => &["keyword.control.else.php"],
            "foreach" => &["keyword.control.foreach.php"],
            "for" => &["keyword.control.for.php"],
            "while" => &["keyword.control.while.php"],
            "return" => &["keyword.control.return.php"],
            "new" => &["keyword.other.new.php"],
            "as" | "and" | "or" | "xor" => &["keyword.operator.logical.php"],
            "instanceof" => &["keyword.operator.comparison.php"],
            "fn" | "function" => &["storage.type.function.php"],
            _ => &["constant.other.php"],
        },
        Token::Symbol(op) => match op {
            "(" => &["punctuation.definition.begin.bracket.round.php"],
            ")" => &["punctuation.definition.end.bracket.round.php"],
            "[" => &["punctuation.section.array.begin.php"],
            "]" => &["punctuation.section.array.end.php"],
            "{" => &["punctuation.definition.begin.bracket.curly.php"],
            "}" => &["punctuation.definition.end.bracket.curly.php"],
            ";" => &["punctuation.terminator.expression.php"],
            "," => &["punctuation.separator.delimiter.php"],
            ":" => &["punctuation.terminator.statement.php"],
            "\\" => &["punctuation.separator.inheritance.php"],
            "->" | "::" | "?->" => &["keyword.operator.class.php"],
            "." => &["keyword.operator.string.php"],
            "=>" => &["keyword.operator.key.php"],
            "&&" | "||" | "!" => &["keyword.operator.logical.php"],
            "==" | "===" | "!=" | "<>" | "!==" | "<" | ">" | "<=" | ">=" | "<=>" => {
                &["keyword.operator.comparison.php"]
            }
            "=" | ".=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "**=" | "<<="
            | ">>=" | "??=" => &["keyword.operator.assignment.php"],
            "+" | "-" | "*" | "**" | "/" | "%" => &["keyword.operator.arithmetic.php"],
            "&" | "|" | "^" | "~" | "<<" | ">>" => &["keyword.operator.bitwise.php"],
            "++" | "--" => &["keyword.operator.increment-decrement.php"],
            _ => &[],
        },
    }
}

fn php_function(name: &str) -> Scopes {
    match ascii::lowercase(name, &mut [0; 16]).unwrap_or(name) {
        "isset" | "empty" | "unset" | "array" | "list" | "exit" | "die" => {
            &["support.function.construct.php"]
        }
        "count" | "array_key_exists" | "array_filter" | "array_map" | "array_merge"
        | "array_keys" | "array_values" | "in_array" | "range" => &["support.function.array.php"],
        "abs" | "acos" | "acosh" | "asin" | "asinh" | "atan" | "atan2" | "atanh"
        | "base_convert" | "bindec" | "ceil" | "cos" | "cosh" | "decbin" | "dechex" | "decoct"
        | "deg2rad" | "exp" | "expm1" | "fdiv" | "floor" | "fmod" | "fpow" | "getrandmax"
        | "hexdec" | "hypot" | "intdiv" | "is_finite" | "is_infinite" | "is_nan" | "lcg_value"
        | "log" | "log10" | "log1p" | "max" | "min" | "mt_getrandmax" | "mt_rand" | "mt_srand"
        | "octdec" | "pi" | "pow" | "rad2deg" | "rand" | "round" | "sin" | "sinh" | "sqrt"
        | "srand" | "tan" | "tanh" => &["support.function.math.php"],
        "strtolower" | "strtoupper" | "strlen" | "trim" | "ucfirst" | "ucwords" | "substr"
        | "sprintf" | "implode" | "explode" | "str_replace" | "htmlspecialchars" => {
            &["support.function.string.php"]
        }
        _ => &["entity.name.function.php"],
    }
}
