//! Small expression scanner for bindings in HTML dialects. These can be
//! fragments such as an argument list, a property path, or an unfinished
//! condition, with no surrounding module or script.

use super::{Fragment, Kind, Role};
use crate::{
    ascii, code,
    projection::{Scopes, Sink},
};
use std::ops::Range;

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Syntax {
    Js,
    Ts,
    Jsx,
    Tsx,
    Json,
}

#[derive(Clone, Copy)]
pub(super) struct Token(Syntax, Lexeme);

// Names follow the JavaScript and TypeScript projections in
// languages/typescript/src/{syntax,vscode/lexical}.rs.
macro_rules! roles {
    ($($part:ident => $kind:ident, $scope:literal;)+) => {
        #[derive(Clone,Copy)]
        enum Lexeme { $($part,)+ }
        impl Token {
            pub(super) fn zed(self)->Option<Kind> {
                use Lexeme::*;
                if matches!(self.1,QuoteBegin|QuoteEnd|TemplateBegin|TemplateEnd|Interpolation){return None;}
                Some(match self.1 {

                    StringKey if self.0 == Syntax::Json => Kind::JsonKey,
                    $($part=>Kind::$kind,)+
                })
            }
            pub(super) fn scopes(self)->Scopes {
                macro_rules! project {
                    ($suffix:literal) => {{
                        if matches!(self.1, Lexeme::Call | Lexeme::Method) {
                            &[concat!("meta.function-call", $suffix), concat!("entity.name.function", $suffix)]
                        } else {
                            match self.1 {$(Lexeme::$part=> &[concat!($scope, $suffix)],)+}
                        }
                    }};
                }
                match self.0 {
                    Syntax::Ts => project!(".ts"),
                    Syntax::Tsx => project!(".tsx"),
                    Syntax::Jsx => project!(".jsx"),
                    Syntax::Js => project!(".js"),
                    Syntax::Json => json(self.1),
                }
            }
        }
    }
}
roles! {
    Name=>Variable,"variable.other.readwrite";
    Object=>Variable,"variable.other.object";
    Member=>Property,"variable.other.property";
    Length=>Property,"support.variable.property";
    Call=>Function,"entity.name.function";
    Method=>Method,"entity.name.function";
    ClassName=>Type,"entity.name.type.class";
    This=>SpecialVariable,"variable.language.this";
    TrueFalse=>Boolean,"constant.language.boolean";
    Null=>BuiltinConstant,"constant.language.null";
    Undefined=>BuiltinConstant,"constant.language.undefined";
    Storage=>Declaration,"storage.type";
    Function=>Keyword,"storage.type.function";
    Class=>Keyword,"storage.type.class";
    Type=>Keyword,"storage.type.type";
    Interface=>Keyword,"storage.type.interface";
    TypeName=>BuiltinType,"support.type.primitive";
    Async=>Keyword,"storage.modifier.async";
    Flow=>Control,"keyword.control.flow";
    Conditional=>Control,"keyword.control.conditional";
    Loop=>Control,"keyword.control.loop";
    Switch=>Control,"keyword.control.switch";
    Exception=>Control,"keyword.control.trycatch";
    Import=>Import,"keyword.control.import";
    Export=>Import,"keyword.control.export";
    From=>Import,"keyword.control.from";
    As=>Keyword,"keyword.control.as";
    New=>Keyword,"keyword.operator.new";
    Test=>Keyword,"keyword.operator.expression";
    Arrow=>Operator,"storage.type.function.arrow";
    Round=>Bracket,"meta.brace.round";
    Square=>Bracket,"meta.brace.square";
    Curly=>Bracket,"punctuation.definition.block";
    Comma=>Delimiter,"punctuation.separator.comma";
    Semi=>Delimiter,"punctuation.terminator.statement";
    Colon=>Delimiter,"punctuation.separator.key-value";
    Dot=>Delimiter,"punctuation.accessor";
    Optional=>Delimiter,"punctuation.accessor.optional";
    Question=>Operator,"keyword.operator.ternary";
    Spread=>Operator,"keyword.operator.spread";
    Assign=>Operator,"keyword.operator.assignment";
    Equality=>Operator,"keyword.operator.comparison";
    Logical=>Operator,"keyword.operator.logical";
    Increment=>Operator,"keyword.operator.increment";
    Arithmetic=>Operator,"keyword.operator.arithmetic";
    Bitwise=>Operator,"keyword.operator.bitwise";
    Single=>String,"string.quoted.single";
    Double=>String,"string.quoted.double";
    StringKey=>String,"string.quoted.double";
    Template=>String,"string.template";
    TemplateBegin=>String,"punctuation.definition.string.template.begin";
    TemplateEnd=>String,"punctuation.definition.string.template.end";
    Interpolation=>Embedded,"meta.template.expression";
    SubstituteBegin=>Special,"punctuation.definition.template-expression.begin";
    SubstituteEnd=>Special,"punctuation.definition.template-expression.end";
    QuoteBegin=>String,"punctuation.definition.string.begin";
    QuoteEnd=>String,"punctuation.definition.string.end";
    Escape=>Escape,"constant.character.escape";
    Numeric=>Number,"constant.numeric.decimal";
    Hex=>Number,"constant.numeric.hex";
    Regexp=>Regex,"string.regexp";
    Line=>Comment,"comment.line.double-slash";
    Block=>Comment,"comment.block";
}

