//! Add statement scopes while scanning embedded JavaScript and TypeScript.
//! Strings, templates and complete call paths each advance the binding once.
use super::{Fragment, Lexeme, Role, Scopes, Sink, Syntax, Token, emit, scope};
use crate::{ascii, code};
use std::ops::Range;

const MAX_GROUPS: usize = 64;

pub(in crate::markup) fn statements<'s, P, S: Sink<P>>(
    syntax: Syntax,
    src: &'s str,
    range: Range<usize>,
    sink: &mut S,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    // Most JSX expressions are a name or property path. An expression without
    // a binding, grouped literal or word separator needs no statement stack.
    const CONTEXT: super::AsciiByteSet = super::AsciiByteSet::new(b"=[{( \t\r\n/'\"");
    if syntax == Syntax::Tsx && CONTEXT.find(&src.as_bytes()[range.clone()]).is_none() {
        return super::scan(syntax, src, range, sink, wrap);
    }
    if !S::SCOPES {
        return emit::<true, _, _>(syntax, src, range, sink, &wrap, 0);
    }
    let mut statements = Statements {
        // A match in a string or comment only enables the usual arrow lookahead.
        may_have_arrow: memchr::memmem::find(&src.as_bytes()[range.clone()], b"=>").is_some(),
        syntax,
        src: &src[..range.end],
        sink: sink.region(0, wrap),
        current: Context::default(),
        parent: None,
        outer: Vec::new(),
        parameters_end: 0,
        arrow_block: None,
        template: 0,
        previous: Lexeme::Semi,
        end: range.start,
    };
    let end = range.end;
    emit::<true, _, _>(
        syntax,
        src,
        range,
        &mut statements,
        &std::convert::identity,
        0,
    );
    statements.finish(end);
    while statements.parent.is_some() {
        statements.leave(end);
        statements.finish(end);
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum State {
    #[default]
    Outside,
    Import,
    Binding,
    Single,
    Annotation,
    Field,
    FieldType,
    ParameterType,
    Key,
    PatternEnd,
    Value,
}

#[derive(Default, Clone, Copy, Eq, PartialEq)]
enum Group {
    #[default]
    Script,
    Imports,
    Interface,
    Fields,
    TypeArguments,
    Function,
    FunctionExpression,
    Parameters,
    Block,
    FunctionBody,
    Array,
}

#[derive(Default)]
struct Context {
    group: Group,
    state: State,
    constant: bool,
    patterns: usize,
    depth: usize,
}

struct Statements<'s, S> {
    syntax: Syntax,
    src: &'s str,
    sink: S,
    current: Context,
    // A script containing a single level of blocks, arrays or named imports
    // needs no allocation for the surrounding statement.
    parent: Option<Context>,
    outer: Vec<Context>,
    parameters_end: usize,
    may_have_arrow: bool,
    arrow_block: Option<usize>,
    template: usize,
    previous: Lexeme,
    end: usize,
}

macro_rules! names {
    ($syntax:expr, $($name:literal),+ $(,)?) => {
        match $syntax {
            Syntax::Js => &[$(concat!($name, ".js")),+] as Scopes,
            Syntax::Tsx => &[$(concat!($name, ".tsx")),+] as Scopes,
            _ => &[$(concat!($name, ".ts")),+] as Scopes,
        }
    };
}

fn after_spaces(bytes: &[u8], at: usize) -> usize {
    at + ascii::skip_spaces(&bytes[at..])
}

// Only probe flat parameter lists. Nested calls cannot cause a second scan
// of an entire suffix, even when there is no closing parenthesis.
fn arrow_head(src: &str, at: usize) -> Option<(usize, usize)> {
    let bytes = src.as_bytes();
    let mut end;
    if bytes.get(at) == Some(&b'(') {
        end = after_spaces(bytes, at + 1);
        while bytes.get(end) != Some(&b')') {
            let name = code::ident_end(src, end, b"$");
            if name == end {
                return None;
            }
            end = after_spaces(bytes, name);
            if bytes.get(end) != Some(&b',') {
                break;
            }
            end = after_spaces(bytes, end + 1);
        }
        if bytes.get(end) != Some(&b')') {
            return None;
        }
        end += 1;
    } else {
        end = code::ident_end(src, at, b"$");
        if end == at {
            return None;
        }
    }
    Some((end, arrow_body(bytes, end)?))
}

