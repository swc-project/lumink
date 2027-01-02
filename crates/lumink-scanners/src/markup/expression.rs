//! Small expression scanner for bindings in HTML dialects. These can be
//! fragments such as an argument list, a property path, or an unfinished
//! condition, with no surrounding module or script.

use super::{Fragment, Kind, Role};
use crate::{
    ascii, code, escape,
    projection::{Scopes, Sink},
};
use std::ops::Range;
use swc_next_simd::memchr::AsciiByteSet;

mod declarations;
mod objects;
mod signature;
pub(super) use declarations::statements;
#[cfg(feature = "vue")]
mod wxs;
#[cfg(feature = "vue")]
pub(crate) use wxs::wxs;

fn scope(names: Scopes) -> Fragment<'static> {
    Fragment(Role::ScriptScopes(names))
}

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
                if matches!(self.1,QuoteBegin|QuoteEnd|TemplateBegin|TemplateEnd|Interpolation|Substitution){return None;}
                Some(match self.1 {

                    StringKey if self.0 == Syntax::Json => Kind::JsonKey,
                    $($part=>Kind::$kind,)+
                })
            }
            pub(super) fn scopes(self)->Scopes {
                macro_rules! project {
                    ($suffix:literal) => {{
                        if matches!(self.1, Lexeme::Call | Lexeme::Method | Lexeme::GenericCall) {
                            &[concat!("meta.function-call", $suffix), concat!("entity.name.function", $suffix)]
                        } else {
                            match self.1 {$(Lexeme::$part=> &[concat!($scope, $suffix)],)+}
                        }
                    }};
                }
                match self.0 {
                    Syntax::Ts => project!(".ts"),
                    Syntax::Tsx => project!(".tsx"),
                    Syntax::Jsx => project!(".js.jsx"),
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
    ObjectLiteral=>Bracket,"meta.objectliteral";
    ObjectMember=>Property,"meta.object.member";
    ObjectKey=>Property,"meta.object-literal.key";
    ComputedKey=>Bracket,"meta.array.literal";
    Length=>Property,"support.variable.property";
    Call=>Function,"entity.name.function";
    Method=>Method,"entity.name.function";
    Tagged=>Function,"entity.name.function.tagged-template";
    GenericCall=>Function,"entity.name.function";
    TypeArgument=>Type,"entity.name.type";
    OptionalField=>Operator,"keyword.operator.optional";
    TypeOpen=>Bracket,"punctuation.definition.typeparameters.begin";
    TypeClose=>Bracket,"punctuation.definition.typeparameters.end";
    InterfaceName=>Type,"entity.name.type.interface";
    Field=>Property,"variable.object.property";
    FunctionName=>Function,"entity.name.function";
    FunctionHead=>Keyword,"storage.type.function";
    AnonymousFunction=>Keyword,"storage.type.function";
    InterfaceHead=>Keyword,"storage.type.interface";
    Parameter=>Parameter,"variable.parameter";
    CallPath=>Method,"meta.function-call";
    Callee=>Method,"entity.name.function";
    ClassName=>Type,"entity.name.type.class";
    This=>SpecialVariable,"variable.language.this";
    True=>Boolean,"constant.language.boolean.true";
    False=>Boolean,"constant.language.boolean.false";
    Null=>BuiltinConstant,"constant.language.null";
    Undefined=>BuiltinConstant,"constant.language.undefined";
    Storage=>Declaration,"storage.type";
    Function=>Keyword,"storage.type.function";
    Interface=>Keyword,"storage.type.interface";
    Class=>Keyword,"storage.type.class";
    Type=>Keyword,"storage.type.type";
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
    Relational=>Operator,"keyword.operator.relational";
    Shift=>Operator,"keyword.operator.bitwise.shift";
    ShiftAssign=>Operator,"keyword.operator.assignment.compound.bitwise";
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
    Substitution=>Embedded,"meta.embedded.line";
    SubstituteBegin=>Special,"punctuation.definition.template-expression.begin";
    SubstituteEnd=>Special,"punctuation.definition.template-expression.end";
    QuoteBegin=>String,"punctuation.definition.string.begin";
    QuoteEnd=>String,"punctuation.definition.string.end";
    Escape=>Escape,"constant.character.escape";
    Numeric=>Number,"constant.numeric.decimal";
    DecimalPoint=>Number,"meta.delimiter.decimal.period";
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
        True | False => &["constant.language.boolean.json"],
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
    emit::<true, _, _>(Syntax::Js, source, range, sink, &wrap, 0);
}

pub(crate) fn ts_expression<'s, P>(
    source: &'s str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    emit::<true, _, _>(Syntax::Ts, source, range, sink, &wrap, 0);
}