fn json(part: Lexeme) -> Scopes {
    use Lexeme::*;
    match part {
        StringKey => &["support.type.property-name.json"],
        Single | Double => &["string.quoted.double.json"],
        QuoteBegin => &["punctuation.definition.string.begin.json"],
        QuoteEnd => &["punctuation.definition.string.end.json"],
        Numeric => &["constant.numeric.json"],
        TrueFalse => &["constant.language.boolean.json"],
        Null => &["constant.language.null.json"],
        Escape => &["constant.character.escape.json"],
        Comma => &["punctuation.separator.dictionary.pair.json"],
        Colon => &["punctuation.separator.dictionary.key-value.json"],
        _ => &[],
    }
}

pub(crate) fn expression<'s, P>(
    source: &'s str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    scan(Syntax::Js, source, range, sink, wrap);
}

pub(crate) fn ts_expression<'s, P>(
    source: &'s str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    scan(Syntax::Ts, source, range, sink, wrap);
}

const MAX_TEMPLATES: usize = 24;

pub(crate) fn quoted(source: &str, start: usize) -> usize {
    quote_end(source, start, 0)
}

fn quote_end(source: &str, start: usize, level: usize) -> usize {
    let bytes = source.as_bytes();
    if bytes[start] != b'`' {
        return code::quoted_end(source, start);
    }
    let mut at = start + 1;
    while let Some(delta) = memchr::memchr3(b'`', b'\\', b'$', &bytes[at..]) {
        at += delta;
        match bytes[at] {
            b'`' => return at + 1,
            b'\\' => at = ascii::next_char(source, at + 1),
            _ if level < MAX_TEMPLATES && bytes.get(at + 1) == Some(&b'{') => {
                at = balanced(source, at + 1, level + 1)
            }
            _ => at += 1,
        }
    }
    bytes.len()
}

fn comment(bytes: &[u8], at: usize) -> Option<usize> {
    match bytes.get(at + 1) {
        Some(b'/') => Some(at + 2 + ascii::line_end(&bytes[at + 2..])),
        Some(b'*') => Some(code::block_comment_end(bytes, at, false)),
        _ => None,
    }
}

fn pattern_end(bytes: &[u8], start: usize) -> usize {
    let mut at = start + 1;
    let mut class = false;
    while let Some(&ch) = bytes.get(at) {
        match ch {
            b'\n' | b'\r' => break,
            b'\\' => at += (bytes.len() - at).min(2),
            b'/' if !class => {
                at += 1;
                while bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
                    at += 1;
                }
                return at;
            }
            _ => {
                if matches!(ch, b'[' | b']') {
                    class = ch == b'[';
                }
                at += 1;
            }
        }
    }
    at
}

/// Delimiter nesting is iterative. Only template literals reenter the scanner.
/// Unclosed expressions recover at the end of the supplied view.
pub(crate) fn balanced_end(source: &str, start: usize) -> usize {
    balanced(source, start, 0)
}
fn balanced(source: &str, start: usize, level: usize) -> usize {
    let b = source.as_bytes();
    let mut at = start;
    let mut expected = [0; 64];
    let mut depth = 0usize;
    let mut operand = true;
    while at < b.len() {
        let ch = b[at];
        match ch {
            b'\'' | b'"' | b'`' => {
                at = quote_end(source, at, level);
                operand = false;
                continue;
            }
            b'/' if matches!(b.get(at + 1), Some(b'/' | b'*')) => {
                at = comment(b, at).unwrap();
                continue;
            }
            b'/' if operand => {
                at = pattern_end(b, at);
                operand = false;
                continue;
            }
            b'(' | b'[' | b'{' => {
                if let Some(slot) = expected.get_mut(depth) {
                    *slot = match ch {
                        b'(' => b')',
                        b'[' => b']',
                        _ => b'}',
                    };
                }
                depth += 1;
                operand = true;
            }
            b')' | b']' | b'}' => {
                if depth == 0 {
                    return b.len();
                }
                if expected.get(depth - 1).is_some_and(|&right| right != ch) {
                    at += 1;
                    continue;
                }
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
                operand = false;
            }
            ch if ch.is_ascii_whitespace() => {}
            _ => operand = matches!(ch, b'=' | b'!' | b':' | b',' | b';' | b'?' | b'&' | b'|'),
        }
        at += 1;
    }
    at
}

