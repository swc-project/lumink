//! Scan statement heads once, then dispatch by the first byte in each context.
//! Block nesting lives on an explicit stack. Expression nesting is bounded so
//! broken input cannot exhaust the call stack.

use memchr::{memchr3, memmem};
use swc_next_simd::memchr::AsciiByteSet;

use super::{Entity, Group, Part, Stylesheet, Stylesheet::*};
use crate::{ascii, projection::Sink};

pub(super) fn scan<'a>(lang: Stylesheet, source: &'a str, sink: &mut impl Sink<Part<'a>>) {
    let mut blocks = super::Blocks::default();
    piece(lang, source, sink, &mut blocks);
    blocks.finish(sink, source.len());
}

pub(super) fn piece<'a>(
    lang: Stylesheet,
    source: &'a str,
    sink: &mut impl Sink<Part<'a>>,
    blocks: &mut super::Blocks<'a>,
) {
    let start = if source.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    Scanner {
        lang,
        source,
        sink,
        pos: start,
    }
    .document(&mut blocks.0);
}

struct Scanner<'a, 's, S> {
    lang: Stylesheet,
    source: &'a str,
    sink: &'s mut S,
    pos: usize,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Context<'a> {
    Selector,
    Value,
    Rule(&'a str),
    Attribute,
    Media,
    Parameters,
    Keyframes,
    Interpolation,
}

impl Stylesheet {
    fn indented(self) -> bool {
        matches!(self, Sass | Stylus)
    }

    fn dollar(self) -> bool {
        matches!(self, Scss | Sass | Stylus)
    }
}

const MAX_DEPTH: u8 = 32;

impl<'a, S: Sink<Part<'a>>> Scanner<'a, '_, S> {
    fn bytes(&self) -> &'a [u8] {
        self.source.as_bytes()
    }

    fn here(&self) -> u8 {
        self.bytes().get(self.pos).copied().unwrap_or_default()
    }

    fn next(&self) -> u8 {
        self.bytes().get(self.pos + 1).copied().unwrap_or_default()
    }

    fn take(&mut self, part: Part<'a>, len: usize) {
        let start = self.pos;
        self.pos += len;
        self.sink.token(part, start..self.pos);
    }

    fn spaces(&mut self) {
        self.pos += ascii::skip_spaces(&self.bytes()[self.pos..]);
    }

    fn document(&mut self, blocks: &mut Vec<&'a str>) {
        while self.pos < self.source.len() {
            match self.here() {
                b' ' | b'\t' => self.spaces(),
                b'\r' | b'\n' | b'\x0c' => self.pos += 1,
                b'/' if self.comment() => {}
                b';' => self.take(Part::Terminator, 1),
                b'}' => {
                    let block = blocks.pop();
                    // Less's closing brace belongs to the containing context.
                    if block.is_some() && self.lang == Less {
                        self.sink.close(self.pos);
                    }
                    self.take(Part::BlockEnd(block.unwrap_or("")), 1);
                    if block.is_some() && self.lang != Less {
                        self.sink.close(self.pos);
                    }
                }
                _ => {
                    let header = self.statement(blocks.last().copied());
                    if self.here() == b'{' {
                        self.sink.open(Part::Block(header), self.pos);
                        self.take(Part::BlockStart(header), 1);
                        blocks.push(header);
                    }
                }
            }
        }
    }