fn arrow_body(bytes: &[u8], end: usize) -> Option<usize> {
    let arrow = after_spaces(bytes, end);
    bytes[arrow..]
        .starts_with(b"=>")
        .then(|| after_spaces(bytes, arrow + 2))
}

fn assigned_arrow(src: &str, end: usize) -> bool {
    let bytes = src.as_bytes();
    let assign = after_spaces(bytes, end);
    bytes.get(assign) == Some(&b'=') && arrow_head(src, after_spaces(bytes, assign + 1)).is_some()
}

fn continues_line(kind: Lexeme) -> bool {
    use Lexeme::*;
    matches!(
        kind,
        Dot | Optional
            | Comma
            | Assign
            | Arithmetic
            | Logical
            | Equality
            | Relational
            | Shift
            | ShiftAssign
            | Bitwise
            | Question
            | Colon
    )
}

impl<'s, S: Sink<Fragment<'s>>> Statements<'s, S> {
    fn finish_head(&mut self, at: usize) {
        if matches!(self.current.state, State::Annotation | State::FieldType) {
            self.sink.close(at);
        }
        if matches!(
            self.current.state,
            State::Annotation | State::Single | State::PatternEnd
        ) {
            self.sink.close(at);
        }
        self.current.state = State::Value;
    }

    fn finish(&mut self, at: usize) {
        if self.current.state == State::Outside {
            return;
        }
        self.finish_head(at);
        for _ in 0..self.current.patterns {
            self.sink.close(at);
        }
        self.current.patterns = 0;
        self.current.depth = 0;
        self.sink.close(at);
        self.current.state = State::Outside;
    }

    fn binding(&mut self, range: &Range<usize>) -> Scopes {
        if self.current.patterns == 0 {
            self.sink.open(
                scope(names!(self.syntax, "meta.var-single-variable.expr")),
                range.start,
            );
            self.current.state = State::Single;
        } else {
            let tail = &self.src.as_bytes()[range.end..];
            if tail.get(ascii::skip_spaces(tail)) == Some(&b':') {
                self.current.state = State::Key;
                return names!(self.syntax, "variable.object.property");
            }
            self.current.state = State::Value;
        }
        if self.may_have_arrow && assigned_arrow(self.src, range.end) {
            if self.current.constant {
                names!(
                    self.syntax,
                    "meta.definition.variable",
                    "variable.other.constant",
                    "entity.name.function"
                )
            } else {
                names!(
                    self.syntax,
                    "meta.definition.variable",
                    "variable.other.readwrite",
                    "entity.name.function"
                )
            }
        } else if self.current.constant {
            names!(
                self.syntax,
                "meta.definition.variable",
                "variable.other.constant"
            )
        } else {
            names!(
                self.syntax,
                "meta.definition.variable",
                "variable.other.readwrite"
            )
        }
    }

    fn enter(&mut self, group: Group, start: usize) {
        let names = match group {
            Group::Interface => &["meta.interface.ts"] as Scopes,
            Group::Fields => &["meta.object.type.ts"],
            Group::TypeArguments => &["meta.type.parameters.ts"],
            Group::FunctionExpression => names!(self.syntax, "meta.function.expression"),
            Group::Function => names!(self.syntax, "meta.function"),
            Group::Parameters => names!(self.syntax, "meta.parameters"),
            Group::Array => names!(self.syntax, "meta.array.literal"),
            _ => names!(self.syntax, "meta.block"),
        };
        self.sink.open(scope(names), start);
        if let Some(parent) = self.parent.replace(std::mem::take(&mut self.current)) {
            self.outer.push(parent);
        }
        self.current.group = if group == Group::FunctionExpression {
            Group::Function
        } else {
            group
        };
    }

    fn leave(&mut self, end: usize) {
        self.sink.close(end);
        if self.current.group == Group::FunctionBody {
            self.sink.close(end);
        }
        self.current = self.parent.take().unwrap();
        self.parent = self.outer.pop();
    }

    fn closes_group(&self, ch: u8) -> bool {
        self.current.depth == 0
            && self.current.patterns == 0
            && matches!(
                (self.current.group, ch),
                (
                    Group::Block | Group::Imports | Group::FunctionBody | Group::Fields,
                    b'}'
                ) | (Group::Array, b']')
                    | (Group::Parameters, b')')
                    | (Group::TypeArguments, b'>')
            )
    }

    fn import(&self, range: &Range<usize>) -> Scopes {
        if &self.src[range.clone()] == "as" {
            return names!(self.syntax, "keyword.control.as");
        }
        let tail = self.src[range.end..].trim_ascii_start();
        if tail
            .strip_prefix("as")
            .is_some_and(|s| s.starts_with(char::is_whitespace))
        {
            names!(self.syntax, "variable.other.readwrite")
        } else {
            names!(self.syntax, "variable.other.readwrite.alias")
        }
    }

    fn arrow(&mut self, range: &Range<usize>, start: usize) -> Option<Scopes> {
        let grouped = self.src.as_bytes()[range.start] == b'(';
        let (end, body) = if grouped {
            arrow_head(self.src, range.start)?
        } else {
            (range.end, arrow_body(self.src.as_bytes(), range.end)?)
        };
        let part = scope(names!(self.syntax, "meta.arrow"));
        if self.src.as_bytes().get(body) == Some(&b'{') {
            self.arrow_block = Some(body);
            self.sink.open(part, start);
        } else {
            self.sink.token(part, start..body);
        }
        if grouped {
            self.sink.token(
                scope(names!(self.syntax, "meta.parameters")),
                range.start..end,
            );
            self.parameters_end = end;
            self.current.depth += 1;
            Some(names!(
                self.syntax,
                "punctuation.definition.parameters.begin"
            ))
        } else {
            Some(names!(self.syntax, "variable.parameter"))
        }
    }

    fn parameter(&mut self, ch: u8) -> Scopes {
        match ch {
            b')' => {
                self.current.depth -= 1;
                names!(self.syntax, "punctuation.definition.parameters.end")
            }
            b',' => names!(self.syntax, "punctuation.separator.parameter"),
            _ => names!(self.syntax, "variable.parameter"),
        }
    }

    #[inline]
    fn advance(&mut self, kind: Lexeme, range: &Range<usize>) -> Option<Scopes> {
        use Lexeme::*;
        let at = range.start;
        let bytes = self.src.as_bytes();
        let ch = bytes[at];
        let previous = self.previous;
        let prev_end = self.end;
        self.end = range.end;
        if !matches!(kind, Line | Block) {
            self.previous = kind;
        }
        if at < self.parameters_end {
            return Some(self.parameter(ch));
        }
        let gap = &bytes[prev_end..at];
        let line = match gap {
            [] => false,
            [ch] => matches!(ch, b'\n' | b'\r'),
            _ => memchr::memchr2(b'\r', b'\n', gap).is_some(),
        };
        // The preceding arrow already includes the gap up to its body.
        let start = if line || matches!(previous, Arrow) {
            at
        } else {
            prev_end
        };
        if self.current.patterns == 0
            && self.current.depth == 0
            && self.current.state != State::Outside
        {
            if matches!(kind, Semi) {
                self.finish(at);
                return None;
            }
            if line
                && !matches!(previous, Storage | Arrow | Import | From)
                && !continues_line(previous)
                && !continues_line(kind)
                && !matches!(kind, From)
            {
                self.finish(prev_end);
            }
        }
        if matches!(kind, Line | Block) {
            return None;
        }
        // Keep the previous token and line boundary above, even when the
        // current expression cannot change a binding or introduce a scope.
        if matches!(self.current.state, State::Outside | State::Value)
            && matches!(
                self.current.group,
                Group::Script
                    | Group::Block
                    | Group::FunctionBody
                    | Group::Array
                    | Group::TypeArguments
            )
        {
            match kind {
                Curly | Square | Storage | Import | InterfaceHead | FunctionHead
                | AnonymousFunction | TypeOpen => {}
                Comma if self.current.state == State::Value && self.current.depth == 0 => {}
                Name | ClassName if matches!(previous, As) => {}
                Round if self.may_have_arrow => {}
                Name | ClassName | Member
                    if self.may_have_arrow
                        && bytes.get(after_spaces(bytes, range.end)) == Some(&b'=') => {}
                Round => return self.track_delimiter(ch),
                _ => return None,
            }
        }
        if self.outer.len() >= MAX_GROUPS - 1 || self.current.patterns >= MAX_GROUPS {
            return self.track_delimiter(ch);
        }
        if matches!(kind, TypeOpen) {
            self.enter(Group::TypeArguments, at);
            return None;
        }
        if self.current.group == Group::TypeArguments && ch == b'{' {
            self.enter(Group::Fields, at);
            return None;
        }
        if matches!(
            self.current.group,
            Group::Interface | Group::Fields | Group::Function | Group::Parameters
        ) {
            return self.signature(kind, range, start, ch, previous);
        }
        if self.current.depth == 0
            && matches!(kind, FunctionHead | AnonymousFunction | InterfaceHead)
        {
            let group = match kind {
                InterfaceHead => Group::Interface,
                AnonymousFunction => Group::FunctionExpression,
                _ => Group::Function,
            };
            self.enter(group, at);
            return None;
        }
        if matches!(previous, As)
            && matches!(kind, Name | ClassName)
            && self.current.group != Group::Imports
        {
            return Some(&["entity.name.type.ts"]);
        }
        if matches!(kind, Storage) && matches!(previous, As) {
            return Some(&["storage.modifier.ts"]);
        }

        if self.current.state == State::Import || self.current.group == Group::Imports {
            if ch == b'{' {
                self.enter(Group::Imports, at);
            } else if matches!(kind, Name | ClassName | As) {
                return Some(self.import(range));
            }
            return None;
        }
        if matches!(kind, Import | Storage)
            && self.current.state == State::Outside
            && self.current.depth == 0
            && (line || matches!(previous, Semi | Export | Curly))
        {
            self.begin(kind, range);
            return None;
        }

        // The arrow has already opened its scope, even if an incomplete
        // declaration left the scanner expecting a destructuring pattern.
        if self.arrow_block == Some(at) {
            self.arrow_block = None;
            self.enter(Group::FunctionBody, at);
            return None;
        }
        if self.current.depth == 0
            && self.current.state == State::Binding
            && matches!(ch, b'{' | b'[')
        {
            self.current.patterns += 1;
            let parent = if ch == b'{' {
                names!(self.syntax, "meta.object-binding-pattern-variable")
            } else {
                names!(self.syntax, "meta.array-binding-pattern-variable")
            };
            self.sink.open(scope(parent), at);
            return Some(pattern_mark(self.syntax, ch));
        }
        if ch == b'{'
            && (matches!(previous, Conditional | Exception | Loop | Arrow)
                || prev_end > 0 && bytes[prev_end - 1] == b')')
        {
            self.enter(Group::Block, at);
            return None;
        }
        let operand = matches!(
            previous,
            Assign | Comma | Flow | Semi | Colon | Arrow | Question
        ) || (prev_end > 0 && matches!(bytes[prev_end - 1], b'(' | b'['));
        if operand && ch == b'[' {
            self.enter(Group::Array, start);
            return None;
        }
        if self.may_have_arrow
            && operand
            && (ch == b'(' || matches!(kind, Name | ClassName))
            && let Some(names) = self.arrow(range, start)
        {
            return Some(names);
        }
        if self.may_have_arrow && matches!(kind, Member) && assigned_arrow(self.src, range.end) {
            return Some(names!(self.syntax, "entity.name.function"));
        }
        if matches!(ch, b'(' | b'[' | b'{') {
            self.current.depth += 1;
            return None;
        }
        if self.current.depth > 0 {
            if matches!(ch, b')' | b']' | b'}') {
                self.current.depth -= 1;
            }
            return None;
        }
        if self.current.state == State::Outside {
            return None;
        }
        self.declarator(kind, range, ch)
    }

    fn signature(
        &mut self,
        kind: Lexeme,
        range: &Range<usize>,
        start: usize,
        ch: u8,
        previous: Lexeme,
    ) -> Option<Scopes> {
        use Lexeme::*;
        let group = self.current.group;
        if self.current.depth != 0 {
            return self.track_delimiter(ch);
        }
        match (group, kind) {
            (Group::Interface, Curly) if ch == b'{' => self.current.group = Group::Fields,
            (Group::Function, FunctionName) => {
                return Some(names!(
                    self.syntax,
                    "meta.definition.function",
                    "entity.name.function"
                ));
            }
            (Group::Function, Round) if ch == b'(' => {
                self.enter(Group::Parameters, range.start);
                return Some(names!(
                    self.syntax,
                    "punctuation.definition.parameters.begin"
                ));
            }
            (Group::Function, Curly) if ch == b'{' => {
                self.finish(range.start);
                self.sink
                    .open(scope(names!(self.syntax, "meta.block")), range.start);
                self.current.group = Group::FunctionBody;
            }
            (Group::Fields, Field) => {
                self.finish(start);
                self.sink.open(scope(&["meta.field.declaration.ts"]), start);
                self.current.state = State::Field;
                return Some(&["meta.definition.property.ts", "variable.object.property.ts"]);
            }
            (Group::Parameters, Assign) => self.finish(range.start),
            (Group::Parameters | Group::Fields, Comma) => {
                self.finish(range.start);
                if group == Group::Parameters {
                    return Some(names!(self.syntax, "punctuation.separator.parameter"));
                }
            }
            (_, Square)
                if ch == b'['
                    && self.src.as_bytes().get(range.end) == Some(&b']')
                    && matches!(self.current.state, State::FieldType | State::ParameterType) =>
            {
                self.sink
                    .token(scope(&["meta.type.tuple.ts"]), range.start..range.end + 1);
                self.current.depth += 1;
            }
            (_, Colon)
                if self.syntax == Syntax::Ts
                    && matches!(self.current.state, State::Field | State::Outside) =>
            {
                self.sink
                    .open(scope(&["meta.type.annotation.ts"]), range.start);
                self.current.state = if group == Group::Fields && self.current.state == State::Field
                {
                    State::FieldType
                } else {
                    State::ParameterType
                };
                return Some(&["keyword.operator.type.annotation.ts"]);
            }
            (_, Name | ClassName)
                if matches!(self.current.state, State::FieldType | State::ParameterType) =>
            {
                return Some(&["entity.name.type.ts"]);
            }
            (Group::Parameters, Name | ClassName) if matches!(previous, Round | Comma) => {
                return Some(names!(self.syntax, "variable.parameter"));
            }
            _ => return self.track_delimiter(ch),
        }
        None
    }

    fn begin(&mut self, kind: Lexeme, range: &Range<usize>) {
        if matches!(kind, Lexeme::Import) {
            if !self.src[range.end..]
                .trim_ascii_start()
                .starts_with(['(', '.'])
            {
                self.sink
                    .open(scope(names!(self.syntax, "meta.import")), range.start);
                self.current.state = State::Import;
            }
        } else {
            self.sink
                .open(scope(names!(self.syntax, "meta.var.expr")), range.start);
            self.current.state = State::Binding;
            self.current.constant = &self.src.as_bytes()[range.clone()] == b"const";
        }
    }

    // Keep grouping balanced even when no new scope can open, including
    // beyond the scope limit.
    fn track_delimiter(&mut self, ch: u8) -> Option<Scopes> {
        match ch {
            b'(' | b'[' | b'{' => self.current.depth += 1,
            b')' | b']' | b'}' if self.current.depth > 0 => self.current.depth -= 1,
            b'}' | b']' if self.current.patterns != 0 => {
                self.current.patterns -= 1;
                self.current.state = State::PatternEnd;
                return Some(pattern_mark(self.syntax, ch));
            }
            _ => {}
        }
        None
    }

    fn declarator(&mut self, kind: Lexeme, range: &Range<usize>, ch: u8) -> Option<Scopes> {
        use Lexeme::*;
        let at = range.start;
        if self.current.state == State::PatternEnd {
            self.finish_head(at);
        }
        match kind {
            Curly | Square if self.current.patterns > 0 => {
                self.current.patterns -= 1;
                self.current.state = State::PatternEnd;
                Some(pattern_mark(self.syntax, ch))
            }
            Assign | Comma => {
                self.finish_head(at);
                if matches!(kind, Comma) {
                    self.current.state = State::Binding;
                }
                None
            }
            Name | ClassName if self.current.state == State::Annotation => {
                Some(&["entity.name.type.ts"])
            }
            Colon if self.current.state == State::Single => {
                self.sink.open(scope(&["meta.type.annotation.ts"]), at);
                self.current.state = State::Annotation;
                Some(&["keyword.operator.type.annotation.ts"])
            }
            Colon if self.current.state == State::Key => {
                self.current.state = State::Binding;
                Some(names!(self.syntax, "punctuation.destructuring"))
            }
            _ if self.current.state == State::Binding
                && (ch.is_ascii_alphabetic() || matches!(ch, b'_' | b'$' | 128..)) =>
            {
                Some(self.binding(range))
            }
            _ => None,
        }
    }
}

