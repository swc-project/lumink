//! A command starts a pipeline element, not every bare word. Braces may
//! contain code, a closure signature, or key/value entries. Keep this local
//! to each group so a nested pipeline can't change the surrounding command.

use swc_next_simd::memchr::AsciiByteSet;

use super::{Declaration, Group, Op, Part, Sink, words};
use crate::ascii;

mod values;

const MAX_DEPTH: usize = 32;
const BREAKS: AsciiByteSet = AsciiByteSet::new(b" \t\r\n;,|()[]{}");

fn word(source: &str) -> &str {
    &source[..BREAKS.find(source.as_bytes()).unwrap_or(source.len())]
}

fn name_len(source: &str) -> usize {
    let bytes = source.as_bytes();
    let mut end = ascii::word_len(bytes);
    while bytes.get(end).is_some_and(|b| *b == b'-' || !b.is_ascii()) {
        end += 1;
        while bytes.get(end).is_some_and(|b| !b.is_ascii()) {
            end += 1;
        }
        end += ascii::word_len(&bytes[end..]);
    }
    end
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Position {
    Head,
    Expression,
    Argument,
    Predicate,
    Record,
    List,
}

pub(super) fn document(source: &str, sink: &mut impl Sink<Part>) {
    let at = if source.starts_with('\u{feff}') { 3 } else { 0 };
    let mut scanner = Scanner {
        source,
        at,
        depth: 0,
        sink,
    };
    if scanner.rest().starts_with("#!") {
        let len = ascii::line_end(scanner.rest().as_bytes());
        scanner.take(Part::Shebang, len);
    }
    scanner.code(None);
}

struct Scanner<'a, S> {
    source: &'a str,
    at: usize,
    depth: usize,
    sink: &'a mut S,
}