// Angular assigns its own scopes to object and array delimiters.
#[cfg(feature = "angular-html")]
pub(crate) fn ts_tokens<'s>(
    source: &'s str,
    range: Range<usize>,
    sink: &mut impl Sink<Fragment<'s>>,
) {
    scan(Syntax::Ts, source, range, sink, std::convert::identity);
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

fn escape_end(syntax: Syntax, src: &str, start: usize) -> usize {
    let b = src.as_bytes();
    let js = syntax != Syntax::Json;
    match b.get(start + 1) {
        Some(b'u') if js && b.get(start + 2) == Some(&b'{') => {
            let end = escape::hex(b, start + 3, usize::MAX);
            if end > start + 3 && b.get(end) == Some(&b'}') {
                end + 1
            } else {
                start + 2
            }
        }
        Some(b'u') => escape::hex(b, start + 2, 4),
        Some(b'x') if js => escape::hex(b, start + 2, 2),
        Some(b'0'..=b'7') if js => {
            escape::octal(b, start + 1, if b[start + 1] <= b'3' { 3 } else { 2 })
        }
        _ => ascii::next_char(src, start + 1),
    }
}

fn comment(bytes: &[u8], at: usize) -> Option<usize> {
    match bytes.get(at + 1) {
        Some(b'/') => Some(at + 2 + ascii::line_end(&bytes[at + 2..])),
        Some(b'*') => Some(code::block_comment_end(bytes, at, false)),
        _ => None,
    }
}

// Only inspect the token to the left of an actual slash. Each such lookup
// stops at the previous slash token, even across long runs of comments.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Operand,
    Property,
    Value,
}

impl Position {
    #[inline]
    fn after(part: Lexeme, ch: u8) -> Self {
        use Lexeme::*;
        match part {
            Dot | Optional => Position::Property,
            Assign | Colon | Comma | Question | Logical | Spread | Flow | Arithmetic | Bitwise
            | Equality | Relational | Shift | ShiftAssign | Test => Position::Operand,
            Round | Square if matches!(ch, b'(' | b'[') => Position::Operand,
            _ => Position::Value,
        }
    }
}

struct Slashes {
    start: usize,
    position: Position,
    retry_at: usize,
}

impl Slashes {
    fn new(start: usize) -> Self {
        Self {
            start,
            position: Position::Operand,
            retry_at: start,
        }
    }

