use super::{
    Part, Scanner, Sink,
    scan::{Context, Group, Head},
};
use crate::{ascii, code};

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn is_name(&self, at: usize) -> bool {
        match self.bytes.get(at) {
            Some(b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'`') => true,
            Some(0x80..) => unicode_ident::is_xid_start(self.source[at..].chars().next().unwrap()),
            _ => false,
        }
    }

    pub(super) fn name_end(&self, start: usize) -> usize {
        if self.bytes[start] != b'`' {
            return code::ident_end(self.source, start, b"");
        }
        let at = start + 1;
        let Some(n) = memchr::memchr3(b'`', b'\r', b'\n', &self.bytes[at..]) else {
            return self.bytes.len();
        };
        at + n + usize::from(self.bytes[at + n] == b'`')
    }

    pub(super) fn word(&mut self, context: &mut Context) {
        let start = self.pos;
        self.pos = self.name_end(start);
        let name = &self.source[start..self.pos];
        let next = self.pos + ascii::skip_spaces(&self.bytes[self.pos..]);
        let tail = &self.bytes[next..];
        let before = std::mem::take(&mut context.head);
        let range = start..self.pos;

        // A quoted name includes its backticks, so it never matches a keyword.
        match before {
            Head::Function if name != "interface" => {
                if matches!(tail.first(), Some(b'.' | b'<' | b'?')) {
                    self.type_name(start, Part::Receiver);
                    context.head = Head::Function;
                } else {
                    self.sink.token(Part::Identifier, range.clone());
                    self.sink.token(Part::Function, range);
                    context.head = Head::Parameters;
                }
                return;
            }
            Head::Class | Head::Object => {
                let class = before == Head::Class;
                self.type_name(
                    start,
                    if class {
                        Part::ClassName
                    } else {
                        Part::ObjectName
                    },
                );
                if class {
                    context.head = Head::Primary;
                }
                return;
            }
            Head::Alias => {
                self.type_name(start, Part::TypeName);
                context.head = Head::AliasBody;
                return;
            }
            Head::Type if !matches!(name, "in" | "out" | "reified" | "suspend") => {
                self.type_name(start, Part::TypeName);
                if tail.starts_with(b"(") && context.body.is_some() {
                    self.sink.token(Part::Constructor, range);
                }
                context.head = Head::Typed;
                return;
            }
            Head::Reference => {
                if name == "class" {
                    self.sink.token(Part::Class, range);
                } else {
                    self.sink.token(Part::Identifier, range.clone());
                    self.sink.token(Part::Reference, range);
                }
                return;
            }
            Head::Member | Head::Binding => {
                self.identifier(context, start, before, tail);
                return;
            }
            Head::Primary => {
                let paren = match name {
                    "constructor" => next,
                    "private" | "public" | "internal" | "protected"
                        if tail.starts_with(b"constructor") =>
                    {
                        let end = next + "constructor".len();
                        end + ascii::skip_spaces(&self.bytes[end..])
                    }
                    _ => self.bytes.len(),
                };
                if self.bytes.get(paren) == Some(&b'(') {
                    self.sink.open(Part::Constructor, start);
                    if name != "constructor" {
                        self.sink.token(Part::Modifier, range);
                    }
                    self.pos = paren;
                    context.head = Head::ExplicitPrimary;
                    return;
                }
            }
            _ => {}
        }

        let part = match name {
            "package" | "import" => return self.directive(start, name == "import"),
            "fun" => {
                context.body = None;
                context.head = Head::Function;
                Part::Fun
            }
            "class" | "interface" => {
                context.head = Head::Class;
                context.body.get_or_insert(Group::Class);
                Part::Class
            }
            "object" => {
                context.head = Head::Object;
                context.body = Some(Group::Class);
                Part::Object
            }
            "typealias" => {
                context.head = Head::Alias;
                Part::Alias
            }
            "val" | "var" => {
                context.body = None;
                context.head = Head::Binding;
                Part::Binding
            }
            "if" | "else" | "for" | "when" | "while" | "do" | "try" => Part::Control,
            "catch" | "finally" => Part::Catch,
            "return" | "continue" | "break" | "throw" => {
                if !context.jump {
                    self.sink.open(Part::Jump, start);
                    context.jump = true;
                }
                let part = if name == "throw" {
                    Part::Control
                } else {
                    Part::JumpKeyword
                };
                self.sink.token(part, range);
                if let Some(label) = self.label() {
                    self.sink.token(Part::Label, label..self.pos);
                }
                return;
            }
            "this" | "super" => {
                let label = self.label();
                self.sink.token(Part::SelfRef, start..self.pos);
                if let Some(label) = label {
                    self.sink.token(Part::Type, label..self.pos);
                }
                return;
            }
            "true" | "false" => Part::Boolean,
            "null" => Part::Null,
            "as" | "is" => {
                if name == "as" && self.bytes.get(self.pos) == Some(&b'?') {
                    self.pos += 1;
                }
                context.head = Head::Type;
                Part::WordOperator
            }
            "in" if context.group != Group::TypeArguments => Part::WordOperator,
            "constructor" if context.group == Group::Class => {
                context.head = Head::Parameters;
                Part::Constructor
            }
            "init" if tail.starts_with(b"{") => Part::Initializer,
            "get" | "set"
                if matches!(context.group, Group::Class | Group::Root) && accessor(tail) =>
            {
                context.head = if name == "set" {
                    Head::Setter
                } else {
                    Head::Parameters
                };
                Part::Accessor
            }
            _ if self.bytes.get(self.pos) == Some(&b'@') => {
                self.pos += 1;
                Part::Label
            }
            _ if modifier(name) && self.is_name(next) => {
                if name == "enum" {
                    context.body = Some(Group::Enum);
                }
                context.head = before;
                Part::Modifier
            }
            _ if tail.starts_with(b"::") => Part::Type,
            _ => return self.identifier(context, start, before, tail),
        };
        self.sink.token(part, start..self.pos);
    }

    fn identifier(&mut self, context: &mut Context, start: usize, before: Head, tail: &[u8]) {
        let range = start..self.pos;
        let name = &self.source[range.clone()];
        self.sink.token(Part::Identifier, range.clone());
        if name == "it" {
            self.sink.token(Part::Implicit, range.clone());
        } else if name == "field" {
            self.sink.token(Part::Field, range.clone());
        }
        if before == Head::Member {
            self.sink.token(Part::Property, range.clone());
        } else if context.group == Group::Setter {
            self.sink.token(Part::Parameter, range);
            return;
        } else if before == Head::Binding || tail.starts_with(b":") {
            match context.group {
                Group::Primary | Group::Class => self.sink.token(Part::Property, range),
                Group::Parameters => self.sink.token(Part::Parameter, range),
                _ => {}
            }
            return;
        } else if context.group == Group::Enum {
            self.sink.token(Part::EnumEntry, range);
            return;
        } else if context.group == Group::Block && tail.starts_with(b"->") {
            self.sink.token(Part::Parameter, range);
            return;
        }
        let generic = tail.starts_with(b"<") && generic_call(tail);
        if generic || matches!(tail.first(), Some(b'(' | b'{')) {
            self.sink.token(Part::Call, range.clone());
            if before != Head::Member && builtin_function(name) {
                self.sink.token(Part::BuiltinCall, range);
            }
            if generic {
                context.head = Head::GenericCall;
            } else if name == "Regex"
                || (name == "fromLiteral" && self.source[..start].ends_with("Regex."))
            {
                context.head = Head::Regex;
            }
        }
    }

    fn type_name(&mut self, start: usize, part: Part) {
        let range = start..self.pos;
        self.sink.token(Part::Type, range.clone());
        if builtin_type(&self.source[range.clone()]) {
            self.sink.token(Part::BuiltinType, range.clone());
        }
        self.sink.token(part, range);
    }

    fn label(&mut self) -> Option<usize> {
        if self.bytes.get(self.pos) == Some(&b'@') && self.is_name(self.pos + 1) {
            let label = self.pos + 1;
            self.pos = self.name_end(label);
            Some(label)
        } else {
            None
        }
    }

    fn directive(&mut self, start: usize, import: bool) {
        if import {
            self.sink.open(Part::Import, start);
            self.sink.token(Part::Include, start..self.pos);
            self.sink.token(Part::ImportKeyword, start..self.pos);
        } else {
            self.sink.open(Part::Package, start);
            self.sink.token(Part::PackageKeyword, start..self.pos);
        }
        self.pos += ascii::skip_spaces(&self.bytes[self.pos..]);
        self.sink.open(Part::Path, self.pos);
        let mut alias = false;
        while let Some(&byte) = self.bytes.get(self.pos) {
            let at = self.pos;
            let part = match byte {
                b'.' => {
                    self.pos += 1;
                    if import {
                        continue;
                    }
                    Part::Delimiter
                }
                b'*' if import => {
                    self.pos += 1;
                    Part::Wildcard
                }
                b' ' | b'\t' => {
                    self.pos += ascii::skip_spaces(&self.bytes[at..]);
                    continue;
                }
                _ if self.is_name(at) => {
                    self.pos = self.name_end(at);
                    if alias {
                        Part::Type
                    } else if import && &self.source[at..self.pos] == "as" {
                        alias = true;
                        Part::WordOperator
                    } else {
                        Part::Identifier
                    }
                }
                _ => break,
            };
            self.sink.token(part, at..self.pos);
        }
        self.sink.close(self.pos);
        self.pos += usize::from(self.bytes.get(self.pos) == Some(&b';'));
        self.sink.close(self.pos);
    }

    pub(super) fn annotation(&mut self) {
        let at = self.pos;
        self.pos += 1;
        let mut start = at;
        if self.is_name(self.pos) {
            let end = self.name_end(self.pos);
            if self.bytes.get(end) == Some(&b':') {
                self.sink.token(Part::Site, at..end);
                self.sink.token(Part::Attribute, at..at + 1);
                if &self.source[at + 1..end] == "file" {
                    self.sink.token(Part::Attribute, at + 1..end);
                    self.sink.token(Part::Attribute, end..end + 1);
                } else {
                    self.sink.token(Part::Attribute, at + 1..end + 1);
                }
                self.sink.token(Part::Delimiter, end..end + 1);
                self.pos = end + 1 + ascii::skip_spaces(&self.bytes[end + 1..]);
                start = self.pos;
            }
        }

        self.sink.open(Part::Annotation, start);
        if start == at {
            self.sink.token(Part::Attribute, at..at + 1);
        }
        while self.is_name(self.pos) {
            let name = self.pos;
            self.pos = self.name_end(name);
            self.sink.token(Part::Type, name..self.pos);
            if self.bytes.get(self.pos) == Some(&b'(') {
                self.sink.token(Part::Constructor, name..self.pos);
            }
            self.sink.token(Part::Attribute, name..self.pos);
            if self.bytes.get(self.pos) != Some(&b'.') {
                break;
            }
            self.sink.token(Part::Delimiter, self.pos..self.pos + 1);
            self.pos += 1;
        }
        self.sink.close(self.pos);
    }
}

