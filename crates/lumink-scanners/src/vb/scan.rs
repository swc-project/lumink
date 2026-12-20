//! Byte dispatch with a bounded group stack. Each argument list and each
//! interpolation has its own pending declaration or member access.

use memchr::{memchr, memchr3};

use super::{
    Part, Region, Role, Sink, VisualBasic,
    words::{self, Expect},
};
use crate::{ascii, code};

const MAX_DEPTH: u8 = 32;

pub(super) fn scan(_: VisualBasic, source: &str, sink: &mut impl Sink<Part>) {
    let mut scanner = Scanner {
        source,
        at: 0,
        region: Region::Body,
        in_enum: false,
        sink,
    };
    scanner.items(Group::Document, 0);
    scanner.end_header();
}

struct Scanner<'a, 's, S> {
    source: &'a str,
    at: usize,
    region: Region,
    in_enum: bool,
    sink: &'s mut S,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Document,
    Arguments,
    Parameters,
    TypeParameters,
    Types,
    Attributes,
    Braces,
    Interpolation,
}

impl Group {
    fn first(self) -> Expect {
        match self {
            Self::Document => Expect::Statement,
            Self::Parameters => Expect::Parameter,
            Self::TypeParameters => Expect::TypeDeclaration,
            Self::Types => Expect::Type,
            Self::Attributes => Expect::Attribute,
            Self::Arguments => Expect::Variable,
            _ => Expect::Expression,
        }
    }

    fn close(self) -> u8 {
        match self {
            Self::Attributes => b'>',
            Self::Braces | Self::Interpolation => b'}',
            _ => b')',
        }
    }
}

