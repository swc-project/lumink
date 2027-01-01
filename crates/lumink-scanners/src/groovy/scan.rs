use super::{Part, Region, Role as R, Scanner, Sink};
use crate::{ascii, code};

#[derive(Clone, Copy, Eq, PartialEq)]
enum Context {
    Statement,
    Operand,
    Value,
    Member,
}

impl Region {
    fn finished(self, byte: u8) -> bool {
        match byte {
            b'}' | b']' | b')' => self != Self::Script,
            b'\n' | b'\r' | b';' => matches!(self, Self::Initializer | Self::CaseValue),
            b':' => self == Self::CaseValue,
            b',' => self == Self::DefaultValue,
            _ => false,
        }
    }
}

impl<S: Sink<Part>> Scanner<'_, S> {
    /// Every nested region follows a consumed opener. At the depth limit
    /// leave its contents to the enclosing loop, including unfinished input.
    pub(super) fn region(&mut self, region: Region) {
        if self.depth == 48 {
            return;
        }
        self.depth += 1;
        let block = matches!(region, Region::Script | Region::Class | Region::Block);
        let mut context = if block {
            Context::Statement
        } else {
            Context::Operand
        };
        let mut ternary = false;
        while let Some(c) = self.byte() {
            if region.finished(c) {
                break;
            }
            let start = self.at;
            let rest = &self.bytes[start..];
            let operand = matches!(context, Context::Operand | Context::Statement);
            match c {
                b' ' | b'\t' => {
                    self.at = self.spaces(start);
                    continue;
                }
                b'\n' | b'\r' | b';' => {
                    if ternary {
                        self.close();
                        ternary = false;
                    }
                    self.at += 1;
                    context = if block {
                        Context::Statement
                    } else {
                        Context::Operand
                    };
                    continue;
                }
                b'/' if rest.starts_with(b"//") || rest.starts_with(b"/*") => {
                    self.comment();
                    continue;
                }
                b'#' if start == 0 && rest.starts_with(b"#!") => {
                    self.comment();
                    continue;
                }
                b'@' if self.ident_start(start + 1) => {
                    self.annotation();
                    continue;
                }
                b'\'' | b'"' => self.quoted(c),
                b'/' if operand && !rest.starts_with(b"/=") => self.slashy(false),
                b'$' if rest.starts_with(b"$/") => self.slashy(true),
                b'*' if rest.starts_with(b"*.") => {
                    self.token(R::Operator, start, start + 2);
                    self.take(R::SpreadStar, start + 1);
                    self.take(R::SpreadDot, start + 2);
                    context = Context::Member;
                    continue;
                }
                b'0'..=b'9' => self.number(start),
                b'.' | b'-' if operand && rest.get(1).is_some_and(u8::is_ascii_digit) => {
                    self.number(start + usize::from(c == b'-'));
                }
                b'(' => self.group(Region::Group, R::Bracket, b')', R::Bracket),
                b'[' => {
                    self.open(R::List);
                    self.group(Region::List, R::ListOpen, b']', R::ListClose);
                    self.close();
                }
                b'{' => {
                    self.take(R::Brace, start + 1);
                    self.closure_parameters();
                    self.region(Region::Block);
                    self.consume(b'}', R::Brace);
                }
                b')' | b']' | b'}' => self.take(R::Bracket, start + 1),
                b',' => {
                    if ternary {
                        self.close();
                        ternary = false;
                    }
                    let role = match region {
                        Region::List => R::ListComma,
                        Region::Call => R::CallComma,
                        _ => R::Comma,
                    };
                    self.take(role, start + 1);
                    context = Context::Operand;
                    continue;
                }
                _ if self.ident_start(start) => {
                    let end = self.word_end(start);
                    if block && context == Context::Statement && self.declaration(region, end) {
                        context = Context::Statement;
                    } else {
                        context = self.word(region, context, end, ternary);
                    }
                    continue;
                }
                _ if c.is_ascii() => {
                    let (mut role, len) = operator(rest);
                    match role {
                        R::Question if !ternary => {
                            self.open(R::Ternary);
                            ternary = true;
                        }
                        R::Colon => {
                            self.token(R::Separator, start, start + 1);
                            if !ternary {
                                self.at += 1;
                                context = Context::Operand;
                                continue;
                            }
                        }
                        R::Assignment if region == Region::Arguments => role = R::PlainAssignment,
                        R::Navigation
                            if start == 0
                                || self.bytes[start - 1].is_ascii_whitespace()
                                || rest.get(1).is_none_or(u8::is_ascii_whitespace) =>
                        {
                            role = R::Dot
                        }
                        _ => {}
                    }
                    self.take(role, start + len);
                    context = match role {
                        R::Dot | R::Navigation | R::SafeNavigation => Context::Member,
                        R::Increment if !operand => Context::Value,
                        _ => Context::Operand,
                    };
                    continue;
                }
                _ => self.at = ascii::next_char(self.source, start),
            }
            context = Context::Value;
        }
        if ternary {
            self.close();
        }
        self.depth -= 1;
    }

    pub(super) fn consume(&mut self, byte: u8, role: R) {
        if self.byte() == Some(byte) {
            self.take(role, self.at + 1);
        }
    }

    fn group(&mut self, region: Region, open: R, end: u8, close: R) {
        self.take(open, self.at + 1);
        self.region(region);
        self.consume(end, close);
    }

    pub(super) fn ident_start(&self, at: usize) -> bool {
        match self.bytes.get(at) {
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$') => true,
            Some(128..) => self.source[at..]
                .chars()
                .next()
                .is_some_and(unicode_ident::is_xid_start),
            _ => false,
        }
    }

    fn number(&mut self, digits: usize) {
        let mut end = code::number_end(self.bytes, digits, true);
        if matches!(
            self.bytes.get(end),
            Some(b'i' | b'I' | b'l' | b'L' | b'f' | b'F' | b'd' | b'D' | b'g' | b'G')
        ) {
            end += 1;
        }
        self.take(R::Number, end);
    }

    fn comment(&mut self) {
        let start = self.at;
        let bytes = &self.bytes[start..];
        let block = bytes[1] == b'*';
        let (role, end) = if block {
            let doc = bytes.starts_with(b"/**") && !bytes.starts_with(b"/**/");
            (
                if doc { R::DocComment } else { R::BlockComment },
                code::block_comment_end(self.bytes, start, false),
            )
        } else {
            (
                if bytes[0] == b'#' {
                    R::Shebang
                } else {
                    R::LineComment
                },
                start + ascii::line_end(bytes),
            )
        };
        self.token(role, start, end);
        self.token(R::CommentMark, start, start + 2);
        if block && end >= start + 4 && self.bytes[end - 2..end] == *b"*/" {
            self.token(R::CommentMark, end - 2, end);
        }
        self.at = end;
    }

    fn annotation(&mut self) {
        let start = self.at;
        let mut end = self.word_end(start + 1);
        while self.bytes.get(end) == Some(&b'.') && self.ident_start(end + 1) {
            end = self.word_end(end + 1);
        }
        let args = self.bytes.get(end) == Some(&b'(');
        self.open(R::Annotation);
        if args {
            self.open(R::AnnotationArguments);
        }
        self.token(R::AnnotationHead, start, end);
        self.at += 1;
        self.name(R::AnnotationName, end);
        if args {
            self.group(
                Region::Arguments,
                R::AnnotationOpen,
                b')',
                R::AnnotationClose,
            );
            self.close();
        }
        self.close();
    }

    // The Zed query captures identifiers first, then more specific roles
    // over the same range (including a second variable for named arguments).
    pub(super) fn name(&mut self, role: R, end: usize) {
        self.token(R::Identifier, self.at, end);
        self.take(role, end);
    }

    fn word(&mut self, region: Region, context: Context, end: usize, ternary: bool) -> Context {
        let start = self.at;
        let word = &self.source[start..end];
        let next = self.spaces(end);
        let after = self.bytes.get(next).copied();
        if after == Some(b':')
            && !ternary
            && region != Region::CaseValue
            && (word != "default" || matches!(region, Region::List | Region::Call))
            && !self.bytes[next..].starts_with(b"::")
        {
            self.token(R::Binding, start, end);
            self.name(R::Key, end);
            self.at = next;
            self.take(R::KeyColon, next + 1);
            return Context::Operand;
        }
        if region == Region::Arguments && after == Some(b'=') {
            self.name(R::Key, end);
            return Context::Value;
        }
        if context != Context::Member {
            match word {
                "package" | "import" if region == Region::Script => {
                    self.path(word == "import", end);
                    return Context::Statement;
                }
                "assert" => {
                    self.open(R::Assertion);
                    self.take(R::Assert, end);
                    self.region(Region::Initializer);
                    self.close();
                    return Context::Value;
                }
                "case" => {
                    self.open(R::Case);
                    self.take(R::Control, end);
                    self.region(Region::CaseValue);
                    self.consume(b':', R::CaseEnd);
                    self.close();
                    return Context::Statement;
                }
                "pipeline" if after == Some(b'{') => {
                    // Zed captures the pipeline entry both in the keyword
                    // list and independently as the Jenkins DSL entry.
                    self.token(R::Keyword, start, end);
                    self.take(R::Keyword, end);
                    return Context::Operand;
                }
                _ => {}
            }
            if let Some(role) = keyword(word) {
                self.take(role, end);
                return match role {
                    R::This | R::Super | R::Boolean | R::Null => Context::Value,
                    _ => Context::Operand,
                };
            }
        }

        let support = match word {
            "println" | "printf" | "print" | "sprintf" => Some(R::Print),
            "fail" | "shouldFail" | "assertEquals" | "assertTrue" | "assertFalse"
            | "assertNull" | "assertNotNull" | "assertSame" | "assertNotSame" | "assertThat"
            | "assertArrayEquals" => Some(R::Test),
            _ => None,
        };
        if after == Some(b'(') && support.is_none() && !self.bytes[start].is_ascii_uppercase() {
            self.open(R::Call);
            self.name(R::CallName, end);
            self.at = next;
            self.group(Region::Call, R::CallOpen, b')', R::CallClose);
            self.close();
            return Context::Value;
        }

        self.take(R::Identifier, end);
        let command = after == Some(b'(')
            || (next > end
                && (matches!(after, Some(b'\'' | b'"' | b'{' | b'0'..=b'9'))
                    || self.ident_start(next) && !self.word_operator(next)));
        if command {
            self.token(R::Command, start, end);
        }
        if let Some(role) = support {
            self.token(role, start, end);
        } else if is_constant(word) {
            self.token(R::Constant, start, end);
        } else if self.bytes[start].is_ascii_uppercase() {
            self.token(R::Object, start, end);
        }
        Context::Value
    }

    fn word_operator(&self, start: usize) -> bool {
        matches!(self.bytes[start], b'a' | b'i')
            && matches!(
                &self.source[start..self.word_end(start)],
                "as" | "in" | "instanceof"
            )
    }
}