    fn pattern_end(&mut self, bytes: &[u8], start: usize) -> Option<usize> {
        if start < self.retry_at {
            return None;
        }
        let mut at = start + 1;
        let mut class = false;
        while let Some(&ch) = bytes.get(at) {
            match ch {
                b'\n' | b'\r' => break,
                b'\\' if matches!(bytes.get(at + 1), Some(b'\r' | b'\n')) => break,
                b'\\' => at += (bytes.len() - at).min(2),
                b'/' if !class => {
                    at += 1;
                    while matches!(
                        bytes.get(at),
                        Some(b'd' | b'g' | b'i' | b'm' | b's' | b'u' | b'v' | b'y')
                    ) {
                        at += 1;
                    }
                    if bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
                        break;
                    }
                    return Some(at);
                }
                _ => {
                    if matches!(ch, b'[' | b']') {
                        class = ch == b'[';
                    }
                    at += 1;
                }
            }
        }
        // A broken character class can contain arbitrarily many slashes.
        // Revisit the scanned range as code without probing it again.
        self.retry_at = at;
        None
    }

    fn before(&self, src: &str, at: usize) -> Position {
        use Position::*;
        let run = src[self.start..at].trim_ascii_end();
        let bytes = run.as_bytes();
        match bytes.last() {
            None => self.position,
            Some(b'.') if bytes.ends_with(b"...") => Operand,
            Some(b'.') => Property,
            Some(b'+') if bytes.ends_with(b"++") => Value,
            Some(b'-') if bytes.ends_with(b"--") => Value,
            Some(b'<') if self.start + run.len() == at => Value, // JSX closing tag
            Some(
                b'(' | b'[' | b'{' | b'=' | b'!' | b':' | b',' | b';' | b'?' | b'&' | b'|' | b'+'
                | b'-' | b'*' | b'%' | b'^' | b'~' | b'<' | b'>',
            ) => Operand,
            Some(b'a'..=b'z') => {
                let mut from = bytes.len() - 1;
                while from > 0
                    && matches!(bytes[from - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'$' | 128..)
                {
                    from -= 1;
                }
                let left = bytes[..from].trim_ascii_end();
                if left.ends_with(b".") || left.is_empty() && self.position == Property {
                    return Value;
                }
                let word = &bytes[from..];
                if matches!(word, b"throw" | b"case")
                    || matches!(
                        name(word, 0, false, false),
                        Lexeme::Flow | Lexeme::New | Lexeme::Test
                    )
                {
                    Operand
                } else {
                    Value
                }
            }
            _ => Value,
        }
    }

    fn scan(&mut self, src: &str, at: usize) -> (Lexeme, usize) {
        let b = src.as_bytes();
        let before = self.before(src, at);
        let (kind, end, next) = if let Some(end) = comment(b, at) {
            (
                if b[at + 1] == b'/' {
                    Lexeme::Line
                } else {
                    Lexeme::Block
                },
                end,
                before,
            )
        } else if before == Position::Operand
            && let Some(end) = self.pattern_end(b, at)
        {
            (Lexeme::Regexp, end, Position::Value)
        } else {
            let (kind, len) = operator(&b[at..]);
            (kind, at + len, Position::Operand)
        };
        self.start = end;
        self.position = next;
        (kind, end)
    }
}

/// A failed regex probe can read past the end of a broken binding. Reuse
/// its limit across sibling bindings visited in source order.
#[derive(Default)]
pub(crate) struct Bindings {
    retry_at: usize,
}

impl Bindings {
    pub(crate) fn end(&mut self, source: &str, start: usize) -> usize {
        let mut slashes = Slashes::new(start);
        slashes.retry_at = self.retry_at;
        let end = matching(source, start, 0, &mut slashes, true);
        self.retry_at = slashes.retry_at;
        end
    }
}

/// Delimiter nesting is iterative. Only template literals reenter the scanner.
/// Unclosed expressions recover at the end of the supplied view.
pub(crate) fn balanced_end(source: &str, start: usize) -> usize {
    balanced(source, start, 0)
}
fn balanced(source: &str, start: usize, level: usize) -> usize {
    matching(source, start, level, &mut Slashes::new(start), false)
}

fn matching(
    source: &str,
    start: usize,
    level: usize,
    slashes: &mut Slashes,
    binding: bool,
) -> usize {
    let b = source.as_bytes();
    let mut at = start;
    let mut expected = [0; 64];
    let mut depth = 0usize;
    const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"'\"`/()[]{}");
    while let Some(delta) = SPECIAL.find(&b[at..]) {
        at += delta;
        let ch = b[at];
        match ch {
            b'\'' | b'"' | b'`' => {
                at = quote_end(source, at, level);
                continue;
            }
            b'/' => {
                at = slashes.scan(source, at).1;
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
            }
            b')' | b']' | b'}' => {
                if depth == 0 {
                    return b.len();
                }
                if expected.get(depth - 1).is_some_and(|&right| right != ch) {
                    // An unmatched '[' in a rejected regex must not hide
                    // a closing brace owned by the surrounding template.
                    if binding
                        && at < slashes.retry_at
                        && ch == b'}'
                        && let Some(parent) =
                            expected[..depth].iter().rposition(|&right| right == ch)
                    {
                        depth = parent + 1;
                    } else {
                        at += 1;
                        continue;
                    }
                }
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            _ => unreachable!(),
        }
        at += 1;
    }
    b.len()
}