impl<'a, S: Sink<Part>> Scanner<'a, '_, S> {
    #[inline]
    fn rest(&self) -> &'a [u8] {
        &self.source.as_bytes()[self.at..]
    }

    #[inline]
    fn token(&mut self, role: Role, start: usize, end: usize) {
        self.sink.token(
            Part {
                role,
                region: self.region,
            },
            start..end,
        );
    }

    #[inline]
    fn take(&mut self, role: Role, len: usize) {
        self.token(role, self.at, self.at + len);
        self.at += len;
    }

    fn open(&mut self, role: Role) {
        self.sink.open(
            Part {
                role,
                region: self.region,
            },
            self.at,
        );
    }

    fn end_header(&mut self) {
        if self.region == Region::Header {
            self.sink.close(self.at);
            self.region = Region::Body;
        }
    }

    fn items(&mut self, group: Group, depth: u8) {
        use Expect::*;
        let mut expect = group.first();
        loop {
            if self.at == 0 || matches!(self.source.as_bytes()[self.at - 1], b'\r' | b'\n') {
                self.indent();
            }
            let gap = self.at;
            self.at += ascii::skip_spaces(self.rest());
            let bytes = self.rest();
            let Some(&first) = bytes.first() else { return };
            if group != Group::Document && first == group.close() {
                return;
            }
            expect = match bytes {
                [b'\r' | b'\n', ..] => {
                    if group == Group::Document {
                        self.end_header();
                        expect = Statement;
                    }
                    self.at += newline_len(bytes);
                    expect
                }
                [b'_', ..] if self.continuation() => expect,
                [b'\'', ..] => {
                    self.comment(1);
                    Expression
                }
                [b'"', ..] | [b'$', b'"', ..] => {
                    self.string(first == b'$', depth);
                    Expression
                }
                [b'#', ..] => {
                    self.hash_literal(expect == Statement && group == Group::Document);
                    Expression
                }
                // VB radix literals start with an ampersand. Keep a leading
                // zero separate from a following identifier in malformed input.
                [b'0', b'x' | b'X' | b'o' | b'O' | b'b' | b'B', ..] => {
                    self.take(Role::Number, 1);
                    Expression
                }
                [b'0'..=b'9', ..] | [b'.', b'0'..=b'9', ..] => {
                    let end = code::number_end(bytes, 0, false);
                    self.take(Role::Number, suffix(bytes, end));
                    Expression
                }
                [b'&', radix, ..] if self.radix_number(*radix) => Expression,
                [b'(', ..] if depth < MAX_DEPTH => {
                    let params = matches!(expect, Routine | Parameters);
                    let types = starts_word(&bytes[1..], b"of");
                    let child = match (types, params) {
                        (true, true) => Group::TypeParameters,
                        (true, false) => Group::Types,
                        (false, true) => Group::Parameters,
                        (false, false) => Group::Arguments,
                    };
                    self.group(child, depth);
                    if types && params {
                        Parameters
                    } else {
                        Expression
                    }
                }
                [b'{', ..] if depth < MAX_DEPTH => {
                    self.group(Group::Braces, depth);
                    Expression
                }
                [b'<', b'a'..=b'z' | b'A'..=b'Z' | b'_', ..]
                    if depth < MAX_DEPTH && matches!(expect, Statement | Parameter) =>
                {
                    self.group(Group::Attributes, depth);
                    expect
                }
                [b'(' | b')' | b'{' | b'}', ..] => {
                    self.take(Role::Bracket, 1);
                    Expression
                }
                [b':', b'=', ..] => {
                    self.take(Role::Operator, 2);
                    Variable
                }
                [b':', ..] if group == Group::Interpolation => {
                    self.take(Role::Delimiter, 1);
                    let len = memchr3(b'}', b'\r', b'\n', self.rest()).unwrap_or(self.rest().len());
                    self.take(Role::Format, len);
                    return;
                }
                [b':', ..] => {
                    if group == Group::Document {
                        self.end_header();
                    }
                    self.take(Role::Delimiter, 1);
                    Statement
                }
                [b',', ..] => {
                    self.take(Role::Delimiter, 1);
                    group.first()
                }
                [b'.', ..] => {
                    self.take(Role::Delimiter, 1);
                    match expect {
                        Type | QualifiedType => QualifiedType,
                        Attribute => Attribute,
                        _ => Member,
                    }
                }
                [b'?', b'.', ..] | [b'!', ..] => {
                    self.take(Role::Operator, if first == b'?' { 2 } else { 1 });
                    Member
                }
                [
                    b'+' | b'-' | b'*' | b'/' | b'\\' | b'^' | b'&' | b'<' | b'>' | b'=',
                    ..,
                ] => {
                    self.take(Role::Operator, operator_len(bytes));
                    Variable
                }
                _ => {
                    if let Some(end) = name_end(self.source, self.at) {
                        self.word(gap, end, expect, group)
                    } else {
                        self.at = ascii::next_char(self.source, self.at);
                        Expression
                    }
                }
            };
        }
    }

    fn group(&mut self, group: Group, depth: u8) {
        let round = group.close() == b')';
        let parameters = group == Group::Parameters;
        if round {
            self.open(Role::Round);
        }
        let (begin, end) = match group {
            Group::Parameters => (Role::ParametersBegin, Role::ParametersEnd),
            _ if round => (Role::RoundBegin, Role::RoundEnd),
            _ => (Role::Bracket, Role::Bracket),
        };
        if group == Group::Attributes {
            self.token(Role::Operator, self.at, self.at + 1);
        }
        self.take(begin, 1);
        if parameters && self.region == Region::Header {
            self.open(Role::Parameters);
        }
        self.items(group, depth + 1);
        if parameters && self.region == Region::Header {
            self.sink.close(self.at);
        }
        if self.rest().first() == Some(&group.close()) {
            if group == Group::Attributes {
                self.token(Role::Operator, self.at, self.at + 1);
            }
            self.take(end, 1);
        }
        if round {
            self.sink.close(self.at);
        }
    }

    fn indent(&mut self) {
        let bytes = self.rest();
        let Some(&unit @ (b'\t' | b' ')) = bytes.first() else {
            return;
        };
        let len = bytes.iter().take_while(|&&b| b == unit).count();
        self.token(Role::Indentation, self.at, self.at + len);
        let width = if unit == b'\t' { 1 } else { 2 };
        for i in 0..len / width {
            let odd = i % 2 == 0;
            self.take(
                if width == 1 {
                    Role::Tab(odd)
                } else {
                    Role::Spaces(odd)
                },
                width,
            );
        }
        self.at += len % width;
    }

    fn continuation(&mut self) -> bool {
        if self.at == 0 || !matches!(self.source.as_bytes()[self.at - 1], b' ' | b'\t') {
            return false;
        }
        let bytes = self.rest();
        let after = 1 + ascii::skip_spaces(&bytes[1..]);
        if bytes.get(after) == Some(&b'\'') {
            self.at += after;
            self.comment(1);
            self.at += newline_len(self.rest());
            return true;
        }
        let len = newline_len(&bytes[after..]);
        if len == 0 {
            return false;
        }
        self.at += after + len;
        true
    }

    fn comment(&mut self, marker: usize) {
        let len = ascii::line_end(self.rest());
        self.token(Role::Comment, self.at, self.at + len);
        self.token(Role::CommentMarker, self.at, self.at + marker);
        self.at += len;
    }

    fn word(&mut self, gap: usize, end: usize, expect: Expect, group: Group) -> Expect {
        use Expect::*;
        let start = self.at;
        let text = &self.source[start..end];
        let mut scratch = [0; 20];
        let word = ascii::lowercase(text, &mut scratch).unwrap_or("");
        let bytes = self.source.as_bytes();
        let next = end + ascii::skip_spaces(&bytes[end..]);
        let tail = &bytes[next..];
        let call = tail.starts_with(b"(");
        let dotted = tail.starts_with(b".");
        if word == "rem" && expect != Member && bytes.get(end).is_none_or(u8::is_ascii_whitespace) {
            self.comment(end - start);
            return Expression;
        }
        if matches!(word, "end" | "exit" | "public" | "private")
            && expect != Member
            && let Some(after) = self.clause(gap, end, word, next)
        {
            return after;
        }
        if word == "dim"
            && expect == Statement
            && let Some(name) = name_end(self.source, next)
        {
            return self.dim(end, next, name);
        }
        if word == "of" && group == Group::TypeParameters {
            self.take(Role::Storage, end - start);
            return TypeDeclaration;
        }

        // An invoked member is both a call and a property. Both views of the
        // same bytes stay ordered without a second pass over the statement.
        if expect == Member && call {
            self.token(Role::Call, start, end);
        }
        let (role, after) = match expect {
            Member => (Role::Property, Expression),
            Routine if word == "new" => {
                self.token(Role::Constructor, start, end);
                (Role::Keyword, Parameters)
            }
            Routine => (Role::Routine, Parameters),
            Delegate if matches!(word, "sub" | "function") => (Role::Storage, DelegateName),
            Property => (Role::Property, Parameters),
            TypeDeclaration | DelegateName => (Role::DeclaredType, Parameters),
            Attribute => (Role::Attribute, if dotted { Attribute } else { Expression }),
            Label => (Role::Label, Expression),
            OptionName if matches!(word, "strict" | "infer" | "explicit" | "compare") => {
                (Role::Storage, OptionValue)
            }
            OptionValue if matches!(word, "on" | "off" | "binary" | "text") => {
                (Role::Storage, Expression)
            }
            Statement if self.in_enum => (Role::Constant, Expression),
            Statement if tail.starts_with(b":") => (Role::Label, Expression),
            _ if tail.starts_with(b":=") => (Role::Parameter, Expression),
            _ if let Some(keyword) = words::keyword(word) => keyword,
            Parameter => (Role::Parameter, Expression),
            QualifiedType => (Role::DeclaredType, Type),
            Type if call && starts_word(&tail[1..], b"of") => (Role::DeclaredType, Type),
            Type => (Role::TypeReference, Type),
            _ if call && words::intrinsic(word) => (Role::Intrinsic, Expression),
            _ if call || expect == Call && !dotted => (Role::Call, Expression),
            _ if !dotted
                && (expect == Variable
                    || matches!(
                        tail.first(),
                        Some(b'+' | b'-' | b'=' | b'*' | b'<' | b'>' | b'/' | b'\\' | b'&' | b')')
                    )) =>
            {
                (Role::Variable, Expression)
            }
            _ => {
                self.at = end;
                return Expression;
            }
        };
        if group == Group::Document
            && self.region == Region::Body
            && matches!(role, Role::RoutineKey)
            && expect == Statement
            && (start == 0 || matches!(bytes[start - 1], b'\r' | b'\n'))
            && name_end(self.source, next).is_some_and(|name| {
                bytes[name + ascii::skip_spaces(&bytes[name..])..].starts_with(b"(")
            })
        {
            self.region = Region::Header;
            self.open(Role::Header);
        }
        if word == "enum" && after == TypeDeclaration {
            self.in_enum = true;
        }

        // TextMate spans horizontal separation around storage declarations
        // and before variable references, while Zed captures just the word.
        let padded =
            matches!(role, Role::Storage | Role::RoutineKey) && self.region != Region::Header;
        if padded {
            self.token(Role::StorageClause, gap, next);
            self.token(Role::Keyword, start, end);
            self.at = next;
        } else {
            let from = if matches!(role, Role::Variable) && expect == Variable {
                gap
            } else {
                start
            };
            self.token(role, from, end);
            self.at = end;
        }
        after
    }

    fn clause(&mut self, gap: usize, end: usize, first: &str, next: usize) -> Option<Expect> {
        let last = name_end(self.source, next)?;
        let mut scratch = [0; 16];
        let second = ascii::lowercase(&self.source[next..last], &mut scratch)?;
        let (role, after) = match (first, second) {
            ("public" | "private", "sub") => (Role::StorageClause, Expect::Routine),
            ("public" | "private", "property") => (Role::StorageClause, Expect::Property),
            ("end", "enum") => {
                self.in_enum = false;
                (Role::StorageClause, Expect::Expression)
            }
            (
                "end",
                "function" | "sub" | "class" | "property" | "module" | "namespace" | "structure"
                | "interface" | "operator" | "event" | "get" | "set",
            ) => (Role::StorageClause, Expect::Expression),
            (
                "end" | "exit",
                "if" | "select" | "while" | "for" | "do" | "try" | "using" | "with" | "synclock"
                | "function" | "sub" | "property",
            ) => (Role::ControlClause, Expect::Expression),
            _ => return None,
        };
        let start = self.at;
        self.at = if matches!(role, Role::StorageClause) {
            last + ascii::skip_spaces(&self.source.as_bytes()[last..])
        } else {
            last
        };
        self.token(role, gap, self.at);
        self.token(Role::Keyword, start, end);
        self.token(Role::Keyword, next, last);
        Some(after)
    }

    fn dim(&mut self, end: usize, name: usize, last: usize) -> Expect {
        let bytes = self.source.as_bytes();
        let comma = last + ascii::skip_spaces(&bytes[last..]);
        let after = comma + usize::from(bytes.get(comma) == Some(&b','));
        self.token(Role::Dim, self.at, after);
        self.token(Role::Storage, self.at, end);
        self.token(Role::DimName, name, last);
        self.token(Role::DimComma, comma, after);
        self.at = after;
        if after > comma {
            Expect::Variable
        } else {
            Expect::Expression
        }
    }

    fn string(&mut self, interpolated: bool, depth: u8) {
        self.open(Role::Literal);
        if interpolated {
            self.take(Role::InterpolationPrefix, 1);
        }
        self.open(Role::Quoted);
        self.take(Role::QuoteBegin, 1);
        loop {
            let bytes = self.rest();
            let special = if interpolated {
                memchr3(b'"', b'{', b'}', bytes)
            } else {
                memchr(b'"', bytes)
            };
            let Some(index) = special else {
                self.at += bytes.len();
                break;
            };
            self.at += index;
            let mark = bytes[index];
            if bytes.get(index + 1) == Some(&mark) {
                if mark == b'"' {
                    self.take(Role::Escape, 2);
                } else {
                    self.at += 2;
                }
            } else if mark == b'"' {
                self.take(Role::QuoteEnd, 1);
                if !interpolated && matches!(self.rest().first(), Some(b'c' | b'C')) {
                    self.at += 1;
                }
                break;
            } else if mark == b'{' && depth < MAX_DEPTH {
                self.group(Group::Interpolation, depth);
            } else {
                self.at += 1;
            }
        }
        self.sink.close(self.at);
        self.sink.close(self.at);
    }

    fn hash_literal(&mut self, at_start: bool) {
        let bytes = self.rest();
        let first = 1 + ascii::skip_spaces(&bytes[1..]);
        if bytes.get(first).is_some_and(u8::is_ascii_digit) {
            let end =
                memchr3(b'#', b'\r', b'\n', &bytes[first..]).map_or(bytes.len(), |pos| first + pos);
            self.take(Role::Date, end + usize::from(bytes.get(end) == Some(&b'#')));
        } else if at_start
            && self.region == Region::Body
            && bytes.get(first).is_some_and(u8::is_ascii_alphabetic)
        {
            let end = self.at + ascii::line_end(bytes);
            self.token(Role::Directive, self.at, end);
            Scanner {
                source: &self.source[..end],
                at: self.at + 1,
                region: Region::Directive,
                in_enum: false,
                sink: self.sink,
            }
            .items(Group::Document, 0);
            self.at = end;
        } else {
            self.at += 1;
        }
    }

    fn radix_number(&mut self, radix: u8) -> bool {
        let radix = match radix.to_ascii_lowercase() {
            b'h' => 16,
            b'o' => 8,
            b'b' => 2,
            _ => return false,
        };
        let bytes = self.rest();
        let end = code::digits(bytes, 2, radix);
        if end == 2 {
            return false;
        }
        self.take(Role::Number, suffix(bytes, end));
        true
    }
}

