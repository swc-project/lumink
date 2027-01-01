//! Scan physical lines in order. A caret can retain the current position
//! across a newline, while grouped commands also retain their outer statement.

use memchr::{memchr, memchr2};
use swc_next_simd::memchr::AsciiByteSet;

use super::{Part, Sink, expansion};
use crate::ascii;

const META: AsciiByteSet = AsciiByteSet::new(b"%!\"^&|<>()");
const WORD: AsciiByteSet = META.with_bytes(b" \t");
const COMMAND: AsciiByteSet = WORD.with_bytes(b"/:");
const OPTION: AsciiByteSet = WORD.with_bytes(b"=:");
const MAX_DEPTH: usize = 96;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Command,
    Arguments,
    Echo,
    Exit,
    Local,
    ForHeader,
    ForSet,
    ForDo,
    AfterGroup,
}

enum Frame {
    Statement(Option<u64>),
    Group(Position),
}

struct Scanner<'a, S> {
    source: &'a str,
    sink: &'a mut S,
    at: usize,
    end: usize,
    position: Position,
    stack: Vec<Frame>,
    // None distinguishes a doubled percent escape from a FOR parameter.
    names: Option<u64>,
    continued: bool,
}

pub(super) fn document(source: &str, sink: &mut impl Sink<Part>) {
    let mut scanner = Scanner {
        source,
        sink,
        at: source.len() - source.trim_start_matches('\u{feff}').len(),
        end: 0,
        position: Position::Command,
        stack: Vec::new(),
        names: None,
        continued: false,
    };
    while scanner.at < source.len() {
        scanner.end = scanner.at + ascii::line_end(&source.as_bytes()[scanner.at..]);
        scanner.line();
        if scanner.at < source.len() {
            let crlf = source[scanner.at..].starts_with("\r\n");
            scanner.at += 1 + usize::from(crlf);
        }
    }
    scanner.close_all();
}

