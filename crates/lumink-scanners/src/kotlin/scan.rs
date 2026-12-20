use super::{Part, Scanner, Sink};
use crate::ascii;

/// Each bracket group saves just the local context of its parent. Only
/// primary constructors and jumps require deferred capture ends.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Group {
    #[default]
    Root,
    Block,
    Class,
    Enum,
    Primary,
    Parameters,
    Setter,
    Arguments,
    Regex,
    TypeArguments,
    Index,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Head {
    #[default]
    Plain,
    Class,
    Object,
    Alias,
    AliasBody,
    Function,
    Binding,
    Member,
    Reference,
    Type,
    Typed,
    Primary,
    ExplicitPrimary,
    Parameters,
    Setter,
    GenericCall,
    Regex,
}

#[derive(Default)]
pub(super) struct Context {
    pub group: Group,
    pub head: Head,
    pub body: Option<Group>,
    pub jump: bool,
}

impl Context {
    fn end_jump(&mut self, sink: &mut impl Sink<Part>, at: usize) {
        if std::mem::take(&mut self.jump) {
            sink.close(at);
        }
    }

    fn enter(&mut self, parents: &mut Vec<Self>, group: Group) {
        let mut child = Self {
            group,
            ..Self::default()
        };
        if group == Group::TypeArguments {
            child.head = Head::Type;
        } else {
            self.head = Head::Plain;
        }
        parents.push(std::mem::replace(self, child));
    }
}