fn name_end(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let first = *bytes.get(start)?;
    if first == b'[' {
        let end = code::ident_end(source, start + 1, b"");
        return (end > start + 1 && bytes.get(end) == Some(&b']')).then_some(end + 1);
    }
    if first != b'_'
        && !first.is_ascii_alphabetic()
        && (first.is_ascii() || !unicode_ident::is_xid_start(source[start..].chars().next()?))
    {
        return None;
    }
    let end = code::ident_end(source, start, b"");
    Some(end + usize::from(matches!(bytes.get(end), Some(b'$' | b'%'))))
}

fn starts_word(bytes: &[u8], word: &[u8]) -> bool {
    let bytes = &bytes[ascii::skip_spaces(bytes)..];
    bytes
        .get(..word.len())
        .is_some_and(|s| s.eq_ignore_ascii_case(word))
        && bytes
            .get(word.len())
            .is_none_or(|&b| !b.is_ascii_alphanumeric() && b != b'_')
}

fn newline_len(bytes: &[u8]) -> usize {
    match bytes {
        [b'\r', b'\n', ..] => 2,
        [b'\r' | b'\n', ..] => 1,
        _ => 0,
    }
}

fn suffix(bytes: &[u8], end: usize) -> usize {
    end + match &bytes[end..] {
        [b'u' | b'U', b'i' | b'I' | b'l' | b'L' | b's' | b'S', ..] => 2,
        [
            b'i' | b'I' | b'l' | b'L' | b's' | b'S' | b'f' | b'F' | b'd' | b'D' | b'r' | b'R'
            | b'%' | b'&' | b'@' | b'!' | b'#',
            ..,
        ] => 1,
        _ => 0,
    }
}

fn operator_len(bytes: &[u8]) -> usize {
    match bytes {
        [b'<', b'<', b'=', ..] | [b'>', b'>', b'=', ..] => 3,
        [b'<', b'<' | b'>', ..] | [b'>', b'>', ..] | [_, b'=', ..] => 2,
        _ => 1,
    }
}