fn accessor(tail: &[u8]) -> bool {
    if !tail.starts_with(b"(") {
        return false;
    }
    let Some(end) = memchr::memchr(b')', &tail[..tail.len().min(96)]) else {
        return false;
    };
    let rest = &tail[end + 1..];
    matches!(rest.get(ascii::skip_spaces(rest)), Some(b'{' | b'=' | b':'))
}

// Limit speculative work on chains like a < b < c. Confirmed type lists
// are scanned normally, with an explicit group for each nested argument.
fn generic_call(tail: &[u8]) -> bool {
    let mut depth = 0;
    for (index, byte) in tail.iter().take(128).enumerate() {
        match byte {
            b'<' => depth += 1,
            b'>' => {
                depth -= 1;
                if depth == 0 {
                    let rest = &tail[index + 1..];
                    return matches!(rest.get(ascii::skip_spaces(rest)), Some(b'(' | b'{'));
                }
            }
            b'\n' | b'\r' | b';' | b'=' | b'{' | b'}' => break,
            _ => {}
        }
    }
    false
}

fn modifier(name: &str) -> bool {
    matches!(
        name,
        "abstract"
            | "actual"
            | "annotation"
            | "by"
            | "companion"
            | "const"
            | "crossinline"
            | "data"
            | "enum"
            | "expect"
            | "external"
            | "final"
            | "in"
            | "infix"
            | "inline"
            | "inner"
            | "internal"
            | "lateinit"
            | "noinline"
            | "open"
            | "operator"
            | "out"
            | "override"
            | "private"
            | "protected"
            | "public"
            | "reified"
            | "sealed"
            | "suspend"
            | "tailrec"
            | "value"
            | "vararg"
            | "where"
    )
}