fn name(word: &str, after: u8, property: bool, typed: bool) -> Lexeme {
    use Lexeme::*;
    if property {
        return match (word, after) {
            (_, b'(') => Method,
            ("length", _) => Length,
            _ => Member,
        };
    }
    match word {
        "true" | "false" => TrueFalse,
        "null" => Null,
        "undefined" => Undefined,
        "this" | "super" => This,
        "function" => Function,
        "var" | "let" | "const" => Storage,
        "class" => Class,
        "async" => Async,
        "await" | "return" | "yield" => Flow,
        "if" | "else" => Conditional,
        "switch" | "case" | "default" => Switch,
        "for" | "while" | "do" | "break" | "continue" => Loop,
        "throw" | "try" | "catch" | "finally" => Exception,
        "import" => Import,
        "export" => Export,
        "from" if matches!(after, b'\'' | b'"') => From,
        "new" => New,
        "typeof" | "delete" | "instanceof" | "in" | "of" | "void" => Test,
        "as" if typed => As,
        "interface" if typed => Interface,
        "type" if typed && after.is_ascii_alphabetic() => Type,
        "string" | "number" | "boolean" | "never" | "any" | "unknown" | "bigint" if typed => {
            TypeName
        }
        _ if after == b'(' => Call,
        _ if word.as_bytes()[0].is_ascii_uppercase() => ClassName,
        _ if after == b'.' => Object,
        _ => Name,
    }
}

fn punct(b: &[u8]) -> (Lexeme, usize) {
    use Lexeme::*;
    match b {
        [b'.', b'.', b'.', ..] => (Spread, 3),
        [b'=', b'>', ..] => (Arrow, 2),
        [b'?', b'.', ..] => (Optional, 2),
        [b'=' | b'!', b'=', b'=', ..] => (Equality, 3),
        [b'=' | b'!' | b'<' | b'>', b'=', ..] => (Equality, 2),
        [b'&', b'&', ..] | [b'|', b'|', ..] | [b'?', b'?', ..] => (Logical, 2),
        [b'+', b'+', ..] | [b'-', b'-', ..] => (Increment, 2),
        [
            b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^',
            b'=',
            ..,
        ] => (Assign, 2),
        [b'*', b'*', ..] => (Arithmetic, 2),
        _ => (
            match b[0] {
                b'(' | b')' => Round,
                b'[' | b']' => Square,
                b'{' | b'}' => Curly,
                b',' => Comma,
                b';' => Semi,
                b':' => Colon,
                b'.' => Dot,
                b'?' => Question,
                b'=' => Assign,
                b'<' | b'>' => Equality,
                b'!' => Logical,
                b'&' | b'|' | b'^' | b'~' => Bitwise,
                _ => Arithmetic,
            },
            1,
        ),
    }
}

pub(super) fn scan<'s, P>(
    syntax: Syntax,
    source: &'s str,
    r: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    emit(syntax, source, r, sink, &wrap, 0);
}