impl<'a, S: Sink<Part>> Scanner<'a, S> {
    fn tail(&self) -> &'a str {
        &self.source[self.at..self.end]
    }

    fn bytes(&self) -> &'a [u8] {
        self.tail().as_bytes()
    }

    fn spaces(&mut self) {
        self.at += ascii::skip_spaces(self.bytes());
    }

    fn take(&mut self, part: Part, len: usize) {
        self.sink.token(part, self.at..self.at + len);
        self.at += len;
    }

    fn prefix(&self, stops: &AsciiByteSet) -> usize {
        stops.find(self.bytes()).unwrap_or(self.end - self.at)
    }

    fn line(&mut self) {
        self.continued = false;
        let mut last = self.at;
        while self.at < self.end {
            if self.position != Position::ForSet {
                self.spaces();
            }
            if self.at == self.end {
                break;
            }
            if self.stack.len() >= MAX_DEPTH {
                self.at = self.end;
                self.close_all();
                break;
            }
            let start = self.at;
            let bytes = self.bytes();
            match bytes[0] {
                b'(' if self.position == Position::Echo => self.take(Part::Literal, 1),
                b')' if self.position == Position::Echo
                    && !self.stack.iter().any(|f| matches!(f, Frame::Group(_))) =>
                {
                    self.take(Part::Literal, 1);
                }
                b'(' => self.group(),
                b')' => self.end_group(last),
                _ if self.position == Position::ForSet => self.for_set(),
                b'&' | b'|' => {
                    self.end_statements(last);
                    let double = bytes.get(1) == Some(&bytes[0]);
                    let pipe = bytes[0] == b'|' && !double;
                    self.take(
                        if pipe { Part::Pipe } else { Part::Conditional },
                        1 + usize::from(double),
                    );
                    self.position = Position::Command;
                }
                b'<' | b'>' => self.redirect(0),
                b'0'..=b'9' if matches!(bytes.get(1), Some(b'<' | b'>')) => self.redirect(1),
                b'^' => self.escaped_word(0, &WORD),
                _ if self.position == Position::Command => self.command(),
                _ => self.argument(),
            }
            debug_assert!(self.at > start);
            last = self.at;
        }
        if !self.continued && self.position != Position::ForSet {
            self.end_statements(last);
            self.position = Position::Command;
        }
    }

    fn statement(&mut self, part: Part, start: usize) {
        self.stack.push(Frame::Statement(self.names));
        self.sink.open(part, start);
    }

    fn end_statements(&mut self, end: usize) {
        while let Some(&Frame::Statement(names)) = self.stack.last() {
            self.names = names;
            self.stack.pop();
            self.sink.close(end);
        }
    }

    fn close_all(&mut self) {
        for _ in self.stack.drain(..) {
            self.sink.close(self.at);
        }
        self.position = Position::Command;
        self.names = None;
    }

    fn group(&mut self) {
        let (after, inside) = match self.position {
            Position::ForHeader => (Position::ForDo, Position::ForSet),
            Position::ForSet => (Position::ForSet, Position::ForSet),
            _ => (Position::AfterGroup, Position::Command),
        };
        self.stack.push(Frame::Group(after));
        self.position = inside;
        self.sink.open(Part::Group, self.at);
        self.sink.token(Part::Bracket, self.at..self.at + 1);
        self.take(Part::Open, 1);
    }

    fn end_group(&mut self, end: usize) {
        self.end_statements(end);
        self.sink.token(Part::Bracket, self.at..self.at + 1);
        self.take(Part::Close, 1);
        if let Some(Frame::Group(after)) = self.stack.pop() {
            self.sink.close(self.at);
            self.position = after;
        }
    }

    fn command(&mut self) {
        let start = self.at;
        let silent = self.tail().starts_with('@');
        if silent {
            self.at += 1;
            self.spaces();
        }

        let command = self.at;
        let bytes = self.bytes();
        let len = self.prefix(&COMMAND);
        let mut folded = [0; 24];
        let word = ascii::lowercase(&self.tail()[..len], &mut folded).unwrap_or("");
        let switch = if word == "echo" {
            let rest = &self.tail()[len..];
            let spaces = ascii::skip_spaces(rest.as_bytes());
            let stop = spaces + ascii::word_len(&rest.as_bytes()[spaces..]);
            let value = &rest[spaces..stop];
            ((value.eq_ignore_ascii_case("off") || value.eq_ignore_ascii_case("on"))
                && rest.as_bytes()[stop..].iter().all(u8::is_ascii_whitespace))
            .then_some((command + len + spaces, value.len()))
        } else {
            None
        };
        let rem = matches!(word, "rem" | "rem.");
        if rem {
            self.sink.token(Part::Comment, start..self.end);
        } else if let (true, Some((offset, size))) = (silent, switch) {
            self.sink.token(Part::Statement, start..offset + size);
        } else if word == "for" {
            self.statement(Part::Repeat, start);
            self.names = Some(self.names.unwrap_or(0));
        } else if matches!(
            word,
            "if" | "goto" | "call" | "exit" | "setlocal" | "endlocal"
        ) {
            self.statement(Part::Statement, start);
        }
        if silent {
            self.sink.token(Part::At, start..start + 1);
        }
        if silent && len == 0 {
            return;
        }

        self.position = Position::Arguments;
        match word {
            "rem" | "rem." => {
                self.sink.token(Part::Rem, command..self.end);
                self.take(Part::RemMarker, 3);
                self.at = self.end;
            }
            "echo" | "echo." => {
                if let Some((offset, size)) = switch {
                    self.take(
                        if silent {
                            Part::CommandWord
                        } else {
                            Part::Command
                        },
                        len,
                    );
                    self.at = offset;
                    if !silent {
                        self.sink.token(Part::Literal, offset..offset + size);
                    }
                    self.take(Part::Special, size);
                } else {
                    self.sink.token(Part::Function, command..command + len);
                    self.take(Part::CommandWord, 4);
                    self.at = command + len;
                    self.position = Position::Echo;
                }
            }
            "if" => {
                self.take(Part::Condition, len);
                self.condition();
                self.position = Position::Command;
            }
            "for" => {
                self.take(Part::For, len);
                self.position = Position::ForHeader;
            }
            "goto" | "call" => {
                self.take(Part::Flow, len);
                self.spaces();
                if self.tail().starts_with(':') {
                    self.label(false);
                } else if word == "call" {
                    self.position = Position::Command;
                } else {
                    self.at += self.prefix(&WORD);
                }
            }
            "exit" => {
                self.take(Part::Flow, len);
                self.position = Position::Exit;
            }
            "setlocal" | "endlocal" => {
                self.take(Part::CommandWord, len);
                self.position = Position::Local;
            }
            "set" => {
                self.take(Part::Set, len);
                self.set();
            }
            _ if bytes.starts_with(b"::") => {
                self.sink.token(Part::ColonComment, command..self.end);
                self.take(Part::ColonMarker, 2);
                self.at = self.end;
            }
            _ if bytes.starts_with(b":") => self.label(true),
            _ if len == 0 && self.prefix(&WORD) == 0 => self.argument(),
            _ if builtin(word) => self.take(Part::Command, len),
            _ => self.take(Part::Function, self.prefix(&WORD)),
        }
    }

    fn label(&mut self, declaration: bool) {
        if declaration {
            self.sink.token(Part::Label, self.at..self.end);
        }
        self.take(Part::Separator, 1);
        self.take(Part::Special, self.prefix(&WORD));
        if declaration {
            self.at = self.end;
        }
    }

    fn condition(&mut self) {
        self.spaces();
        if self
            .bytes()
            .get(..2)
            .is_some_and(|v| v.eq_ignore_ascii_case(b"/i"))
        {
            self.at += 2;
            self.spaces();
        }
        if self.tail()[..self.prefix(&WORD)].eq_ignore_ascii_case("not") {
            self.take(Part::Logical, 3);
            self.spaces();
        }
        let len = self.prefix(&WORD);
        let mut folded = [0; 16];
        let pred = ascii::lowercase(&self.tail()[..len], &mut folded);
        if matches!(
            pred,
            Some("exist" | "defined" | "errorlevel" | "cmdextversion")
        ) {
            self.take(Part::Special, len);
            self.spaces();
            self.operand(matches!(pred, Some("errorlevel" | "cmdextversion")));
            return;
        }

        self.operand(false);
        self.spaces();
        let op = ascii::word_len(self.bytes());
        if self.tail().starts_with("==") {
            self.take(Part::Comparison, 2);
        } else if matches!(
            ascii::lowercase(&self.tail()[..op], &mut [0; 3]),
            Some("equ" | "neq" | "lss" | "leq" | "gtr" | "geq")
        ) {
            self.take(Part::Comparison, op);
        } else {
            return;
        }
        self.spaces();
        self.operand(false);
    }

    fn operand(&mut self, number: bool) {
        const OPERAND: AsciiByteSet = WORD.with_bytes(b"=");
        while self.at < self.end {
            match self.bytes()[0] {
                b'%' | b'!' => self.expand(false),
                b'"' => self.quoted(Part::Literal),
                b'^' => self.escaped_word(0, &OPERAND),
                _ => {
                    let len = self.prefix(&OPERAND);
                    if len == 0 {
                        break;
                    }
                    self.literal(len, number, &OPERAND);
                }
            }
        }
    }

    fn argument(&mut self) {
        let bytes = self.bytes();
        let len = self.prefix(&WORD);
        let word = &self.tail()[..len];
        match self.position {
            Position::ForHeader
                if word.eq_ignore_ascii_case("/f") || word.eq_ignore_ascii_case("/r") =>
            {
                self.for_option(word);
                return;
            }
            Position::ForHeader if word.eq_ignore_ascii_case("in") => {
                self.take(Part::In, len);
                return;
            }
            Position::ForHeader if bytes.starts_with(b"%%") => {
                if let Some(&name) = bytes.get(2) {
                    *self.names.get_or_insert(0) |= expansion::loop_bit(name);
                }
                self.expand(false);
                return;
            }
            Position::ForDo if word.eq_ignore_ascii_case("do") => {
                self.take(Part::Do, len);
                self.position = Position::Command;
                return;
            }
            Position::AfterGroup if word.eq_ignore_ascii_case("else") => {
                self.take(Part::Condition, len);
                self.position = Position::Command;
                return;
            }
            Position::Local => {
                if matches!(
                    ascii::lowercase(word, &mut [0; 24]),
                    Some(
                        "enableextensions"
                            | "disableextensions"
                            | "enabledelayedexpansion"
                            | "disabledelayedexpansion"
                    )
                ) {
                    self.take(Part::Special, len);
                    return;
                }
            }
            Position::Exit if word.eq_ignore_ascii_case("/b") => {
                self.at += len;
                return;
            }
            _ => {}
        }
        match bytes[0] {
            b'%' | b'!' => self.expand(false),
            b'"' => self.quoted(if self.position == Position::ForHeader {
                Part::Option
            } else {
                Part::Literal
            }),
            b'/' | b'-'
                if self.position != Position::Echo && len > 1 && !bytes[1].is_ascii_digit() =>
            {
                self.take(Part::Option, self.prefix(&OPTION));
                if matches!(self.bytes().first(), Some(b':' | b'=')) {
                    self.take(Part::OptionEqual, 1);
                }
            }
            _ => self.literal(len, self.position == Position::Exit, &WORD),
        }
    }

    fn literal(&mut self, len: usize, number: bool, stops: &AsciiByteSet) {
        if self.bytes().get(len) == Some(&b'^') {
            self.escaped_word(len, stops);
            return;
        }
        let bytes = &self.bytes()[..len];
        let digits = bytes.strip_prefix(b"-").unwrap_or(bytes);
        let numeric = !digits.is_empty() && digits.iter().all(u8::is_ascii_digit);
        if numeric && number {
            self.take(Part::Number, len);
        } else {
            self.sink.token(Part::Literal, self.at..self.at + len);
            if numeric {
                self.take(Part::Numeric, len);
            } else if bytes.eq_ignore_ascii_case(b"nul") {
                self.take(Part::NullDevice, len);
            } else {
                self.at += len;
            }
        }
    }

    // Zed includes the /F options or /R directory with the switch. The
    // TextMate path still needs the string and expansions inside the options.
    fn for_option(&mut self, word: &str) {
        let start = self.at;
        self.at += word.len();
        let next = self.at + ascii::skip_spaces(self.bytes());
        if self.source.as_bytes().get(next) == Some(&b'"') {
            self.at = next;
            self.quoted_from(Part::Option, start);
            return;
        }
        if word.eq_ignore_ascii_case("/r") && !self.source[next..self.end].starts_with('/') {
            let len = WORD
                .find(&self.source.as_bytes()[next..self.end])
                .unwrap_or(self.end - next);
            if len > 0 {
                self.at = next + len;
            }
        }
        self.sink.token(Part::Option, start..self.at);
    }

    // In a FOR set, Zed splits literals only at expansions and groups.
    // Quotes still delimit TextMate strings and protect literal parentheses.
    fn for_set(&mut self) {
        const QUOTED: AsciiByteSet = AsciiByteSet::new(b"%!\"");
        const SET: AsciiByteSet = QUOTED.with_bytes(b"()^");
        let mut literal = self.at;
        let mut quoted = false;
        loop {
            let len = self.prefix(if quoted { &QUOTED } else { &SET });
            if S::SCOPES && !quoted {
                for index in memchr::memchr2_iter(b',', b';', &self.bytes()[..len]) {
                    let start = self.at + index;
                    self.sink.token(Part::Separator, start..start + 1);
                }
            }
            self.at += len;
            match self.bytes().first() {
                Some(b'%' | b'!') => {
                    self.sink.token(Part::Literal, literal..self.at);
                    self.expand(false);
                    literal = self.at;
                }
                Some(b'"') if !S::SCOPES => {
                    self.at += 1;
                    quoted = !quoted;
                }
                Some(b'"') if quoted => {
                    self.take(Part::QuoteEnd, 1);
                    self.sink.close(self.at);
                    quoted = false;
                }
                Some(b'"') => {
                    self.sink.open(Part::Quoted, self.at);
                    self.take(Part::QuoteStart, 1);
                    quoted = true;
                }
                Some(b'^') => self.caret(),
                _ => break,
            }
        }
        if S::SCOPES && quoted {
            self.sink.close(self.at);
        }
        self.sink.token(Part::Literal, literal..self.at);
    }

    fn caret(&mut self) {
        self.take(Part::Escape, 1);
        if self.at == self.end {
            self.continued = true;
        } else {
            self.at = ascii::next_char(self.source, self.at);
        }
    }

    fn escaped_word(&mut self, len: usize, stops: &AsciiByteSet) {
        self.sink.open(Part::Literal, self.at);
        self.at += len;
        while self.tail().starts_with('^') {
            self.caret();
            self.at += self.prefix(stops);
        }
        self.sink.close(self.at);
    }

    fn expand(&mut self, embedded: bool) {
        let len = expansion::scan(self.tail(), self.at, self.names, embedded, self.sink);
        if len == 1 && !embedded {
            self.sink.token(Part::Literal, self.at..self.at + 1);
        }
        self.at += len;
    }

    fn quoted(&mut self, outer: Part) {
        self.quoted_from(outer, self.at);
    }

    fn quoted_from(&mut self, outer: Part, start: usize) {
        let len = memchr(b'"', &self.bytes()[1..]).map_or(self.end - self.at, |i| i + 2);
        let range = self.at..self.at + len;
        self.sink.token(outer, start..range.end);
        self.sink.token(Part::Quoted, range.clone());
        self.take(Part::QuoteStart, 1);
        self.quoted_body(range.end);
    }

    fn quoted_body(&mut self, end: usize) {
        while let Some(i) = memchr2(b'%', b'!', &self.source.as_bytes()[self.at..end]) {
            self.at += i;
            self.expand(true);
        }
        if self.at < end && self.source.as_bytes()[end - 1] == b'"' {
            self.sink.token(Part::QuoteEnd, end - 1..end);
        }
        self.at = end;
    }

    fn redirect(&mut self, fd: usize) {
        let start = self.at;
        let bytes = &self.bytes()[fd..];
        let dup = bytes.get(1) == Some(&b'&');
        let len = 1 + usize::from(dup || bytes.starts_with(b">>"));
        let target = usize::from(dup && bytes.get(len).is_some_and(u8::is_ascii_digit));
        self.sink
            .token(Part::Redirect, start..start + fd + len + target);
        self.take(Part::Numeric, fd);
        self.take(Part::RedirectSign, len);
        self.at += target;
        if dup {
            return;
        }
        self.spaces();
        if self.tail().starts_with('"') {
            self.quoted(Part::Target);
            return;
        }
        self.sink.open(Part::Target, self.at);
        while self.at < self.end {
            if matches!(self.bytes()[0], b'%' | b'!') {
                self.expand(true);
                continue;
            }
            let len = self.prefix(&WORD);
            if len == 0 {
                break;
            }
            if self.bytes()[..len].eq_ignore_ascii_case(b"nul") {
                self.take(Part::NullDevice, len);
            } else {
                self.at += len;
            }
        }
        self.sink.close(self.at);
    }

    fn set(&mut self) {
        let start = self.at;
        self.spaces();
        let option = self.bytes().get(..2);
        if option.is_some_and(|v| v.eq_ignore_ascii_case(b"/a")) {
            self.sink.open(Part::Math, start);
            self.take(Part::Option, 2);
            self.spaces();
            self.expression();
            self.sink.close(self.at);
            return;
        }

        let prompt = option.is_some_and(|v| v.eq_ignore_ascii_case(b"/p"));
        if prompt {
            self.take(Part::Option, 2);
            self.spaces();
        }
        let quoted = self.tail().starts_with('"');
        if quoted {
            self.sink.open(Part::Quoted, self.at);
            self.take(Part::QuoteStart, 1);
        } else if prompt {
            self.sink.open(Part::Prompt, self.at);
        }
        const QUOTED_NAME: AsciiByteSet = AsciiByteSet::new(b"=\"");
        const NAME: AsciiByteSet = QUOTED_NAME.with_bytes(b"&|<>)");
        let name = self.prefix(if quoted { &QUOTED_NAME } else { &NAME });
        self.take(Part::Name, name);
        if self.tail().starts_with('=') {
            self.take(Part::Assign, 1);
            self.value(quoted);
        }
        if quoted && self.tail().starts_with('"') {
            self.take(Part::QuoteEnd, 1);
        }
        if quoted || prompt {
            self.sink.close(self.at);
        }
    }

    fn value(&mut self, quoted: bool) {
        const PLAIN: AsciiByteSet = AsciiByteSet::new(b"\"%!^&|<>)");
        const STRING: AsciiByteSet = AsciiByteSet::new(b"\"%!");
        while self.at < self.end {
            match self.bytes()[0] {
                b'%' | b'!' => self.expand(false),
                b'^' if !quoted => self.escaped_word(0, &PLAIN),
                b'"' if !quoted => self.quoted(Part::Literal),
                _ => {
                    let len = self.prefix(if quoted { &STRING } else { &PLAIN });
                    if len == 0 {
                        break;
                    }
                    if quoted {
                        self.take(Part::Literal, len);
                    } else {
                        self.literal(len, false, &PLAIN);
                    }
                }
            }
        }
    }

    fn expression(&mut self) {
        self.sink.open(Part::Literal, self.at);
        let quoted = self.tail().starts_with('"');
        if quoted {
            self.sink.open(Part::Quoted, self.at);
            self.take(Part::QuoteStart, 1);
        }
        let mut depth = 0usize;
        while self.at < self.end {
            let bytes = self.bytes();
            match bytes[0] {
                b'"' if quoted => {
                    self.take(Part::QuoteEnd, 1);
                    break;
                }
                b'&' | b'|' | b'<' | b'>' if !quoted => break,
                b')' if !quoted && depth == 0 => break,
                b'^' if !quoted => {
                    self.take(Part::Escape, 1);
                    self.continued = self.at == self.end;
                    if !self.continued {
                        self.math_operator();
                    }
                }
                b'(' => {
                    self.take(Part::Open, 1);
                    depth += 1;
                }
                b')' => {
                    self.take(Part::Close, 1);
                    depth = depth.saturating_sub(1);
                }
                b'%' if !bytes.starts_with(b"%%") => self.expand(true),
                b'!' => {
                    let start = self.at;
                    self.expand(true);
                    if self.at == start + 1 {
                        self.sink.token(Part::Logical, start..self.at);
                    }
                }
                b',' => self.take(Part::Separator, 1),
                b'=' => self.take(Part::Assign, 1),
                b'0'..=b'9' => self.take(Part::Numeric, ascii::word_len(bytes)),
                b'_' | b'a'..=b'z' | b'A'..=b'Z' => {
                    self.take(Part::Variable, ascii::word_len(bytes))
                }
                b' ' | b'\t' => self.spaces(),
                _ => self.math_operator(),
            }
        }
        if quoted {
            self.sink.close(self.at);
        }
        self.sink.close(self.at);
    }

    fn math_operator(&mut self) {
        let bytes = self.bytes();
        let len = match bytes {
            [b'%', b'%', ..] | [b'<', b'<', ..] | [b'>', b'>', ..] => 2,
            [b'+' | b'-' | b'*' | b'/' | b'&' | b'|' | b'^' | b'~', ..] => 1,
            _ => {
                self.at = ascii::next_char(self.source, self.at);
                return;
            }
        };
        if bytes.get(len) == Some(&b'=') {
            self.take(Part::Augmented, len + 1);
        } else {
            self.take(Part::Arithmetic, len);
        }
    }
}