pub(super) fn is_constant(word: &str) -> bool {
    word.len() > 1
        && word.as_bytes()[0].is_ascii_uppercase()
        && word
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

pub(super) fn keyword(word: &str) -> Option<R> {
    Some(match word {
        "true" | "false" => R::Boolean,
        "null" => R::Null,
        "this" => R::This,
        "super" => R::Super,
        "def" | "var" => R::Def,
        "byte" | "int" | "char" | "short" | "long" | "boolean" | "float" | "double" | "void" => {
            R::Primitive
        }
        "private" | "protected" | "public" => R::Access,
        "static" => R::Static,
        "final" => R::Final,
        "abstract" | "synchronized" | "native" | "transient" | "volatile" | "strictfp" => {
            R::Modifier
        }
        "class" | "interface" | "enum" => R::ClassWord,
        "new" => R::New,
        "extends" => R::Extends,
        "implements" => R::Implements,
        "as" => R::Cast,
        "in" => R::In,
        "instanceof" => R::InstanceOf,
        "try" | "catch" | "finally" | "throw" => R::Exception,
        "throws" => R::Throws,
        "return" | "break" | "continue" | "default" | "do" | "while" | "for" | "switch" | "if"
        | "else" | "case" => R::Control,
        _ => return None,
    })
}

fn operator(bytes: &[u8]) -> (R, usize) {
    match bytes {
        [b'<', b'.', b'.', b'<', ..] => (R::Range, 4),
        [b'<', b'.', b'.', ..] | [b'.', b'.', b'<', ..] => (R::Range, 3),
        [b'.', b'.', ..] => (R::Range, 2),
        [b'=', b'=', b'~', ..] => (R::Match, 3),
        [b'=', b'~', ..] => (R::Find, 2),
        [b'<', b'=', b'>', ..] | [b'=' | b'!', b'=', b'=', ..] => (R::Comparison, 3),
        [b'=' | b'!' | b'<' | b'>', b'=', ..] => (R::Comparison, 2),
        [b'<', b'<', ..] => (R::Shift, 2),
        [b'>', b'>', b'>', ..] => (R::Operator, 3),
        [b'>', b'>', ..] => (R::Operator, 2),
        [b'<' | b'>', ..] => (R::Comparison, 1),
        [b'?', b':', ..] => (R::Elvis, 2),
        [b'?', b'.', ..] => (R::SafeNavigation, 2),
        [b'?', ..] => (R::Question, 1),
        [b':', ..] => (R::Colon, 1),
        [b'*', b':', ..] => (R::SpreadMap, 2),
        [b'.', b'&' | b'@', ..] => (R::Operator, 2),
        [b'.', ..] => (R::Navigation, 1),
        [b'&', b'&', ..] | [b'|', b'|', ..] => (R::Logic, 2),
        [b'!', ..] => (R::Logic, 1),
        [b'+', b'+', ..] | [b'-', b'-', ..] => (R::Increment, 2),
        [b'*', b'*', ..] => (R::Arithmetic, 2),
        [
            b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'^' | b'|',
            b'=',
            ..,
        ] => (R::Assignment, 2),
        [b'=', ..] => (R::Assignment, 1),
        [b'+' | b'-' | b'*' | b'/' | b'%', ..] => (R::Arithmetic, 1),
        [b'&' | b'^' | b'|', ..] => (R::Operator, 1),
        _ => (R::Ignored, 1),
    }
}