fn pattern_mark(syntax: Syntax, ch: u8) -> Scopes {
    if matches!(ch, b'{' | b'}') {
        names!(syntax, "punctuation.definition.binding-pattern.object")
    } else {
        names!(syntax, "punctuation.definition.binding-pattern.array")
    }
}

impl<'s, S: Sink<Fragment<'s>>> Sink<Fragment<'s>> for Statements<'s, S> {
    const SCOPES: bool = S::SCOPES;

    fn token(&mut self, mut part: Fragment<'s>, range: Range<usize>) {
        if self.template == 0
            && range.start >= self.end
            && let Role::Code(Token(_, kind)) = part.0
        {
            if matches!(
                kind,
                Lexeme::Round | Lexeme::Square | Lexeme::Curly | Lexeme::TypeClose
            ) && self.closes_group(self.src.as_bytes()[range.start])
            {
                self.finish(range.start);
                self.end = range.end;
                self.previous = kind;
                if self.current.group == Group::Parameters {
                    part = scope(names!(self.syntax, "punctuation.definition.parameters.end"));
                }
                self.sink.token(part, range);
                self.leave(self.end);
                return;
            }
            if let Some(names) = self.advance(kind, &range) {
                part = scope(names);
            }
        }
        self.sink.token(part, range);
    }

    fn open(&mut self, part: Fragment<'s>, start: usize) {
        self.template += 1;
        self.sink.open(part, start);
    }

    fn close(&mut self, end: usize) {
        self.template -= 1;
        if self.template == 0 {
            self.end = end;
            self.previous = Lexeme::Template;
        }
        self.sink.close(end);
    }
}