// VS Code's command vocabulary, restricted to command positions. Include
// standard CMD built-ins whose names are truncated in the grammar.
#[rustfmt::skip]
fn builtin(word: &str) -> bool {
    matches!(word,
        "adprep" | "append" | "arp" | "assoc" | "at" | "atmadm" | "attrib" | "auditpol"
        | "autochk" | "autoconv" | "autofmt" | "bcdboot" | "bcdedit" | "bdehdcfg"
        | "bitsadmin" | "bootcfg" | "break" | "cacls" | "cd" | "certreq" | "certutil"
        | "change" | "chcp" | "chdir" | "chglogon" | "chgport" | "chgusr" | "chkdsk"
        | "chkntfs" | "choice" | "cipher" | "clip" | "cls" | "cluadmin" | "cluster"
        | "cmd" | "cmdkey" | "cmstp" | "color" | "comp" | "compact" | "convert" | "copy"
        | "cprofile" | "cscript" | "csvde" | "date" | "dcdiag" | "dcgpofix" | "dcpromo"
        | "defrag" | "del" | "dfscmd" | "dfsdiag" | "dfsrmig" | "diantz" | "dir"
        | "dirquota" | "diskcomp" | "diskcopy" | "diskpart" | "diskperf" | "diskraid"
        | "diskshadow" | "dispdiag" | "dnscmd" | "doskey" | "driverquery" | "dsacls"
        | "dsadd" | "dsamain" | "dsdbutil" | "dsget" | "dsmgmt" | "dsmod" | "dsmove"
        | "dsquery" | "dsrm" | "edit" | "erase" | "esentutl" | "eventcreate" | "eventquery"
        | "eventtriggers" | "evntcmd" | "expand" | "extract" | "fc" | "filescrn" | "find"
        | "findstr" | "finger" | "flattemp" | "forfiles" | "format" | "freedisk" | "fsutil"
        | "ftp" | "ftype" | "fveupdate" | "getmac" | "gettype" | "gpfixup" | "gpresult"
        | "gpupdate" | "graftabl" | "hashgen" | "help" | "helpctr" | "hostname" | "icacls"
        | "iisreset" | "inuse" | "ipconfig" | "ipxroute" | "irftp" | "ismserv" | "jetpack"
        | "klist" | "ksetup" | "ktmutil" | "ktpass" | "label" | "ldifde" | "ldp" | "lodctr"
        | "logman" | "logoff" | "lpq" | "lpr" | "macfile" | "makecab" | "manage-bde"
        | "mapadmin" | "md" | "mkdir" | "mklink" | "mmc" | "mode" | "more" | "mount"
        | "mountvol" | "move" | "mqbup" | "mqsvc" | "mqtgsvc" | "msdt" | "msg" | "msiexec"
        | "msinfo32" | "mstsc" | "nbtstat" | "net" | "netcfg" | "netdiag" | "netdom"
        | "netsh" | "netstat" | "nfsadmin" | "nfsshare" | "nfsstat" | "nlb" | "nlbmgr"
        | "nltest" | "nslookup" | "ntbackup" | "ntcmdprompt" | "ntdsutil" | "ntfrsutl"
        | "openfiles" | "pagefileconfig" | "path" | "pathping" | "pause" | "pentnt"
        | "perfmon" | "ping" | "pnpunattend" | "pnputil" | "popd" | "powercfg" | "powershell"
        | "powershell_ise" | "print" | "prompt" | "pubprn" | "pushd" | "pushprinterconnections"
        | "pwlauncher" | "qappsrv" | "qprocess" | "query" | "quser" | "qwinsta" | "rasdial"
        | "rcp" | "rd" | "rdpsign" | "reagentc" | "recover" | "redircmp" | "redirusr" | "reg"
        | "regini" | "regsvr32" | "relog" | "ren" | "rename" | "rendom" | "repadmin"
        | "repair-bde" | "replace" | "reset" | "rexec" | "risetup" | "rmdir" | "robocopy"
        | "route" | "rpcinfo" | "rpcping" | "rsh" | "runas" | "rundll32" | "rwinsta" | "sc"
        | "schtasks" | "scp" | "scwcmd" | "secedit" | "serverceipoptin" | "servermanagercmd"
        | "serverweroptin" | "setspn" | "setx" | "sfc" | "sftp" | "shadow" | "shift"
        | "showmount" | "shutdown" | "sort" | "ssh" | "ssh-add" | "ssh-agent" | "ssh-keygen"
        | "ssh-keyscan" | "start" | "storrept" | "subst" | "sxstrace" | "sysocmgr"
        | "systeminfo" | "takeown" | "tapicfg" | "taskkill" | "tasklist" | "tcmsetup"
        | "telnet" | "tftp" | "time" | "timeout" | "title" | "tlntadmn" | "tpmvscmgr"
        | "tracerpt" | "tracert" | "tree" | "tscon" | "tsdiscon" | "tsecimp" | "tskill"
        | "tsprof" | "type" | "typeperf" | "tzutil" | "uddiconfig" | "umount" | "unlodctr"
        | "ver" | "verifier" | "verify" | "vol" | "vssadmin" | "w32tm" | "waitfor" | "wbadmin"
        | "wdsutil" | "wecutil" | "wevtutil" | "where" | "whoami" | "winnt" | "winnt32"
        | "winpop" | "winrm" | "winrs" | "winsat" | "wlbs" | "wmic" | "wscript" | "wsl"
        | "xcopy"
    )
}