#[inline]
fn name(word: &[u8], after: u8, property: bool, typed: bool) -> Lexeme {
    use Lexeme::*;
    if property {
        return match (word, after) {
            (_, b'`') => Tagged,
            (_, b'(') => Method,
            (b"length", _) => Length,
            _ => Member,
        };
    }
    match word {
        b"true" => True,
        b"false" => False,
        b"null" => Null,
        b"undefined" => Undefined,
        b"this" | b"super" => This,
        b"function" => Function,
        b"var" | b"let" | b"const" => Storage,
        b"class" => Class,
        b"async" => Async,
        b"await" | b"return" | b"yield" => Flow,
        b"if" | b"else" => Conditional,
        b"switch" | b"case" | b"default" => Switch,
        b"for" | b"while" | b"do" | b"break" | b"continue" => Loop,
        b"throw" | b"try" | b"catch" | b"finally" => Exception,
        b"import" => Import,
        b"export" => Export,
        b"from" if matches!(after, b'\'' | b'"') => From,
        b"new" => New,
        b"typeof" | b"delete" | b"instanceof" | b"in" | b"of" | b"void" => Test,
        b"as" if typed => As,
        b"interface" if typed => Interface,
        b"type" if typed && after.is_ascii_alphabetic() => Type,
        b"string" | b"number" | b"boolean" | b"never" | b"any" | b"unknown" | b"bigint"
            if typed =>
        {
            TypeName
        }
        _ if after == b'`' => Tagged,
        _ if after == b'(' => Call,
        _ if after == b'.' => Object,
        _ if word[0].is_ascii_uppercase() => ClassName,
        _ => Name,
    }
}