    /// A header ends at the opening brace, which the document loop consumes.
    /// The return value identifies group rules such as media and keyframes.
    fn statement(&mut self, block: Option<&'a str>) -> &'a str {
        let start = self.pos;
        let first = self.here();
        let bytes = self.bytes();
        let prefixed = first == b'@' || (self.lang.dollar() && first == b'$');
        let name = start + usize::from(prefixed);
        let end = name_end(self.source, name);
        let separator = end + ascii::skip_spaces(&bytes[end..]);
        let tail = &bytes[separator..];
        if end > name {
            let colon = tail.starts_with(b":") && !tail.starts_with(b"::");
            let rule = &self.source[name..end];
            if first == b'@' && !(self.lang == Less && colon) {
                self.rule(rule, end);
                return rule;
            }
            if prefixed && colon {
                self.declaration(end, separator, 1, true);
                return "";
            }
            if self.lang == Stylus {
                if matches!(tail, [b'?' | b':' | b'+' | b'-', b'=', ..] | [b'=', ..]) {
                    let len = if tail[0] == b'=' { 1 } else { 2 };
                    self.declaration(end, separator, len, true);
                    return "";
                }
                if !prefixed && separator != end && stylus_property(rule, tail) {
                    self.declaration(end, separator, 0, false);
                    return "";
                }
            }
            if colon && self.is_property(rule, &tail[1..], block.is_some()) {
                self.declaration(end, separator, 1, false);
                return "";
            }
        }
        if self.lang == Sass && matches!(first, b'=' | b'+') && name_start(self.next()) {
            self.rule(&self.source[start..start + 1], start + 1);
            return "";
        }
        if block == Some("keyframes") {
            self.sequence(Context::Keyframes, 0, 0);
            return "";
        }
        self.sink.open(Part::Selector, self.pos);
        let end = self.sequence(Context::Selector, 0, 0);
        self.sink
            .close(if self.lang == Less { self.pos } else { end });
        ""
    }

    // In a nested block "a:hover" and "color:red" have identical prefixes.
    // Only look ahead when needed. Bound the search even on truncated input.
    fn is_property(&self, name: &str, value: &[u8], in_block: bool) -> bool {
        if self.lang.indented() {
            return stylus_property(name, value)
                || value.first().is_none_or(u8::is_ascii_whitespace)
                || matches!(value, [b'$' | b'#' | b'0'..=b'9' | b'"' | b'\'', ..]);
        }
        if value
            .first()
            .is_none_or(|b| b.is_ascii_whitespace() || !name_start(*b))
        {
            return true;
        }
        let look = &value[..value.len().min(256)];
        match memchr3(b'{', b';', b'}', look) {
            Some(i) => look[i] != b'{' || (i > 0 && matches!(look[i - 1], b'#' | b'@')),
            None => in_block,
        }
    }

    fn rule(&mut self, rule: &'a str, end: usize) {
        let start = self.pos;
        self.sink.open(Part::Header(rule), start);
        self.take(Part::Directive(rule), end - start);
        self.sink.token(Part::At, start..start + 1);
        let mut finish = self.sequence(Context::Rule(rule), 0, 0);
        if self.here() == b';' && matches!(self.lang, Css | Less) {
            self.take(Part::Terminator, 1);
            finish = self.pos;
        }
        self.sink
            .close(if self.lang == Scss { self.pos } else { finish });
        if self.here() == b';' {
            self.take(Part::RuleEnd, 1);
        }
    }

    fn declaration(&mut self, end: usize, separator: usize, len: usize, variable: bool) {
        if !variable && self.lang == Stylus {
            self.sink.open(Part::Declaration, self.pos);
        }
        if variable {
            self.sink.open(Part::Definition, self.pos);
            self.variable(end, Part::Binding);
        } else if self.source[self.pos..end].starts_with("--") {
            self.custom(end, true);
        } else {
            self.take(Part::Property, end - self.pos);
        }
        let indented_value = !variable && self.lang.indented();
        if indented_value {
            self.sink.open(Part::Value, self.pos);
        }
        if len == 0 {
            self.take(Part::ImplicitSeparator, separator - end);
        } else {
            self.pos = separator;
            let role = if self.here() == b':' {
                Part::Separator
            } else {
                Part::Operator
            };
            self.take(role, len);
        }
        if self.lang != Less {
            self.spaces();
        }
        if !variable && !indented_value {
            self.sink.open(Part::Value, self.pos);
        }
        let end = self.sequence(Context::Value, 0, 0);
        if variable && self.lang == Less && self.here() == b';' {
            self.take(Part::Terminator, 1);
            self.sink.close(self.pos);
        } else {
            self.sink.close(end);
            if !variable && self.lang == Stylus {
                self.sink.close(end);
            }
        }
    }

    /// Return the last non-whitespace boundary so a selector or property value
    /// can close without consuming trailing blanks into its editor scope.
    fn sequence(&mut self, cx: Context<'a>, stop: u8, depth: u8) -> usize {
        let mut end = self.pos;
        while self.pos < self.source.len() {
            let c = self.here();
            if c == stop && stop != 0 {
                break;
            }
            if matches!(c, b';' | b'{' | b'}') && !self.stylus_interpolation(cx) {
                break;
            }
            if c.is_ascii_whitespace() {
                if self.lang.indented() && stop == 0 && matches!(c, b'\n' | b'\r') {
                    break;
                }
                self.pos += 1;
                continue;
            }
            if cx == Context::Media && c == b':' {
                self.take(Part::Separator, 1);
                self.spaces();
                self.sink.open(Part::MediaValue, self.pos);
                end = self.sequence(Context::Value, stop, depth);
                self.sink.close(end);
                break;
            }
            let start = self.pos;
            self.atom(cx, depth);
            debug_assert!(self.pos > start);
            end = self.pos;
        }
        end
    }

    fn atom(&mut self, cx: Context<'a>, depth: u8) {
        let first = self.here();
        let second = self.next();
        let selector = cx == Context::Selector;
        let start = self.pos;
        match first {
            b'/' if self.comment() => {}
            b'"' | b'\'' => self.string(first, depth),
            b'#' | b'@' if self.interpolates() => self.interpolate(depth),
            b'{' if self.stylus_interpolation(cx) => self.interpolate(depth),
            b'[' if depth < MAX_DEPTH => self.group(Group::Attribute, Context::Attribute, depth),
            b'(' if depth < MAX_DEPTH => {
                let (group, inner) = match cx {
                    Context::Rule("media" | "supports" | "container") => {
                        (Group::Media, Context::Media)
                    }
                    Context::Rule("mixin" | "function" | "=") => {
                        (Group::Parameters, Context::Parameters)
                    }
                    Context::Rule("include" | "+") => (Group::Parameters, Context::Value),
                    Context::Selector if self.lang == Less => (Group::Parameters, Context::Value),
                    _ => (Group::Function, cx),
                };
                self.group(group, inner, depth);
            }
            b'&' if selector => self.take(Part::Parent, 1),
            b'*' if selector => {
                self.take(Part::Universal, 1);
                self.sink.token(Part::UniversalOperator, start..self.pos);
            }
            b'.' | b'#' | b':' if selector => self.entity(depth),
            b'%' if selector && self.lang.dollar() => self.entity(depth),
            b'>' | b'+' | b'~' | b'|' if selector => self.take(Part::Combinator, 1),
            b'@' if self.lang == Less => {
                let offset = start + 1 + usize::from(second == b'@');
                self.variable(name_end(self.source, offset), Part::Variable)
            }
            b'$' if self.lang.dollar() && name_start(second) => self.variable(
                name_end(self.source, start + 1),
                if cx == Context::Parameters {
                    Part::Parameter
                } else {
                    Part::Variable
                },
            ),
            b'#' if second.is_ascii_hexdigit() => self.color(),
            b'!' if name_start(second) => {
                let end = name_end(self.source, start + 1);
                self.take(Part::Flag(&self.source[start + 1..end]), end - start);
                self.sink.token(Part::Bang, start..start + 1);
            }
            b',' => self.take(Part::Comma, 1),
            b':' => self.take(Part::Separator, 1),
            b'0'..=b'9' => self.number(),
            b'.' | b'-' | b'+'
                if second.is_ascii_digit()
                    || (first != b'.'
                        && second == b'.'
                        && self.bytes().get(start + 2).is_some_and(u8::is_ascii_digit)) =>
            {
                self.number()
            }
            b'-' if !name_start(second) => self.take(Part::Operator, 1),
            _ if name_start(first) => self.word(cx, depth),
            b'+' | b'*' | b'/' | b'=' | b'~' | b'>' | b'<' | b'^' | b'|' | b'$' | b'!' | b'%' => {
                let len = 1 + usize::from(second == b'=');
                let role = if cx == Context::Attribute {
                    Part::AttributeOperator
                } else {
                    Part::Operator
                };
                self.take(role, len);
            }
            _ => self.pos += 1, // non-ASCII bytes start a name
        }
    }

    fn word(&mut self, cx: Context<'a>, depth: u8) {
        let start = self.pos;
        let end = name_end(self.source, start);
        let word = &self.source[start..end];
        if word.starts_with("--") {
            self.custom(end, false);
            return;
        }
        if matches!(self.lang, Scss | Sass)
            && cx != Context::Selector
            && self.bytes().get(end) == Some(&b'.')
            && self
                .bytes()
                .get(end + 1)
                .is_some_and(|b| name_start(*b) || *b == b'$')
        {
            self.take(Part::Module, end - start);
            self.take(Part::Dot, 1);
            return;
        }
        let call = self.bytes().get(end) == Some(&b'(');
        let role = match cx {
            Context::Selector => Part::Tag,
            Context::Attribute => Part::Attribute,
            Context::Keyframes => Part::KeyframeOffset,
            Context::Rule("keyframes") => Part::Keyframe,
            Context::Rule(rule @ ("mixin" | "function" | "include" | "=" | "+")) => {
                Part::Mixin(rule)
            }
            Context::Rule(_)
                if matches!(
                    word,
                    "and" | "not" | "or" | "only" | "in" | "from" | "through" | "to"
                ) =>
            {
                Part::Logic(word)
            }
            Context::Rule("media") => Part::MediaType,
            Context::Media
                if self
                    .bytes()
                    .get(end + ascii::skip_spaces(&self.bytes()[end..]))
                    == Some(&b':') =>
            {
                Part::Feature
            }
            Context::Interpolation if self.lang == Less => Part::VariableName,
            Context::Interpolation if self.lang == Stylus => Part::Variable,
            _ if call && depth < MAX_DEPTH => {
                self.sink.open(Part::Call(word), start);
                self.take(Part::Function(word), end - start);
                if word.eq_ignore_ascii_case("url") {
                    self.url(depth);
                } else {
                    self.group(Group::Function, Context::Value, depth);
                }
                self.sink.close(self.pos);
                return;
            }
            _ => Part::Literal(word),
        };
        self.take(role, end - start);
    }

    fn group(&mut self, group: Group, cx: Context<'a>, depth: u8) {
        let stop = if group == Group::Attribute {
            b']'
        } else {
            b')'
        };
        self.sink.open(Part::Group(group), self.pos);
        self.take(Part::Open(group), 1);
        self.sequence(cx, stop, depth + 1);
        if self.here() == stop {
            self.take(Part::Close(group), 1);
        }
        self.sink.close(self.pos);
    }

    fn entity(&mut self, depth: u8) {
        let name = match self.here() {
            b'.' => Entity::Class,
            b'#' => Entity::Id,
            b'%' => Entity::Placeholder,
            _ if self.next() == b':' => Entity::Element,
            _ => Entity::Pseudo,
        };
        let start = self.pos;
        let label = start + if name == Entity::Element { 2 } else { 1 };
        let pseudo = matches!(name, Entity::Pseudo | Entity::Element);
        self.pos = name_end(self.source, label);
        // Most names are contiguous. Emit known ranges without reserving
        // parents in either output stream in this common case.
        if !(self.interpolates() || self.stylus_interpolation(Context::Selector)) {
            self.sink.token(Part::Entity(name), start..self.pos);
            self.sink.token(Part::Marker, start..label);
            self.sink.token(Part::Name(name), label..self.pos);
            if pseudo {
                self.sink.token(Part::Pseudo(name), label..self.pos);
            }
            return;
        }
        self.sink.open(Part::Entity(name), start);
        self.sink.token(Part::Marker, start..label);
        self.sink.open(Part::Name(name), label);
        if pseudo {
            self.sink.open(Part::Pseudo(name), label);
        }
        loop {
            self.interpolate(depth);
            self.pos = name_end(self.source, self.pos);
            if !(self.interpolates() || self.stylus_interpolation(Context::Selector)) {
                break;
            }
        }
        if pseudo {
            self.sink.close(self.pos);
        }
        self.sink.close(self.pos);
        self.sink.close(self.pos);
    }

    fn custom(&mut self, end: usize, property: bool) {
        let start = self.pos;
        let part = if property {
            Part::CustomProperty
        } else {
            Part::CustomReference
        };
        self.take(part, end - start);
        if self.lang == Less {
            self.sink.token(Part::CustomPrefix, start..start + 2);
            self.sink.token(Part::CustomName, start + 2..end);
        } else {
            self.sink.token(Part::CustomVariable, start..end);
        }
    }

    fn variable(&mut self, end: usize, part: Part<'a>) {
        let start = self.pos;
        self.take(part, end - start);
        if self.lang == Less {
            self.sink.token(Part::VariablePrefix, start..start + 1);
            self.sink.token(Part::VariableName, start + 1..end);
        }
    }

    fn interpolates(&self) -> bool {
        self.next() == b'{'
            && match self.lang {
                Css => false,
                Less => self.here() == b'@',
                _ => self.here() == b'#',
            }
    }

    fn stylus_interpolation(&self, cx: Context<'a>) -> bool {
        self.lang == Stylus
            && self.here() == b'{'
            && name_start(self.next())
            && matches!(cx, Context::Value | Context::Selector)
            && self.bytes().get(name_end(self.source, self.pos + 1)) == Some(&b'}')
    }

    fn interpolate(&mut self, depth: u8) {
        if depth == MAX_DEPTH {
            self.pos += 1;
            return;
        }
        self.sink.open(Part::Interpolation, self.pos);
        if self.lang == Less {
            self.take(Part::VariablePrefix, 1);
        }
        let len = if self.here() == b'{' { 1 } else { 2 };
        self.take(Part::InterpolationStart, len);
        self.sequence(Context::Interpolation, b'}', depth + 1);
        if self.here() == b'}' {
            if self.lang == Scss {
                self.sink
                    .token(Part::InterpolationBrace, self.pos..self.pos + 1);
            }
            self.take(Part::InterpolationEnd, 1);
        }
        self.sink.close(self.pos);
    }

    fn comment(&mut self) -> bool {
        let line = match self.next() {
            b'/' if self.lang != Css => true,
            b'*' => false,
            _ => return false,
        };
        let body = &self.bytes()[self.pos + 2..];
        let (len, closed) = if self.lang == Sass
            && let Some(indent) = self.line_indent()
        {
            sass_comment(body, line, indent)
        } else if line {
            (ascii::line_end(body), false)
        } else {
            memmem::find(body, b"*/").map_or((body.len(), false), |n| (n, true))
        };
        self.sink.open(Part::Comment { line }, self.pos);
        self.take(Part::CommentStart { line }, 2);
        self.pos += len;
        if closed {
            self.take(Part::CommentEnd, 2);
        }
        self.sink.close(self.pos);
        true
    }

    fn line_indent(&self) -> Option<usize> {
        let mut start = self.pos;
        while start > 0 {
            match self.bytes()[start - 1] {
                b'\r' | b'\n' => break,
                b' ' | b'\t' => start -= 1,
                _ => return None,
            }
        }
        Some(self.pos - start)
    }

    fn string(&mut self, quote: u8, depth: u8) {
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"\\'\"#@\r\n");
        self.sink.open(Part::String(quote), self.pos);
        self.take(Part::QuoteStart, 1);
        while self.pos < self.source.len() {
            let tail = &self.bytes()[self.pos..];
            self.pos += SPECIAL.find(tail).unwrap_or(tail.len());
            match self.here() {
                b'\r' | b'\n' | 0 => break,
                ch if ch == quote => {
                    self.take(Part::QuoteEnd, 1);
                    break;
                }
                b'\\' => {
                    let hex = self.next().is_ascii_hexdigit();
                    let len = escape_end(self.source, self.pos) - self.pos;
                    self.take(Part::Escape { hex }, len);
                }
                _ if self.interpolates() => self.interpolate(depth),
                _ => self.pos += 1,
            }
        }
        self.sink.close(self.pos);
    }