// Keep the built-in sets in sync with the two predicates in Zed's query.
fn builtin_type(name: &str) -> bool {
    matches!(
        name,
        "Byte"
            | "Short"
            | "Int"
            | "Long"
            | "UByte"
            | "UShort"
            | "UInt"
            | "ULong"
            | "Float"
            | "Double"
            | "Boolean"
            | "Char"
            | "String"
            | "Array"
            | "ByteArray"
            | "ShortArray"
            | "IntArray"
            | "LongArray"
            | "UByteArray"
            | "UShortArray"
            | "UIntArray"
            | "ULongArray"
            | "FloatArray"
            | "DoubleArray"
            | "BooleanArray"
            | "CharArray"
            | "Map"
            | "Set"
            | "List"
            | "EmptyMap"
            | "EmptySet"
            | "EmptyList"
            | "MutableMap"
            | "MutableSet"
            | "MutableList"
    )
}

fn builtin_function(name: &str) -> bool {
    matches!(
        name,
        "arrayOf"
            | "arrayOfNulls"
            | "byteArrayOf"
            | "shortArrayOf"
            | "intArrayOf"
            | "longArrayOf"
            | "ubyteArrayOf"
            | "ushortArrayOf"
            | "uintArrayOf"
            | "ulongArrayOf"
            | "floatArrayOf"
            | "doubleArrayOf"
            | "booleanArrayOf"
            | "charArrayOf"
            | "emptyArray"
            | "mapOf"
            | "setOf"
            | "listOf"
            | "emptyMap"
            | "emptySet"
            | "emptyList"
            | "mutableMapOf"
            | "mutableSetOf"
            | "mutableListOf"
            | "print"
            | "println"
            | "error"
            | "TODO"
            | "run"
            | "runCatching"
            | "repeat"
            | "lazy"
            | "lazyOf"
            | "enumValues"
            | "enumValueOf"
            | "assert"
            | "check"
            | "checkNotNull"
            | "require"
            | "requireNotNull"
            | "with"
            | "suspend"
            | "synchronized"
    )
}
