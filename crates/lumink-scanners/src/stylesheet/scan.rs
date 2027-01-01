//! Scan statement heads once, then dispatch by the first byte in each context.
//! Block nesting lives on an explicit stack. Expression nesting is bounded so
//! broken input cannot exhaust the call stack.

use memchr::{memchr3, memmem};
use swc_next_simd::memchr::AsciiByteSet;

use super::{Entity, Function, Group, Part, Stylesheet, Stylesheet::*};
use crate::{ascii, projection::Sink};

pub(super) fn scan<'a>(lang: Stylesheet, source: &'a str, sink: &mut impl Sink<Part<'a>>) {
    document(lang, source, 0, sink, |_, _| None);
}

pub(super) fn document<'a, S: Sink<Part<'a>>>(
    lang: Stylesheet,
    source: &'a str,
    start: usize,
    sink: &mut S,
    next_fragment: impl FnMut(&mut S, usize) -> Option<(usize, &'a str)>,
) -> usize {
    let pos = if source[start..].starts_with('\u{feff}') {
        start + '\u{feff}'.len_utf8()
    } else {
        start
    };
    Scanner {
        lang,
        source,
        sink,
        pos,
        next_fragment,
    }
    .run()
}

struct Scanner<'a, 's, S, F> {
    lang: Stylesheet,
    source: &'a str,
    sink: &'s mut S,
    pos: usize,
    next_fragment: F,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Context<'a> {
    Selector,
    Control,
    Definition,
    Value,
    Initializer,
    Map,
    ParameterDefault,
    Raw,
    Assignment,
    Guard,
    Function(Function<'a>),
    Rule(&'a str),
    Attribute,
    Media,
    Parameters,
    Keyframes,
    Interpolation,
}

impl<'a> Function<'a> {
    fn classify(name: &'a str) -> Self {
        let mut scratch = [0; 40];
        let word = ascii::lowercase(name, &mut scratch).unwrap_or(name);
        match word {
            "var" | "env" => Self::Variable,
            "url" => Self::Url,
            "calc" => Self::Calc,
            "rgb" | "rgba" | "hsl" | "hsla" | "color" | "hwb" | "lab" | "lch" | "oklab"
            | "oklch" => Self::Color,
            "color-mix" => Self::ColorMix,
            "cubic-bezier" | "steps" => Self::Timing,
            "translate" | "translatex" | "translatey" | "translatez" | "translate3d" | "scale"
            | "scalex" | "scaley" | "scalez" | "scale3d" | "rotate" | "rotatex" | "rotatey"
            | "rotatez" | "rotate3d" | "matrix" | "matrix3d" | "skew" | "skewx" | "skewy"
            | "perspective" => Self::Transform,
            _ if word.ends_with("-gradient") => {
                let unprefixed = word
                    .strip_prefix("-webkit-")
                    .or_else(|| word.strip_prefix("-moz-"))
                    .or_else(|| word.strip_prefix("-o-"))
                    .unwrap_or(word);
                match unprefixed.strip_prefix("repeating-").unwrap_or(unprefixed) {
                    "linear-gradient" | "radial-gradient" | "conic-gradient" => Self::Gradient,
                    _ => Self::Other(name),
                }
            }
            _ => Self::Other(name),
        }
    }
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

impl<'a, S: Sink<Part<'a>>, F: FnMut(&mut S, usize) -> Option<(usize, &'a str)>>
    Scanner<'a, '_, S, F>
{
    fn resume(&mut self) -> bool {
        let Some((pos, source)) = (self.next_fragment)(self.sink, self.pos) else {
            return false;
        };
        self.pos = pos;
        self.source = source;
        true
    }

    // Adjacent host expressions may leave no CSS bytes between them.
    fn more(&mut self) -> bool {
        while self.pos == self.source.len() {
            if !self.resume() {
                return false;
            }
        }
        true
    }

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

    fn colon_after(&self, end: usize) -> Option<usize> {
        let pos = end + ascii::skip_spaces(&self.bytes()[end..]);
        (self.bytes().get(pos) == Some(&b':')).then_some(pos)
    }

    fn run(&mut self) -> usize {
        let mut blocks = Vec::new();
        while self.more() {
            match self.here() {
                b' ' | b'\t' => self.spaces(),
                b'\r' | b'\n' | b'\x0c' => self.pos += 1,
                b'/' if self.comment() => {}
                b';' => self.take(Part::Terminator, 1),
                b'}' => {
                    let block = blocks.pop();
                    // Less's closing brace belongs to the containing context.
                    if block.is_some() && self.lang == Less {
                        self.sink.close_scope(self.pos);
                    }
                    self.take(Part::BlockEnd(block.unwrap_or("")), 1);
                    if block.is_some() && self.lang != Less {
                        self.sink.close_scope(self.pos);
                    }
                }
                _ => {
                    let header = self.statement(blocks.last().copied());
                    if self.here() == b'{' {
                        self.sink.open_scope(Part::Block(header), self.pos);
                        self.take(Part::BlockStart(header), 1);
                        blocks.push(header);
                    }
                }
            }
        }
        for _ in blocks {
            self.sink.close_scope(self.pos);
        }
        self.pos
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
        let mut context = Context::Selector;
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
                if !prefixed
                    && (tail.is_empty()
                        || separator != end
                        || matches!(tail[0], b'\r' | b'\n' | b'('))
                    && matches!(rule, "for" | "each" | "if" | "unless" | "else" | "return")
                {
                    context = Context::Control;
                } else if !prefixed && bytes.get(end) == Some(&b'(') {
                    context = if self.indented_body(end) {
                        Context::Definition
                    } else {
                        Context::Value
                    };
                } else if !prefixed && separator != end && stylus_property(rule, tail) {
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
        self.open_statement(Part::Selector);
        let end = self.sequence(context, 0, 0);
        self.sink
            .close_scope(if self.lang == Less { self.pos } else { end });
        ""
    }

    // A mixin call can also start a line. Only a following body binds parameters.
    fn indented_body(&self, end: usize) -> bool {
        let Some(indent) = self.line_indent() else {
            return false;
        };
        let rest = &self.bytes()[end..];
        let Some(newline) = memchr::memchr2(b'\n', b'\r', rest) else {
            return false;
        };
        let next = &rest[newline + 1..];
        ascii::skip_spaces(next.strip_prefix(b"\n").unwrap_or(next)) > indent
    }

    // In Stylus the indentation opens a property list even for a nested
    // selector or loop. A leading parent selector owns its indentation.
    fn open_statement(&mut self, part: Part<'a>) {
        if S::SCOPES
            && self.lang == Stylus
            && let Some(indent @ 1..) = self.line_indent()
        {
            let start = self.pos - indent;
            if self.here() != b'&' {
                self.sink.open_scope(Part::Declaration, start);
                return;
            }
            self.sink.token(Part::Parent, start..self.pos);
        }
        self.sink.open_scope(part, self.pos);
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
        let end = if S::SCOPES && self.lang == Sass && rule == "media" {
            sass_media_end(self.source, end)
        } else {
            end
        };
        let indent = if S::SCOPES
            && self.lang == Scss
            && matches!(rule, "media" | "if" | "else" | "while" | "for" | "each")
        {
            self.line_indent().unwrap_or(0)
        } else {
            0
        };
        self.sink.open_scope(Part::Header(rule), start - indent);
        self.take(Part::Directive(rule), end - start);
        self.sink.token(Part::At, start..start + 1);
        let mut finish = self.sequence(Context::Rule(rule), 0, 0);
        if self.here() == b';' && matches!(self.lang, Css | Less) {
            self.take(Part::Terminator, 1);
            finish = self.pos;
        }
        if self.lang == Scss && !matches!(rule, "mixin" | "include") {
            finish = self.pos;
        }
        self.sink.close_scope(finish);
        if self.here() == b';' {
            self.take(Part::RuleEnd, 1);
        }
    }

    fn declaration(&mut self, end: usize, separator: usize, len: usize, variable: bool) {
        if !variable && self.lang == Stylus {
            self.open_statement(Part::Declaration);
        }
        if variable {
            self.sink.open_scope(Part::Definition, self.pos);
            self.variable(end, Part::Binding);
        } else if self.source[self.pos..end].starts_with("--") {
            self.custom(end, true);
        } else {
            self.take(Part::Property(&self.source[self.pos..end]), end - self.pos);
        }
        let indented_value = !variable && self.lang.indented();
        if indented_value {
            self.sink.open_scope(Part::Value, self.pos);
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
            self.sink.open_scope(Part::Value, self.pos);
        }
        let context = match self.lang {
            Scss if S::SCOPES && variable => Context::Initializer,
            Less if variable => Context::Assignment,
            _ => Context::Value,
        };
        let end = self.sequence(context, 0, 0);
        if variable && self.lang == Less && self.here() == b';' {
            self.take(Part::Terminator, 1);
            self.sink.close_scope(self.pos);
        } else {
            self.sink.close_scope(end);
            if !variable && self.lang == Stylus {
                self.sink.close_scope(end);
            }
        }
    }

    /// Return the last non-whitespace boundary so a selector or property value
    /// can close without consuming trailing blanks into its editor scope.
    fn sequence(&mut self, cx: Context<'a>, stop: u8, depth: u8) -> usize {
        let mut end = self.pos;
        loop {
            if self.pos == self.source.len() {
                if !self.resume() {
                    break;
                }
                end = self.pos;
                continue;
            }
            let c = self.here();
            if stop != 0 && (c == stop || (c == b',' && cx == Context::ParameterDefault)) {
                break;
            }
            if matches!(c, b';' | b'{' | b'}') && !self.stylus_interpolation(cx) {
                if c == b';' && cx == Context::Parameters && self.lang == Less {
                    self.take(Part::Terminator, 1);
                    end = self.pos;
                    continue;
                }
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
                self.sink.open_scope(Part::MediaValue, self.pos);
                end = self.sequence(Context::Value, stop, depth);
                self.sink.close_scope(end);
                break;
            }
            if c == b'w'
                && cx == Context::Selector
                && self.lang == Less
                && less_guard(&self.source[self.pos..])
            {
                self.sink.open_scope(Part::Guard, end);
                self.take(Part::When, 4);
                end = self.sequence(Context::Guard, stop, depth);
                self.sink.close_scope(self.pos);
                break;
            }
            let start = self.pos;
            self.atom(cx, depth, end);
            debug_assert!(self.pos > start);
            end = self.pos;
        }
        end
    }

    fn atom(&mut self, cx: Context<'a>, depth: u8, previous: usize) {
        let first = self.here();
        let second = self.next();
        let selector = cx == Context::Selector;
        let start = self.pos;
        match first {
            b'/' if self.comment() => {}
            b'/' if self.lang == Css
                && matches!(cx, Context::Value | Context::Function(Function::Color)) =>
            {
                self.take(Part::ValueSlash, 1)
            }
            b'"' | b'\'' => self.string(first, depth),
            b'#' | b'@' if self.interpolates() => self.interpolate(depth),
            b'{' if self.stylus_interpolation(cx) => self.interpolate(depth),
            b'[' if depth < MAX_DEPTH => self.group(Group::Attribute, Context::Attribute, depth),
            b'(' if depth < MAX_DEPTH => {
                let (group, inner) = match cx {
                    Context::Rule("media" | "supports" | "container") => {
                        (Group::Media, Context::Media)
                    }
                    Context::Rule("mixin" | "function" | "=" | "include" | "+") => {
                        (Group::Parameters, Context::Parameters)
                    }
                    // SCSS scopes bare parentheses in variable initializers as maps.
                    Context::Initializer | Context::Map => (Group::Map, Context::Map),
                    Context::ParameterDefault => (Group::Function, Context::Value),
                    Context::Guard if depth == 0 => (Group::Guard, Context::Guard),
                    Context::Guard => (Group::Expression, Context::Guard),
                    _ if self.lang == Less => (Group::Expression, Context::Value),
                    _ => (Group::Function, cx),
                };
                self.group(group, inner, depth);
            }
            b'&' if selector && self.lang == Sass => self.sass_parent(depth),
            b'&' if selector && self.lang == Less && second == b':' && !S::SCOPES => {
                self.pos += 1;
                self.entity(start, depth);
            }
            b'&' if selector => self.take(Part::Parent, 1),
            b'*' if selector => {
                self.take(Part::Universal, 1);
                self.sink.token(Part::UniversalOperator, start..self.pos);
            }
            b'.' | b'#' | b':' if selector => self.entity(start, depth),
            b'%' if selector && self.lang.dollar() => self.entity(start, depth),
            b'>' | b'+' | b'~' | b'|' if selector => self.take(Part::Combinator, 1),
            b'@' if S::SCOPES
                && self.lang == Less
                && cx == Context::Parameters
                && name_start(second) =>
            {
                self.sink.open_scope(Part::Value, start);
                self.sequence(Context::Assignment, b')', depth);
                if self.here() == b';' {
                    self.take(Part::Terminator, 1);
                }
                self.sink.close_scope(self.pos);
            }
            b'@' if self.lang == Less => {
                let offset = start + 1 + usize::from(second == b'@');
                self.variable(name_end(self.source, offset), Part::Variable)
            }
            b'$' if self.lang.dollar() && name_start(second) => {
                let end = name_end(self.source, start + 1);
                if cx == Context::Parameters {
                    self.parameter(end, depth);
                } else {
                    self.variable(end, Part::Variable);
                }
            }
            b'#' if second.is_ascii_hexdigit() => self.color(),
            b'!' if name_start(second) => {
                let end = name_end(self.source, start + 1);
                self.take(Part::Flag(&self.source[start + 1..end]), end - start);
                self.sink.token(Part::Bang, start..start + 1);
            }
            b',' if self.lang == Scss
                && matches!(cx, Context::Parameters | Context::Rule("each")) =>
            {
                self.take(Part::ParameterComma, 1)
            }
            b',' if S::SCOPES
                && self.lang == Stylus
                && matches!(cx, Context::Function(_) | Context::Parameters) =>
            {
                self.pos += 1;
                self.spaces();
                self.sink
                    .token(Part::ParameterSeparator, previous..self.pos);
            }
            b',' => self.take(Part::Comma, 1),
            b':' if cx == Context::Map => self.take(Part::MapSeparator, 1),
            b':' => self.take(Part::Separator, 1),
            b'0'..=b'9' => self.number(),
            b'.' if self.lang == Stylus && second == b'.' => {
                let len = 2 + usize::from(self.bytes().get(start + 2) == Some(&b'.'));
                self.take(Part::Operator, len);
            }
            b'.' | b'-' | b'+'
                if second.is_ascii_digit()
                    || (first != b'.'
                        && second == b'.'
                        && self.bytes().get(start + 2).is_some_and(u8::is_ascii_digit)) =>
            {
                self.number()
            }
            b'-' if S::SCOPES
                && self.lang == Stylus
                && previous < start
                && matches!(second, b' ' | b'\t') =>
            {
                self.pos += 2;
                self.sink.token(Part::Operator, start - 1..self.pos);
            }
            b'-' if !name_start(second) => self.take(Part::Operator, 1),
            _ if name_start(first) => self.word(cx, depth, previous),
            b'+' | b'*' | b'/' | b'=' | b'~' | b'>' | b'<' | b'^' | b'|' | b'$' | b'!' | b'%' => {
                let len = 1 + usize::from(second == b'=');
                let role = if cx == Context::Attribute {
                    Part::AttributeOperator
                } else if (cx == Context::Guard && matches!(first, b'=' | b'<' | b'>'))
                    || (self.lang == Scss
                        && (matches!(first, b'<' | b'>')
                            || matches!(first, b'!' | b'=') && second == b'='))
                {
                    Part::Comparison
                } else {
                    Part::Operator
                };
                self.take(role, len);
            }
            _ => self.pos += 1, // non-ASCII bytes start a name
        }
    }

    fn word(&mut self, cx: Context<'a>, depth: u8, previous: usize) {
        let start = self.pos;
        let end = name_end(self.source, start);
        let word = &self.source[start..end];
        if S::SCOPES
            && cx == Context::Map
            && let Some(separator) = self.colon_after(end)
        {
            self.take(Part::MapKey, end - start);
            self.pos = separator;
            self.take(Part::Separator, 1);
            return;
        }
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
            Context::Control
                if matches!(
                    word,
                    "for"
                        | "each"
                        | "in"
                        | "if"
                        | "unless"
                        | "else"
                        | "return"
                        | "is"
                        | "defined"
                        | "and"
                        | "or"
                        | "not"
                ) =>
            {
                let space =
                    S::SCOPES && matches!(word, "in" | "is" | "defined") && previous < start;
                self.pos = end;
                self.sink
                    .token(Part::Control(word), start - usize::from(space)..end);
                return;
            }
            Context::Guard if matches!(word, "not" | "and" | "or") => Part::Comparison,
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
            Context::Media if self.colon_after(end).is_some() => Part::Feature,
            Context::Interpolation if matches!(self.lang, Less | Stylus) => Part::VariableName,
            _ if call && depth < MAX_DEPTH => {
                let function = if S::SCOPES && self.lang == Css {
                    Function::classify(word)
                } else {
                    Function::Other(word)
                };
                self.sink.open_scope(Part::Call(function), start);
                self.take(Part::Function(function), end - start);
                if !S::SCOPES && self.lang == Stylus {
                    self.sink.token(Part::FunctionName(word), start..end);
                }
                let arguments = if cx == Context::Definition {
                    Context::Parameters
                } else if word.eq_ignore_ascii_case("url")
                    || (S::SCOPES && self.lang == Sass && matches!(word, "attr" | "format"))
                {
                    Context::Raw
                } else if matches!(self.lang, Css | Stylus) {
                    Context::Function(function)
                } else {
                    Context::Value
                };
                self.group(Group::Function, arguments, depth);
                self.sink.close_scope(self.pos);
                if self.lang == Stylus && self.here() == b')' {
                    self.take(Part::Close(Group::Function), 1);
                }
                return;
            }
            Context::Parameters if self.lang == Stylus => {
                if !S::SCOPES {
                    self.sink.token(Part::VariableName, start..end);
                }
                Part::Parameter
            }
            Context::Control if matches!(word, "true" | "false" | "null") => Part::Literal(word),
            Context::Control => Part::VariableName,
            Context::Function(Function::Gradient)
                if matches!(
                    ascii::lowercase(word, &mut [0; 4]),
                    Some("from" | "to" | "at" | "in" | "hue")
                ) =>
            {
                Part::GradientOperator
            }
            Context::Function(Function::ColorMix) if word.eq_ignore_ascii_case("in") => {
                Part::ColorMixIn
            }
            Context::Assignment | Context::Guard => Part::Unquoted(word),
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
        // CSS calls own their argument list. Only attribute selectors add a group scope.
        let emit = match self.lang {
            Css => S::SCOPES && group == Group::Attribute,
            Less => true,
            _ => S::SCOPES,
        };
        if emit {
            self.sink.open(Part::Group(group), self.pos);
        }
        self.take(Part::Open(group), 1);
        if cx == Context::Raw {
            self.raw_arguments(depth + 1);
        } else {
            self.sequence(cx, stop, depth + 1);
        }
        // A Less guard owns the closing parenthesis of each condition.
        if emit && group == Group::Guard {
            self.sink.close(self.pos);
        }
        // Stylus leaves the closing delimiter outside the call.
        let trailing = self.lang == Stylus
            && matches!(
                cx,
                Context::Function(_) | Context::Raw | Context::Parameters
            );
        if !trailing && self.here() == stop {
            self.take(Part::Close(group), 1);
        }
        if emit && group != Group::Guard {
            self.sink.close(self.pos);
        }
    }

    fn sass_parent(&mut self, depth: u8) {
        let suffix = self.pos + 1;
        let end = name_end(self.source, suffix);
        if !S::SCOPES {
            self.take(Part::Parent, end - self.pos);
            return;
        }
        let part = if matches!(self.next(), b'-' | b'_') {
            self.take(Part::Parent, 1);
            Part::Entity(Entity::Class, &self.source[suffix..end])
        } else {
            Part::Parent
        };
        self.sink.open(part, self.pos);
        self.pos = end;
        while self.interpolates() {
            self.interpolate(depth);
            self.pos = name_end(self.source, self.pos);
        }
        while self.here() == b':' {
            self.entity(self.pos, depth);
        }
        self.sink.close(self.pos);
    }

    fn entity(&mut self, start: usize, depth: u8) {
        let name = match self.here() {
            b'.' => Entity::Class,
            b'#' => Entity::Id,
            b'%' => Entity::Placeholder,
            _ if self.next() == b':' => Entity::Element,
            _ => Entity::Pseudo,
        };
        let marker = self.pos;
        let label = marker + if name == Entity::Element { 2 } else { 1 };
        let pseudo = matches!(name, Entity::Pseudo | Entity::Element);
        self.pos = name_end(self.source, label);
        let entity = Part::Entity(name, &self.source[label..self.pos]);
        if self.lang == Less
            && matches!(name, Entity::Class | Entity::Id)
            && self.pos > label
            && depth < MAX_DEPTH
            && self.less_mixin(start, entity, depth)
        {
            return;
        }
        // Most names are contiguous. Emit known ranges without reserving
        // parents in either output stream in this common case.
        if self.lang == Stylus || !self.interpolates() {
            self.sink.token(entity, start..self.pos);
            self.sink.token(Part::Marker, marker..label);
            self.sink.token(Part::Name(name), label..self.pos);
            if pseudo {
                self.sink.token(Part::Pseudo(name), label..self.pos);
            }
            return;
        }
        self.sink.open(entity, start);
        self.sink.token(Part::Marker, marker..label);
        self.sink.open(Part::Name(name), label);
        if pseudo {
            self.sink.open(Part::Pseudo(name), label);
        }
        loop {
            self.interpolate(depth);
            self.pos = name_end(self.source, self.pos);
            if !self.interpolates() {
                break;
            }
        }
        if pseudo {
            self.sink.close(self.pos);
        }
        self.sink.close(self.pos);
        self.sink.close(self.pos);
    }

    fn less_mixin(&mut self, start: usize, entity: Part<'a>, depth: u8) -> bool {
        let open = self.pos + ascii::skip_spaces(&self.bytes()[self.pos..]);
        if self.bytes().get(open) != Some(&b'(') {
            return false;
        }
        let label = start + 1;
        let group = if !S::SCOPES && less_mixin_call(&self.bytes()[open..]) {
            self.sink
                .token(Part::Mixin(&self.source[label..self.pos]), start..self.pos);
            Group::Arguments
        } else {
            Group::Parameters
        };
        if S::SCOPES {
            self.sink.token(entity, start..self.pos);
            self.sink.token(Part::Marker, start..label);
        } else {
            self.sink.token(Part::Tag, label..self.pos);
        }
        self.pos = open;
        self.group(group, Context::Parameters, depth);
        true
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

    fn parameter(&mut self, end: usize, depth: u8) {
        if S::SCOPES
            && self.lang == Sass
            && let Some(separator) = self.colon_after(end)
        {
            self.sink.open(Part::Definition, self.pos);
            self.variable(end, Part::Binding);
            self.pos = separator;
            self.take(Part::Separator, 1);
            let end = self.sequence(Context::ParameterDefault, b')', depth);
            self.sink.close(end);
        } else {
            self.variable(end, Part::Parameter);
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
            && matches!(
                cx,
                Context::Value | Context::Selector | Context::Function(_)
            )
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
        let (len, mut closed) = if self.lang == Sass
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
        while !closed && !line && self.pos == self.source.len() && self.resume() {
            let tail = &self.bytes()[self.pos..];
            if let Some(n) = memmem::find(tail, b"*/") {
                self.pos += n;
                closed = true;
            } else {
                self.pos = self.source.len();
            }
        }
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
        while self.more() {
            let tail = &self.bytes()[self.pos..];
            let Some(delta) = SPECIAL.find(tail) else {
                self.pos = self.source.len();
                continue;
            };
            self.pos += delta;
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
    fn raw_arguments(&mut self, depth: u8) {
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b"\\'\"#@)\r\n");
        self.spaces();
        while self.more() {
            match self.here() {
                b')' | b'\n' | b'\r' => break,
                quote @ (b'\'' | b'"') => self.string(quote, depth),
                _ if self.interpolates() => self.interpolate(depth),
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
                    self.sink.token(Part::RawArgument, start..self.pos);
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

fn less_guard(source: &str) -> bool {
    let Some(tail) = source.strip_prefix("when") else {
        return false;
    };
    let condition = tail.trim_ascii_start();
    condition.starts_with('(')
        || (condition.len() < tail.len()
            && condition
                .strip_prefix("not")
                .is_some_and(|s| s.trim_ascii_start().starts_with('(')))
}

// Only the capture projection distinguishes mixin calls from definitions.
// A semicolon can separate parameters, so inspect the suffix of the list.
// Limit lookahead if an unfinished list reaches into later statements.
fn less_mixin_call(input: &[u8]) -> bool {
    let mut depth = 1usize;
    let mut quote = None;
    let mut tail = &input[1..input.len().min(4096)];
    while let Some((&byte, rest)) = tail.split_first() {
        tail = rest;
        match byte {
            b'\\' => tail = rest.get(1..).unwrap_or_default(),
            b'\n' | b'\r' => quote = None,
            _ if quote == Some(byte) => quote = None,
            _ if quote.is_some() => {}
            b'/' if rest.starts_with(b"*") => {
                let Some(end) = memmem::find(&rest[1..], b"*/") else {
                    return false;
                };
                tail = &rest[end + 3..];
            }
            b'/' if depth <= 1 && rest.starts_with(b"/") => tail = &rest[ascii::line_end(rest)..],
            _ if depth == 0 && byte.is_ascii_whitespace() => {}
            _ if depth == 0 => return matches!(byte, b';' | b'!' | b'}'),
            b'@' if rest.starts_with(b"{") => {
                let Some(end) = memchr::memchr(b'}', rest) else {
                    return false;
                };
                tail = &rest[end + 1..];
            }
            b'\'' | b'"' => quote = Some(byte),
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'{' | b'}' => return false,
            _ => {}
        }
    }
    depth == 0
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

fn sass_media_end(source: &str, mut pos: usize) -> usize {
    let bytes = source.as_bytes();
    loop {
        pos += ascii::skip_spaces(&bytes[pos..]);
        let end = name_end(source, pos);
        match &source[pos..end] {
            "only" | "not" | "all" | "braille" | "embossed" | "handheld" | "print"
            | "projection" | "screen" | "speech" | "tty" | "tv" => {
                pos = end + usize::from(bytes.get(end) == Some(&b','));
            }
            _ => return pos,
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