    // URLs can contain the comment introducer and data URLs contain semicolons.
    // Keep their contents opaque except for quoted strings and interpolation.
    fn url(&mut self, depth: u8) {
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"\\'\"#@)\r\n");
        self.take(Part::Open(Group::Function), 1);
        self.spaces();
        while self.pos < self.source.len() {
            match self.here() {
                b')' => {
                    self.take(Part::Close(Group::Function), 1);
                    break;
                }
                b'\n' | b'\r' => break,
                quote @ (b'\'' | b'"') => self.string(quote, depth + 1),
                _ if self.interpolates() => self.interpolate(depth + 1),
                _ => {
                    let start = self.pos;
                    loop {
                        let tail = &self.bytes()[self.pos..];
                        self.pos += SPECIAL.find(tail).unwrap_or(tail.len());
                        match self.here() {
                            b'\\' => self.pos = escape_end(self.source, self.pos),
                            b'#' | b'@' if !self.interpolates() => self.pos += 1,
                            _ => break,
                        }
                    }
                    self.sink.token(Part::Url, start..self.pos);
                }
            }
        }
    }

    fn color(&mut self) {
        let start = self.pos;
        self.pos += 1;
        while self.here().is_ascii_hexdigit() {
            self.pos += 1;
        }
        if matches!(self.pos - start - 1, 3 | 4 | 6 | 8) && !name_start(self.here()) {
            self.sink.token(Part::Color, start..self.pos);
            self.sink.token(Part::Hash, start..start + 1);
            self.sink.token(Part::Hex, start + 1..self.pos);
        }
    }

    fn number(&mut self) {
        let start = self.pos;
        self.pos += usize::from(matches!(self.here(), b'-' | b'+'));
        while self.here().is_ascii_digit() {
            self.pos += 1;
        }
        let integer_end = self.pos;
        if self.here() == b'.' && self.next().is_ascii_digit() {
            self.pos += 1;
            while self.here().is_ascii_digit() {
                self.pos += 1;
            }
        }
        // Only consume the exponent if it has digits, leaving em/ex intact.
        if matches!(self.here(), b'e' | b'E') {
            let exponent = self.pos + 1 + usize::from(matches!(self.next(), b'-' | b'+'));
            if self.bytes().get(exponent).is_some_and(u8::is_ascii_digit) {
                self.pos = exponent;
                while self.here().is_ascii_digit() {
                    self.pos += 1;
                }
            }
        }
        let unit = self.pos;
        if self.here() == b'%' {
            self.pos += 1;
        } else {
            while self.here().is_ascii_alphabetic() {
                self.pos += 1;
            }
        }
        if self.lang == Less && unit == integer_end {
            self.sink.token(Part::Integer, start..self.pos);
        }
        self.sink.token(Part::Number, start..self.pos);
        if self.lang.indented() {
            self.sink.token(Part::Magnitude, start..unit);
        }
        if unit != self.pos {
            if self.lang == Stylus {
                self.sink.token(Part::UnitType, unit..self.pos);
            }
            self.sink
                .token(Part::Unit(&self.source[unit..self.pos]), unit..self.pos);
        }
    }
}