fn operator(b: &[u8]) -> (Lexeme, usize) {
    use Lexeme::*;
    match b {
        [b'.', b'.', b'.', ..] => (Spread, 3),
        [b'=', b'>', ..] => (Arrow, 2),
        [b'?', b'.', ..] => (Optional, 2),
        [b'=' | b'!', b'=', b'=', ..] => (Equality, 3),
        [b'=' | b'!', b'=', ..] => (Equality, 2),
        [b'<' | b'>', b'=', ..] => (Relational, 2),
        [b'>', b'>', b'>', b'=', ..] => (ShiftAssign, 4),
        [b'>', b'>', b'>', ..] => (Shift, 3),
        [b'<', b'<', b'=', ..] | [b'>', b'>', b'=', ..] => (ShiftAssign, 3),
        [b'<', b'<', ..] | [b'>', b'>', ..] => (Shift, 2),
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
                b'.' => Dot,
                b'?' => Question,
                b'=' => Assign,
                b'<' | b'>' => Relational,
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
    emit::<false, _, _>(syntax, source, r, sink, &wrap, 0);
}

// Probe only at the head of a dotted path. Trying again at each member
// would repeatedly scan the same suffix on long non-call expressions.
fn call_end(src: &str, mut at: usize) -> Option<usize> {
    let b = src.as_bytes();
    loop {
        at += match &b[at..] {
            [b'.', ..] => 1,
            [b'?', b'.', ..] => 2,
            _ => return None,
        };
        at += ascii::skip_spaces(&b[at..]);
        let end = code::ident_end(src, at, b"$");
        if end == at {
            return None;
        }
        at = end + ascii::skip_spaces(&b[end..]);
        if b.get(at) == Some(&b'(') {
            return Some(end);
        }
    }
}

#[derive(Default)]
struct Conditionals {
    depth: usize,
    question: Option<usize>,
    outer: Vec<usize>,
}

impl Conditionals {
    #[inline]
    fn punctuation(&mut self, ch: u8, kind: Lexeme) -> Lexeme {
        use Lexeme::*;
        match kind {
            Round | Square | Curly if matches!(ch, b'(' | b'[' | b'{') => self.depth += 1,
            Round | Square | Curly | Semi => {
                while self.question == Some(self.depth) {
                    self.question = self.outer.pop();
                }
                if ch != b';' {
                    self.depth = self.depth.saturating_sub(1);
                }
            }
            Question => {
                if let Some(depth) = self.question.replace(self.depth) {
                    self.outer.push(depth);
                }
            }
            Colon if self.question == Some(self.depth) => {
                self.question = self.outer.pop();
                return Question;
            }
            _ => {}
        }
        kind
    }
}

fn emit<'s, const OBJECTS: bool, P, S: Sink<P>>(
    syntax: Syntax,
    source: &'s str,
    r: Range<usize>,
    sink: &mut S,
    wrap: &impl Fn(Fragment<'s>) -> P,
    level: usize,
) {
    use Lexeme::*;
    let src = &source[..r.end];
    let b = src.as_bytes();
    let mut at = r.start;
    let mut position = Position::Operand;
    let mut objects = objects::Objects::default();
    let mut target_end = 0;
    // Untyped Zed uses the ordinary call and variable roles in function heads.
    let signatures = OBJECTS && (S::SCOPES || matches!(syntax, Syntax::Ts | Syntax::Tsx));
    let mut signature = signature::Signature::default();
    let mut conditionals = Conditionals::default();
    let mut slashes = Slashes::new(r.start);
    let role = |kind| wrap(Fragment(Role::Code(Token(syntax, kind))));
    while at < b.len() {
        let start = at;
        let ch = b[start];
        if ch.is_ascii_whitespace() {
            at += 1;
            continue;
        }
        let member = OBJECTS && objects.member(conditionals.depth, b, at, sink, &role);
        let part = match ch {
            b'/' => {
                let (kind, end) = slashes.scan(src, at);
                at = end;
                if matches!(kind, Line | Block) {
                    sink.token(role(kind), start..at);
                    continue;
                }
                kind
            }
            b'\'' | b'"' | b'`' => {
                if ch == b'`' && level < MAX_TEMPLATES {
                    at = template::<OBJECTS, _, _>(syntax, src, start, sink, wrap, level);
                    position = Position::Value;
                    continue;
                }
                at = quote_end(src, start, level);
                if S::SCOPES && member {
                    objects::key(b, start, at, sink, &role);
                }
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
                    cursor = escape_end(syntax, &src[..end], begin);
                    sink.token(role(Escape), begin..cursor);
                }
                if closed {
                    sink.token(role(QuoteEnd), end..at);
                }
                position = Position::Value;
                continue;
            }
            c if c.is_ascii_digit()
                || (c == b'.' && b.get(at + 1).is_some_and(u8::is_ascii_digit)) =>
            {
                at = code::number_end(b, start, false);
                if b.get(at) == Some(&b'n') {
                    at += 1;
                }
                if S::SCOPES && member {
                    objects::key(b, start, at, sink, &role);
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
                if member && objects::key(b, start, at, sink, &role) {
                    // A comment before the colon still needs its own token.
                    if b.get(at) == Some(&b':') {
                        sink.token(role(conditionals.punctuation(b':', Colon)), at..at + 1);
                        at += 1;
                        position = Position::Operand;
                    } else {
                        position = Position::Value;
                    }
                    continue;
                }
                let property = position == Position::Property;
                let word = &b[start..at];
                let tail = &b[at..];
                let skip = ascii::skip_spaces(tail);
                let after = tail.get(skip).copied().unwrap_or_default();
                let kind = name(
                    word,
                    after,
                    property,
                    matches!(syntax, Syntax::Ts | Syntax::Tsx),
                );
                let kind = if OBJECTS && matches!(kind, Function | Interface | Storage) {
                    if let Some(next) = signature.declaration(
                        src,
                        start..at,
                        Token(syntax, kind),
                        &mut conditionals,
                        signatures,
                        &mut |part, range| sink.token(role(part), range),
                    ) {
                        (at, position) = next;
                        continue;
                    }
                    if matches!(kind, Storage) {
                        signature.name(kind, start, at + skip, after, conditionals.depth)
                    } else {
                        kind
                    }
                } else if !signatures {
                    kind
                } else if after == b'<'
                    && skip == 0
                    && syntax == Syntax::Ts
                    && matches!(kind, Name | ClassName | Member)
                {
                    signature.generic(src, at, kind)
                } else {
                    signature.name(kind, start, at + skip, after, conditionals.depth)
                };
                if S::SCOPES
                    && syntax != Syntax::Json
                    && !property
                    && matches!(after, b'.' | b'?')
                    && matches!(kind, Object | This | Name | ClassName)
                    && let Some(end) = call_end(src, at + skip)
                {
                    target_end = end;
                    sink.token(role(CallPath), start..end);
                }
                let kind = if S::SCOPES && at == target_end && matches!(kind, Method) {
                    Callee
                } else {
                    kind
                };
                sink.token(role(kind), start..at);
                at += skip;
                position = Position::after(kind, ch);
                continue;
            }
            _ => {
                let (kind, len) = match ch {
                    b'(' | b')' => (Round, 1),
                    b'[' | b']' => (Square, 1),
                    b'{' | b'}' => (Curly, 1),
                    b',' => (Comma, 1),
                    b';' => (Semi, 1),
                    b':' => (Colon, 1),
                    _ => operator(&b[start..]),
                };
                at += len;
                let kind = if signatures
                    && ch == b'?'
                    && signature.in_list(conditionals.depth)
                    && b.get(at + ascii::skip_spaces(&b[at..])) == Some(&b':')
                {
                    OptionalField
                } else {
                    conditionals.punctuation(ch, kind)
                };
                if OBJECTS && ch == b'{' && position == Position::Operand {
                    objects.open(conditionals.depth, start, sink, &role);
                }
                if signatures {
                    signature.mark(start, ch, kind, conditionals.depth)
                } else {
                    kind
                }
            }
        };
        sink.token(role(part), start..at);
        if S::SCOPES
            && matches!(part, Numeric)
            && syntax != Syntax::Json
            && at > start + 1
            && let Some(index) = memchr::memchr(b'.', &b[start..at])
        {
            let dot = start + index;
            sink.token(role(DecimalPoint), dot..dot + 1);
        }
        if OBJECTS && matches!(ch, b')' | b']' | b'}') {
            objects.closer(conditionals.depth, b, at, sink);
        }
        position = Position::after(part, ch);
    }
    if OBJECTS {
        objects.finish(r.end, sink);
    }
}

impl Fragment<'_> {
    #[cfg(feature = "components")]
    pub(crate) fn is_reference(self) -> bool {
        use Lexeme::*;
        matches!(
            self.0,
            Role::Code(Token(
                Syntax::Ts | Syntax::Js,
                Name | Object | Call | CallPath
            ))
        )
    }

    pub(crate) fn is_substitution_end(self) -> bool {
        matches!(self.0, Role::Code(Token(_, Lexeme::SubstituteEnd)))
    }
}