impl<S: Sink<Part>> Scanner<'_, S> {
    /// Stop just before the matching interpolation brace, or consume to EOF
    /// for the outermost invocation. Ordinary nesting never recurses.
    pub(super) fn code(&mut self, depth: usize) -> usize {
        let bytes = self.bytes;
        let mut current = Context::default();
        let mut parents = Vec::new();
        let mut braces = 0usize;
        let mut last = self.pos;
        while let Some(&byte) = bytes.get(self.pos) {
            let start = self.pos;
            let tail = &bytes[start..];
            if current.jump
                && (matches!(byte, b'\n' | b'\r' | b';' | b',' | b')' | b']' | b'}')
                    || tail.starts_with(b"//"))
            {
                current.end_jump(self.sink, last);
            }
            match byte {
                b' ' | b'\t' => {
                    self.pos += ascii::skip_spaces(tail);
                    continue;
                }
                b'\n' | b'\r' => {
                    self.pos += 1;
                    if !matches!(current.head, Head::Member | Head::Function | Head::Type) {
                        current.head = Head::Plain;
                    }
                    continue;
                }
                b'#' if start == 0 && tail.starts_with(b"#!") => self.line_comment(),
                b'/' if tail.starts_with(b"//") => self.line_comment(),
                b'/' if tail.starts_with(b"/*") => self.block_comment(),
                b'@' => self.annotation(),
                b'"' | b'$' => self.string(depth, current.group == Group::Regex),
                b'\'' => self.character(),
                b'0'..=b'9' => self.number(),
                b'.' if tail.get(1).is_some_and(u8::is_ascii_digit) => self.number(),
                b'(' | b'[' | b'{' => {
                    let group = match byte {
                        b'{' => {
                            braces += 1;
                            current.body.take().unwrap_or(Group::Block)
                        }
                        b'[' => Group::Index,
                        _ => match current.head {
                            Head::Primary => {
                                self.sink.open(Part::Constructor, start);
                                Group::Primary
                            }
                            Head::ExplicitPrimary => Group::Primary,
                            Head::Parameters | Head::Function => Group::Parameters,
                            Head::Setter => Group::Setter,
                            Head::Regex => Group::Regex,
                            _ => Group::Arguments,
                        },
                    };
                    current.enter(&mut parents, group);
                    self.consume(Part::Bracket, 1);
                }
                b'}' if depth > 0 && braces == 0 => break,
                b')' | b']' | b'}' => {
                    if byte == b'}' {
                        braces = braces.saturating_sub(1);
                    }
                    self.consume(Part::Bracket, 1);
                    if let Some(parent) = parents.pop() {
                        if current.group == Group::Primary {
                            self.sink.close(self.pos);
                        }
                        current = parent;
                    }
                }
                b'<' if matches!(
                    current.head,
                    Head::Typed
                        | Head::Function
                        | Head::Primary
                        | Head::GenericCall
                        | Head::AliasBody
                ) =>
                {
                    current.enter(&mut parents, Group::TypeArguments);
                    self.consume(Part::Symbol, 1);
                }
                b'>' if current.group == Group::TypeArguments => {
                    current.end_jump(self.sink, last);
                    current = parents.pop().unwrap();
                    self.consume(Part::Symbol, 1);
                }
                b';' => {
                    if current.group == Group::Enum {
                        current.group = Group::Class;
                    }
                    current.head = Head::Plain;
                    current.body = None;
                    self.pos += 1;
                }
                b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'`' => self.word(&mut current),
                _ if !byte.is_ascii() && self.is_name(start) => self.word(&mut current),
                _ => self.operator(&mut current),
            }
            last = self.pos;
        }

        // Recover all deferred ranges, including truncated constructors.
        loop {
            current.end_jump(self.sink, last);
            if current.group == Group::Primary {
                self.sink.close(last);
            }
            let Some(parent) = parents.pop() else { break };
            current = parent;
        }
        last
    }

    fn consume(&mut self, part: Part, count: usize) {
        self.sink.token(part, self.pos..self.pos + count);
        self.pos += count;
    }

    fn operator(&mut self, context: &mut Context) {
        let before = std::mem::take(&mut context.head);
        let (part, len) = match &self.bytes[self.pos..] {
            [b':', b':', ..] => {
                context.head = Head::Reference;
                (Part::Delimiter, 2)
            }
            [b':', ..] => {
                context.head = Head::Type;
                (Part::Delimiter, 1)
            }
            [b',', ..] => {
                if context.group == Group::TypeArguments || context.body.is_some() {
                    context.head = Head::Type;
                }
                (Part::Delimiter, 1)
            }
            [b'.', b'.', b'<', ..] => (Part::Range, 3),
            [b'.', b'.', ..] => (Part::Range, 2),
            [b'.', ..] | [b'?', b'.', ..] => {
                context.head = match before {
                    Head::Function => Head::Function,
                    Head::Typed => Head::Type,
                    _ => Head::Member,
                };
                if self.bytes[self.pos] == b'?' {
                    (Part::Symbol, 2)
                } else {
                    (Part::Delimiter, 1)
                }
            }
            [b'?', b':', ..] | [b'!', b'!', ..] => (Part::Symbol, 2),
            [b'-', b'>', ..] => (Part::Arrow, 2),
            [b'=' | b'!', b'=', b'=', ..] => (Part::Compare, 3),
            [b'=' | b'!' | b'>' | b'<', b'=', ..] => (Part::Compare, 2),
            [b'>' | b'<', ..] => (Part::Compare, 1),
            [b'=', ..] => {
                if before == Head::AliasBody {
                    context.head = Head::Type;
                }
                (Part::Assign, 1)
            }
            [b'+' | b'-' | b'*' | b'/' | b'%', b'=', ..] => (Part::Compound, 2),
            [b'+', b'+', ..] | [b'-', b'-', ..] => (Part::Increment, 2),
            [b'+' | b'-' | b'*' | b'/' | b'%', ..] => (Part::Arithmetic, 1),
            [b'&', b'&', ..] | [b'|', b'|', ..] => (Part::Logic, 2),
            [b'!', ..] => (Part::Logic, 1),
            _ => {
                self.pos = ascii::next_char(self.source, self.pos);
                return;
            }
        };
        self.consume(part, len);
    }
}