impl<'a, S: Sink<Part>> Scanner<'a, S> {
    fn rest(&self) -> &'a str {
        &self.source[self.at..]
    }

    fn byte(&self) -> Option<u8> {
        self.source.as_bytes().get(self.at).copied()
    }

    fn spaces(&mut self) {
        self.at += ascii::skip_spaces(self.rest().as_bytes());
    }

    fn take(&mut self, part: Part, len: usize) {
        self.sink.token(part, self.at..self.at + len);
        self.at += len;
    }

    fn eat(&mut self, byte: u8, part: Part) -> bool {
        if self.byte() == Some(byte) {
            self.take(part, 1);
            return true;
        }
        false
    }

    fn open(&mut self, part: Part) {
        self.sink.open(part, self.at);
    }

    fn close(&mut self) {
        self.sink.close(self.at);
    }

    fn code(&mut self, parent: Option<Group>) {
        use Position::*;
        let initial = if parent == Some(Group::Table) {
            List
        } else {
            Head
        };
        let mut position = initial;
        loop {
            self.spaces();
            let byte = self.byte();
            let boundary = matches!(
                byte,
                None | Some(b'|' | b';' | b'\r' | b'\n' | b')' | b']' | b'}')
            );
            if boundary && matches!(position, Argument | Predicate) {
                self.close();
            }
            let Some(first) = byte else { break };
            if boundary {
                position = initial;
                match first {
                    b'|' => self.take(Part::Operator(Op::Pipe), 1),
                    b';' => self.take(Part::Punctuation, 1),
                    b'\r' | b'\n' => self.at += 1,
                    _ if parent.is_some() => break,
                    _ => self.take(Part::Bracket, 1),
                }
                continue;
            }
            match first {
                b'#' => self.comment(false),
                b',' if position == List => self.take(Part::Separator, 1),
                b',' => self.at += 1,
                _ if parent == Some(Group::Block)
                    && matches!(position, Head | Record)
                    && self.record_entry() =>
                {
                    position = Record
                }
                _ if self.value() => {
                    if position == Head {
                        position = Expression;
                    }
                }
                b'@' if position == Head => {
                    self.open(Part::Attribute);
                    self.take(Part::At, 1);
                    self.take(Part::Decorator, name_len(self.rest()));
                    position = Argument;
                }
                b'^' | b'%' if position == Head => {
                    self.open(Part::Command);
                    self.take(Part::Operator(Op::External), 1);
                    if !self.value() {
                        self.take(Part::External, word(self.rest()).len());
                    }
                    position = Argument;
                }
                b'-' if matches!(position, Argument | Predicate) && self.flag(false) => {}
                _ => position = self.bare(position),
            }
        }
    }

    fn comment(&mut self, parameter: bool) {
        let len = ascii::line_end(self.rest().as_bytes());
        let next = self.rest()[len..].trim_start_matches([' ', '\t', '\r', '\n']);
        self.take(Part::Comment, len);
        if parameter || next.starts_with("def ") || next.starts_with("export def ") {
            self.sink.token(Part::Doc, self.at - len..self.at);
        }
    }

    fn bare(&mut self, position: Position) -> Position {
        use Position::*;
        let text = word(self.rest());
        debug_assert!(!text.is_empty());
        let len = text.len();
        if position == Head {
            let (prefix, keyword) = if text == "export" {
                let next = self.rest()[len..].trim_start_matches([' ', '\t']);
                (self.rest().len() - next.len(), word(next))
            } else {
                (0, text)
            };
            if let Some(decl) = Declaration::of(keyword) {
                return self.declaration(prefix, keyword.len(), decl);
            }
            match text {
                "for" => self.for_loop(),
                "if" | "match" | "else" => self.take(Part::Conditional, len),
                "loop" | "while" | "return" | "break" | "continue" => self.take(Part::Repeat, len),
                "try" | "catch" | "finally" => self.take(Part::Exception, len),
                "not" => self.take(Part::Operator(Op::Logical), len),
                _ => return self.command(text),
            }
            return Expression;
        }
        if matches!(position, Expression | Predicate)
            && matches!(text, "else" | "if" | "catch" | "finally")
        {
            let part = if matches!(text, "else" | "if") {
                Part::Conditional
            } else {
                Part::Exception
            };
            self.take(part, len);
        } else if let Some(op) = words::operator(text)
            && (matches!(position, Expression | Predicate) || matches!(op, Op::Redirect))
        {
            if matches!(op, Op::Redirect) && self.rest()[len..].starts_with('|') {
                self.take(Part::Operator(op), len + 1);
                if matches!(position, Argument | Predicate) {
                    self.close();
                }
                return Head;
            }
            self.take(Part::Operator(op), len);
            if position == Expression && matches!(op, Op::Assignment | Op::Arrow) {
                return Head;
            }
        } else if position == Predicate {
            self.take(Part::Predicate, len);
        } else {
            self.take(Part::Bare, len);
            if position == Argument {
                self.sink.token(Part::Argument, self.at - len..self.at);
            }
        }
        position
    }

    fn command(&mut self, head: &str) -> Position {
        self.open(Part::Command);
        let Some(kind) = words::builtin(head) else {
            self.take(Part::UserCommand, head.len());
            return Position::Argument;
        };
        let predicate = matches!(head, "where" | "all" | "any");
        self.open(Part::BuiltinName);
        if !predicate && !matches!(kind, Part::Head) {
            self.sink.token(Part::Head, self.at..self.at + head.len());
        }
        self.take(kind, head.len());
        let spaces = ascii::skip_spaces(self.rest().as_bytes());
        let next = word(&self.rest()[spaces..]);
        if words::subcommand(head, next) {
            self.at += spaces;
            self.sink
                .token(Part::Content, self.at..self.at + next.len());
            self.take(Part::Argument, next.len());
        }
        self.close();
        if predicate {
            Position::Predicate
        } else {
            Position::Argument
        }
    }

    fn for_loop(&mut self) {
        self.open(Part::Loop);
        self.take(Part::For, 3);
        self.spaces();
        self.take(Part::BindingName, name_len(self.rest()));
        self.spaces();
        if word(self.rest()) == "in" {
            self.take(Part::For, 2);
            self.spaces();
            self.operand();
            self.spaces();
            if self.byte() == Some(b'{') {
                self.group(Group::Block);
            }
        }
        self.close();
    }

    fn declaration(&mut self, prefix: usize, len: usize, decl: Declaration) -> Position {
        use Declaration::*;
        if matches!(decl, Module) {
            self.open(Part::Module);
        }
        self.open(Part::Declaration(decl));
        if prefix != 0 {
            self.take(Part::Modifier, 6);
            self.at += prefix - 6;
        }
        self.take(Part::DeclarationWord(decl), len);
        self.close();
        self.spaces();
        while self.rest().starts_with('-') {
            if S::SCOPES && matches!(decl, Definition | Extern) && self.rest().starts_with("--") {
                let len = name_len(&self.rest()[2..]);
                if len == 0 {
                    break;
                }
                self.take(Part::DefinitionModifier, 2 + len);
            } else if !self.flag(false) {
                break;
            }
            self.spaces();
        }
        match decl {
            Binding => {
                if self.byte() == Some(b'$') {
                    self.variable();
                } else {
                    self.take(Part::BindingName, name_len(self.rest()));
                }
                self.spaces();
                if self.eat(b':', Part::BindingColon) {
                    self.type_name();
                }
            }
            Definition | Extern | Alias => {
                if let Some(len) = values::quoted_len(self.rest()) {
                    self.take(Part::QuotedName, len);
                } else {
                    self.take(Part::Function, name_len(self.rest()));
                }
                self.spaces();
                if self.byte() == Some(b'[') {
                    self.group(Group::Parameters);
                    self.spaces();
                }
                if self.eat(b':', Part::Punctuation) {
                    self.type_name();
                    self.spaces();
                }
                if self.rest().starts_with("->") {
                    self.take(Part::Operator(Op::ReturnType), 2);
                    self.type_name();
                    self.spaces();
                }
                if self.byte() == Some(b'{') {
                    self.group(Group::Body);
                }
            }
            Type => self.take(Part::TypeName, name_len(self.rest())),
            Module => {
                let len = name_len(self.rest());
                self.sink.token(Part::Head, self.at..self.at + len);
                self.take(Part::Namespace, len);
                self.spaces();
                if self.byte() == Some(b'{') {
                    self.group(Group::ModuleBody);
                }
                self.close();
            }
            Import => {
                let path = word(self.rest());
                self.sink
                    .token(Part::ImportPath, self.at..self.at + path.len());
                let slash = path.rfind('/').map_or(0, |index| index + 1);
                self.at += slash;
                self.take(Part::Namespace, path.len() - slash);
                self.spaces();
                self.take(Part::ImportName, word(self.rest()).len());
            }
        }
        self.spaces();
        if self.eat(b'=', Part::Operator(Op::Assignment)) {
            if matches!(decl, Type) {
                self.type_name();
            } else {
                return Position::Head;
            }
        }
        Position::Expression
    }

    fn group(&mut self, group: Group) {
        use Group::*;
        // At the limit keep scanning flat, consuming the opener exactly once.
        if self.depth >= MAX_DEPTH {
            self.take(Part::Bracket, 1);
            return;
        }
        self.depth += 1;
        self.open(Part::Group(group));
        if group == Binary {
            self.number(2, 0);
        } else if group == Closure {
            self.spaces();
        }
        if group == Interpolation {
            self.sink.token(Part::Begin(group), self.at..self.at + 1);
            self.take(Part::Bracket, 1);
        } else {
            self.take(Part::Begin(group), 1);
        }
        let end = match group {
            Closure | Parameters => {
                self.parameters();
                if group == Closure { b'|' } else { b']' }
            }
            Binary => {
                self.binary();
                b']'
            }
            Block | Body | ModuleBody => {
                if group == Block && self.rest().trim_start_matches([' ', '\t']).starts_with('|') {
                    self.group(Closure);
                }
                self.code(Some(group));
                b'}'
            }
            Parens | Interpolation | Table => {
                self.code(Some(group));
                if group == Table { b']' } else { b')' }
            }
            ListType | RecordType => unreachable!("type parsing includes the type constructor"),
        };
        if group == Interpolation && self.byte() == Some(end) {
            self.sink.token(Part::End(group), self.at..self.at + 1);
            self.take(Part::Bracket, 1);
        } else {
            self.eat(end, Part::End(group));
        }
        self.close();
        self.depth -= 1;
    }

    fn parameters(&mut self) {
        while let Some(first) = self.byte() {
            match first {
                b'|' | b')' | b']' | b'}' | b'{' => break,
                b',' | b'?' => self.take(Part::Punctuation, 1),
                b':' => {
                    self.take(Part::Punctuation, 1);
                    self.type_name();
                }
                b'=' => {
                    self.open(Part::DefaultValue);
                    self.parameter_equal(Op::Assignment);
                    self.spaces();
                    self.operand();
                    self.close();
                }
                b'@' => {
                    self.take(Part::Punctuation, 1);
                    if !self.value() {
                        self.take(Part::QuotedName, name_len(self.rest()));
                    }
                }
                b'#' => self.comment(true),
                b'-' if self.flag(true) => {}
                b'.' if self.rest().starts_with("...") => {
                    self.open(Part::Flag);
                    self.take(Part::Rest, 3);
                    self.take(Part::Argument, name_len(self.rest()));
                    self.close();
                }
                _ => {
                    let len = name_len(self.rest());
                    if len > 0 {
                        self.take(Part::Parameter, len);
                    } else {
                        self.at = ascii::next_char(self.source, self.at);
                    }
                }
            }
        }
    }

    // Zed matches '=' as an operator before the parameter-specific punctuation.
    fn parameter_equal(&mut self, op: Op) {
        self.sink.token(Part::Operator(op), self.at..self.at + 1);
        self.take(Part::Punctuation, 1);
    }

    fn flag(&mut self, signature: bool) -> bool {
        let Some(rest) = self.rest().strip_prefix('-') else {
            return false;
        };
        let prefix = if rest.starts_with('-') { 2 } else { 1 };
        let len = name_len(&self.rest()[prefix..]);
        if len == 0 {
            return false;
        }
        self.open(Part::Flag);
        self.take(Part::FlagPrefix, prefix);
        self.take(Part::FlagName, len);
        if signature && self.rest().starts_with("(-") {
            self.take(Part::Bracket, 1);
            self.take(Part::Delimiter, 1);
            self.take(Part::FlagName, name_len(self.rest()));
            self.eat(b')', Part::Bracket);
        } else if signature {
            // A spaced alias has its own scope. The parentheses belong to the list.
            self.close();
            self.spaces();
            if self.rest().starts_with("(-") {
                self.take(Part::Bracket, 1);
                self.open(Part::Flag);
                self.take(Part::FlagPrefix, 1);
                self.take(Part::FlagName, name_len(self.rest()));
                self.close();
                self.eat(b')', Part::Bracket);
            }
            return true;
        } else if self.byte() == Some(b'=') {
            self.parameter_equal(Op::FlagValue);
        }
        self.close();
        true
    }

    fn type_name(&mut self) {
        self.spaces();
        let len = name_len(self.rest());
        let name = &self.rest()[..len];
        if self.depth == MAX_DEPTH || !self.rest()[len..].starts_with('<') {
            self.take(Part::Type, len);
            return;
        }
        let kind = if name == "list" {
            Group::ListType
        } else {
            Group::RecordType
        };
        self.depth += 1;
        self.open(Part::Group(kind));
        self.take(Part::Generic, len);
        self.take(Part::Begin(kind), 1);
        loop {
            self.spaces();
            let size = name_len(self.rest());
            if size == 0 {
                break;
            }
            if self.rest()[size..].starts_with(':') {
                self.take(Part::Parameter, size);
                self.take(Part::Punctuation, 1);
            }
            self.type_name();
            self.spaces();
            if !self.eat(b',', Part::Punctuation) {
                break;
            }
        }
        self.eat(b'>', Part::End(kind));
        self.close();
        self.depth -= 1;
    }
}

impl Declaration {
    fn of(text: &str) -> Option<Self> {
        Some(match text {
            "let" | "mut" | "const" => Self::Binding,
            "def" => Self::Definition,
            "extern" => Self::Extern,
            "alias" => Self::Alias,
            "type" => Self::Type,
            "use" => Self::Import,
            "module" => Self::Module,
            _ => return None,
        })
    }
}