fn template<'s, const OBJECTS: bool, P, S: Sink<P>>(
    syntax: Syntax,
    src: &'s str,
    start: usize,
    sink: &mut S,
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
                let end = escape_end(syntax, src, at);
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
                sink.open_scope(role(Substitution), at + 2);
                emit::<OBJECTS, _, _>(syntax, src, at + 2..right, sink, wrap, level + 1);
                sink.close_scope(right);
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
    fn escapes_stop_before_incomplete_digits_and_keep_json_rules_separate() {
        for (source, length) in [
            (r"\x4!", 3),
            (r"\u12?", 4),
            (r"\u{bad", 2),
            (r"\u{1F600}x", 9),
            (r"\3777", 4),
            (r"\407", 3),
            (r"\💡", 5),
        ] {
            assert_eq!(escape_end(Syntax::Ts, source, 0), length, "{source}");
        }
        assert_eq!(escape_end(Syntax::Json, r"\x41", 0), 2);
        assert_eq!(escape_end(Syntax::Json, r"\u{41}", 0), 2);
        assert_eq!(escape_end(Syntax::Json, r"\u0041", 0), 6);
    }

    #[test]
    fn matching_closer_respects_binding_syntax() {
        for input in [
            r#"{)变量}"#,
            r#"{/}/.test(value)}"#,
            r#"{items.some(x => /* why */ /\{/.test(x))}"#,
            r#"{() => { return /[}/]/.test(x) }}"#,
            r#"{x + /}/.source}"#,
            r#"{obj.return / 2 + i++ / 2}"#,
            r#"{obj./* key */return / 2}"#,
            r#"{a / /[}]/.test(s)}"#,
            r#"{() => { throw /* comment */ /\{/.source }}"#,
            r#"{`val ${xs.some(x => /\{/.test(x))}`}"#,
            r#"{xs.map(x => x / 2)}"#,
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