fn emit<'s, P>(
    syntax: Syntax,
    source: &'s str,
    r: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: &impl Fn(Fragment<'s>) -> P,
    level: usize,
) {
    use Lexeme::*;
    let src = &source[..r.end];
    let b = src.as_bytes();
    let mut at = r.start;
    let mut property = false;
    let mut operand = true;
    let role = |kind| wrap(Fragment(Role::Code(Token(syntax, kind))));
    while at < b.len() {
        let start = at;
        let ch = b[start];
        let part = match ch {
            c if c.is_ascii_whitespace() => {
                at += 1;
                continue;
            }
            b'/' if matches!(b.get(at + 1), Some(b'/' | b'*')) => {
                at = comment(b, start).unwrap();
                sink.token(
                    role(if b[start + 1] == b'/' { Line } else { Block }),
                    start..at,
                );
                continue;
            }
            b'/' if operand && (start == r.start || b[start - 1] != b'<') => {
                at = pattern_end(b, start);
                Regexp
            }
            b'\'' | b'"' | b'`' => {
                if ch == b'`' && level < MAX_TEMPLATES {
                    at = template(syntax, src, start, sink, wrap, level);
                    property = false;
                    operand = false;
                    continue;
                }
                at = quote_end(src, start, level);
                let tail = &b[at..];
                let closed = at > start + 1
                    && b[at - 1] == ch
                    && b[start + 1..at - 1]
                        .iter()
                        .rev()
                        .take_while(|&&byte| byte == b'\\')
                        .count()
                        .is_multiple_of(2);
                let end = at - usize::from(closed);
                let kind = match ch {
                    b'\'' => Single,
                    b'`' => Template,
                    _ if syntax == Syntax::Json
                        && tail.get(ascii::skip_spaces(tail)) == Some(&b':') =>
                    {
                        StringKey
                    }
                    _ => Double,
                };
                sink.token(role(kind), start..at);
                sink.token(role(QuoteBegin), start..start + 1);
                let mut cursor = start + 1;
                while let Some(i) = memchr::memchr(b'\\', &b[cursor..end]) {
                    let begin = cursor + i;
                    cursor = code::escaped_end(&src[..end], begin);
                    sink.token(role(Escape), begin..cursor);
                }
                if closed {
                    sink.token(role(QuoteEnd), end..at);
                }
                property = false;
                operand = false;
                continue;
            }
            c if c.is_ascii_digit()
                || (c == b'.' && b.get(at + 1).is_some_and(u8::is_ascii_digit)) =>
            {
                at = code::number_end(b, start, false);
                if b.get(at) == Some(&b'n') {
                    at += 1;
                }
                if b[start..at].starts_with(b"0x") || b[start..at].starts_with(b"0X") {
                    Hex
                } else {
                    Numeric
                }
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' | 128..=255 => {
                at = code::ident_end(src, start, b"$");
                if at == start {
                    at = ascii::next_char(src, start);
                    continue;
                }
                let tail = &b[at..];
                let after = tail
                    .get(ascii::skip_spaces(tail))
                    .copied()
                    .unwrap_or_default();
                name(
                    &src[start..at],
                    after,
                    property,
                    matches!(syntax, Syntax::Ts | Syntax::Tsx),
                )
            }
            _ => {
                let (kind, len) = punct(&b[start..]);
                at += len;
                kind
            }
        };
        sink.token(role(part), start..at);
        property = matches!(part, Dot | Optional);
        operand = matches!(
            part,
            Flow | New
                | Test
                | Arrow
                | Assign
                | Equality
                | Logical
                | Question
                | Comma
                | Colon
                | Semi
                | Arithmetic
                | Bitwise
        ) || matches!(ch, b'(' | b'[' | b'{');
    }
}

impl Fragment<'_> {
    pub(crate) fn is_substitution_end(self) -> bool {
        matches!(self.0, Role::Code(Token(_, Lexeme::SubstituteEnd)))
    }
}

fn template<'s, P>(
    syntax: Syntax,
    src: &'s str,
    start: usize,
    sink: &mut impl Sink<P>,
    wrap: &impl Fn(Fragment<'s>) -> P,
    level: usize,
) -> usize {
    use Lexeme::*;
    let role = |kind| wrap(Fragment(Role::Code(Token(syntax, kind))));
    let b = src.as_bytes();
    sink.open(role(Template), start);
    sink.token(role(TemplateBegin), start..start + 1);
    let mut at = start + 1;
    while at < b.len() {
        let Some(delta) = memchr::memchr3(b'`', b'\\', b'$', &b[at..]) else {
            at = b.len();
            break;
        };
        at += delta;
        match b[at] {
            b'`' => {
                sink.token(role(TemplateEnd), at..at + 1);
                at += 1;
                break;
            }
            b'\\' => {
                let end = code::escaped_end(src, at);
                sink.token(role(Escape), at..end);
                at = end;
            }
            _ if b.get(at + 1) == Some(&b'{') => {
                let end = balanced(src, at + 1, level + 1);
                let closed = b[end - 1] == b'}';
                let right = end - usize::from(closed);
                // Visitors that add their own scopes need the boundaries
                // of each nested expression, including one truncated at EOF.
                sink.open(role(Interpolation), at);
                sink.token(role(SubstituteBegin), at..at + 2);
                emit(syntax, src, at + 2..right, sink, wrap, level + 1);
                if closed {
                    sink.token(role(SubstituteEnd), right..end);
                }
                sink.close(end);
                at = end;
            }
            _ => at += 1,
        }
    }
    sink.close(at);
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matching_closer_respects_binding_syntax() {
        for input in [
            r#"{)变量}"#,
            r#"{/}/.test(value)}"#,
            r#"[`x ${`${a}`}`]"#,
            r#"(call(')') /* ) */)"#,
            r#"{list.map(x => <i>{x}</i>)}"#,
        ] {
            assert_eq!(
                balanced_end(&format!("{input}💡"), 0),
                input.len(),
                "{input}"
            );
        }
        assert_eq!(balanced_end("{)变量", 0), "{)变量".len());
    }
}