// Standalone Sass comments extend over more deeply indented lines. A
// dedent also closes a block comment written without an explicit terminator.
fn sass_comment(body: &[u8], line: bool, indent: usize) -> (usize, bool) {
    let mut pos = 0;
    loop {
        let end = pos + ascii::line_end(&body[pos..]);
        if !line && let Some(n) = memmem::find(&body[pos..end], b"*/") {
            return (pos + n, true);
        }
        if end == body.len() {
            return (end, false);
        }
        pos = end
            + if body[end..].starts_with(b"\r\n") {
                2
            } else {
                1
            };
        if ascii::skip_spaces(&body[pos..]) <= indent {
            return (end, false);
        }
    }
}

fn name_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || matches!(b, b'-' | b'_' | b'\\') || !b.is_ascii()
}

fn name_end(source: &str, mut pos: usize) -> usize {
    let bytes = source.as_bytes();
    loop {
        pos += ascii::word_len(&bytes[pos..]);
        match bytes.get(pos) {
            Some(b'\\') => pos = escape_end(source, pos),
            Some(b'-' | 0x80..=0xff) => pos += 1,
            _ => return pos,
        }
    }
}

fn escape_end(source: &str, start: usize) -> usize {
    let bytes = source.as_bytes();
    let mut pos = start + 1;
    if bytes.get(pos).is_some_and(u8::is_ascii_hexdigit) {
        while pos - start <= 6 && bytes.get(pos).is_some_and(u8::is_ascii_hexdigit) {
            pos += 1;
        }
        if !bytes.get(pos).is_some_and(u8::is_ascii_whitespace) {
            return pos;
        }
    }
    if bytes[pos..].starts_with(b"\r\n") {
        pos + 2
    } else {
        ascii::next_char(source, pos)
    }
}

// A colon is optional in Stylus. Restrict bare word/word pairs so descendant
// selectors such as "nav a" still highlight as selectors.
fn stylus_property(word: &str, tail: &[u8]) -> bool {
    matches!(
        tail,
        [b'0'..=b'9' | b'\'' | b'"' | b'$', ..] | [b'-' | b'.', b'0'..=b'9', ..]
    ) || matches!(
        word.split('-').next().unwrap_or(""),
        "align"
            | "animation"
            | "background"
            | "border"
            | "bottom"
            | "box"
            | "color"
            | "content"
            | "cursor"
            | "display"
            | "fill"
            | "flex"
            | "float"
            | "font"
            | "gap"
            | "grid"
            | "height"
            | "justify"
            | "left"
            | "line"
            | "margin"
            | "max"
            | "min"
            | "opacity"
            | "outline"
            | "overflow"
            | "padding"
            | "position"
            | "right"
            | "stroke"
            | "text"
            | "top"
            | "transform"
            | "transition"
            | "visibility"
            | "white"
            | "width"
            | "z"
    )
}
