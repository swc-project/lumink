use super::{CSharp, Name, Operator, Part, Sink, Word};
use crate::{ascii, code};

pub(super) fn scan(_: CSharp, text: &str, out: &mut impl Sink<Part>) {
    fragment(text, Region::Block, out);
}

pub(super) fn fragment(text: &str, region: Region<'_>, out: &mut impl Sink<Part>) {
    Scanner {
        text,
        bytes: text.as_bytes(),
        out,
    }
    .tokens(0, 0, 0, region);
}

pub(super) struct Scanner<'source, 'out, S> {
    pub(super) text: &'source str,
    pub(super) bytes: &'source [u8],
    pub(super) out: &'out mut S,
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Region<'s> {
    Block,
    SwitchArms,
    Type(Option<&'s str>),
    Enum,
    Accessors,
    Accessor(bool),
    Parameters,
    Arguments,
    Attribute,
    TypeParameters,
    TypeArguments,
    Array,
    Hole,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Next {
    Head,
    Switch,
    Value,
    Operand,
    Argument,
    Label,
    Member,
    Declare(Name),
    Declared,
    Import,
    ImportType,
    Namespace,
    Type,
    Typed,
    Parameters,
    TypeOperand,
}

/// The scanner suspends one small context at a delimiter. Nested calls in
/// parameter defaults and attributes leave the outer declaration intact.
struct Context<'s> {
    region: Region<'s>,
    next: Next,
    body: Option<Region<'s>>,
    binding: Option<Name>,
    generics: bool,
    bases: bool,
    query: bool,
    pattern: bool,
    expression_accessor: bool,
}

impl<'s> Context<'s> {
    fn new(region: Region<'s>) -> Self {
        Self {
            region,
            next: Next::Head,
            body: None,
            binding: None,
            generics: false,
            bases: false,
            query: false,
            pattern: region == Region::SwitchArms,
            expression_accessor: false,
        }
    }

    fn close(&self, out: &mut impl Sink<Part>, end: usize) {
        if self.expression_accessor {
            out.close(end);
        }
        if matches!(self.region, Region::Accessor(_)) {
            out.close(end);
        }
    }

    fn keyword(&mut self, word: Word, rest: &[u8]) -> Option<Part> {
        use Word::*;

        let mut role = Part::Word(word);
        let next = match word {
            _ if word.builtin() => Next::Typed,
            Namespace => Next::Namespace,
            Using if rest.starts_with(b"(") || starts_word(rest, b"var") => {
                role = Part::UsingResource;
                Next::Head
            }
            Using => Next::Import,
            Static if self.next == Next::Import => {
                role = Part::StaticImport;
                Next::ImportType
            }
            Global if !starts_word(rest, b"using") && !rest.starts_with(b"::") => return None,
            Alias if !starts_identifier(rest) => return None,
            Class | Struct if self.bases => Next::Value,
            Class => Next::Declare(Name::Class),
            Struct => Next::Declare(Name::Struct),
            Interface => Next::Declare(Name::Interface),
            Enum => Next::Declare(Name::Enum),
            Record if self.next == Next::Head && starts_identifier(rest) => {
                Next::Declare(Name::Class)
            }
            Record => return None,
            Delegate | Event => {
                self.binding = Some(if word == Delegate {
                    Name::Delegate
                } else {
                    Name::Event
                });
                Next::Type
            }
            Var | Dynamic if starts_identifier(rest) || rest.starts_with(b"(") => Next::Typed,
            Var | Dynamic => return None,
            New | As | Stackalloc => Next::Type,
            Return | Throw | Await => Next::Operand,
            Switch => Next::Switch,
            Is | Case => {
                self.pattern = true;
                Next::Type
            }
            And | Not | Or if self.pattern => Next::Type,
            And | Not | Or => return None,
            Typeof | Sizeof => Next::TypeOperand,
            Checked | Unchecked if rest.starts_with(b"(") => {
                role = if word == Checked {
                    Part::CheckedExpression
                } else {
                    Part::UncheckedExpression
                };
                Next::Value
            }
            In if matches!(self.region, Region::Parameters | Region::TypeParameters) => {
                role = Part::ParameterIn;
                Next::Head
            }
            This if self.region == Region::Parameters && self.next == Next::Head => {
                role = Part::ExtensionReceiver;
                Next::Head
            }
            Default if !rest.starts_with(b":") => {
                role = Part::DefaultExpression;
                Next::TypeOperand
            }
            Get | Set | Init | Add | Remove if self.region == Region::Accessors => {
                self.body = Some(Region::Accessor(word == Get));
                Next::Value
            }
            Get | Set | Init | Add | Remove => return None,
            From if starts_identifier(rest) => {
                self.query = true;
                Next::Declare(Name::QueryVariable)
            }
            Let | Join | Into if self.query => Next::Declare(Name::QueryVariable),
            Where if self.query => {
                role = Part::QueryWhere;
                Next::Value
            }
            In if self.query => {
                role = Part::QueryIn;
                Next::Value
            }
            From | Let | Join | Into | Orderby | Ascending | Descending | Equals | On | Select
            | By | Group
                if !self.query =>
            {
                return None;
            }
            Where if starts_identifier(rest) => {
                self.bases = true;
                Next::Declare(Name::TypeParameter)
            }
            Where => return None,
            Notnull | Unmanaged if !self.bases => return None,
            With if !rest.starts_with(b"{") => return None,
            Nameof if !rest.starts_with(b"(") => return None,
            When if !self.pattern && !rest.starts_with(b"(") => return None,
            Yield if !starts_word(rest, b"return") && !starts_word(rest, b"break") => return None,
            Partial | File | Required | Asynchronous | Scoped
                if !starts_identifier(rest)
                    && !(word == Asynchronous && rest.starts_with(b"(")) =>
            {
                return None;
            }
            Public | Private | Internal | Protected | Abstract | Asynchronous | Const | Extern
            | File | Implicit | Explicit | Override | Partial | Required | Readonly | Sealed
            | Static | Unsafe | Virtual | Volatile | Ref | Out | Scoped | Params | Global => {
                Next::Head
            }
            _ => Next::Value,
        };
        self.next = next;
        Some(role)
    }

    fn name(&mut self, text: &'s str, rest: &[u8]) -> Name {
        let generic = generic_tail(rest);
        self.generics = generic.is_some();
        let tail = generic.unwrap_or(rest);
        let call = tail.starts_with(b"(");
        let expected = self.next;
        self.next = Next::Value;
        match expected {
            Next::Declare(name) => {
                match name {
                    Name::Class | Name::Struct | Name::Interface | Name::Enum => {
                        self.next = Next::Declared;
                        self.body = Some(if name == Name::Enum {
                            Region::Enum
                        } else {
                            Region::Type(Some(text))
                        });
                    }
                    _ => {}
                }
                return name;
            }
            Next::Import if tail.starts_with(b"=") => {
                self.next = Next::Import;
                return Name::Alias;
            }
            Next::ImportType => {
                self.next = Next::ImportType;
                return if self.generics {
                    Name::Type
                } else {
                    Name::Import
                };
            }
            Next::Import | Next::Namespace => {
                self.next = expected;
                return Name::Namespace;
            }
            Next::Member => {
                return match (call, self.generics) {
                    (true, true) => Name::GenericCall,
                    (true, false) => Name::Function,
                    _ => Name::Member,
                };
            }
            _ if self.pattern && text == "_" => return Name::Discard,
            Next::Typed => {
                if call {
                    self.next = Next::Parameters;
                    return if self.binding == Some(Name::Delegate) {
                        Name::Delegate
                    } else {
                        Name::Function
                    };
                }
                if self.binding == Some(Name::Event) {
                    self.body = Some(Region::Accessors);
                    return Name::Event;
                }
                if matches!(self.region, Region::Type(_))
                    && (tail.starts_with(b"{") || tail.starts_with(b"=>"))
                {
                    self.body = Some(Region::Accessors);
                    return Name::Property;
                }
                let name = match self.region {
                    Region::Parameters => Name::Parameter,
                    Region::Type(_) => Name::Field,
                    _ => Name::Local,
                };
                self.binding = Some(name);
                return name;
            }
            _ => {}
        }
        match self.region {
            Region::Attribute if tail.starts_with(b":") => return Name::AttributeTarget,
            Region::Attribute => return Name::Attribute,
            Region::TypeParameters => return Name::TypeParameter,
            Region::TypeArguments => return Name::Type,
            Region::Parameters
                if expected == Next::Head && matches!(tail.first(), Some(b',' | b')')) =>
            {
                return Name::Parameter;
            }
            Region::Arguments
                if expected == Next::Argument
                    && tail.starts_with(b":")
                    && !tail.starts_with(b"::") =>
            {
                self.next = Next::Label;
                return Name::TupleElement;
            }
            Region::Enum if expected == Next::Head => return Name::EnumMember,
            Region::Type(Some(owner)) if expected == Next::Head && call && owner == text => {
                self.next = Next::Parameters;
                return Name::Constructor;
            }
            _ => {}
        }
        let nullable =
            expected == Next::Head && !matches!(self.region, Region::Arguments | Region::Hole);
        if expected == Next::Type
            || self.bases
            || !call && (self.generics || typed_name_follows(tail, nullable))
        {
            self.next = Next::Typed;
            return Name::Type;
        }
        if call {
            return if self.generics {
                Name::GenericCall
            } else {
                Name::Function
            };
        }
        // A switch arm can itself return a lambda.
        if rest.starts_with(b"=>") && !(self.pattern && self.region == Region::SwitchArms) {
            return Name::Lambda;
        }
        if rest.starts_with(b"[") || rest.starts_with(b"?[") {
            return Name::Indexed;
        }
        if rest.starts_with(b".") && !rest.starts_with(b"..") || rest.starts_with(b"?.") {
            return Name::Object;
        }
        if text == "value" {
            Name::Value
        } else {
            Name::Variable
        }
    }

    fn open(&mut self, byte: u8, rest: &[u8]) -> Self {
        let region = match byte {
            b'{' if self.next == Next::Switch => Region::SwitchArms,
            b'{' => self.body.take().unwrap_or(Region::Block),
            b'(' if matches!(self.next, Next::Parameters | Next::Declared) => Region::Parameters,
            b'(' if matches!(self.next, Next::Operand | Next::Argument) && lambda_follows(rest) => {
                Region::Parameters
            }
            b'(' => Region::Arguments,
            b'[' if self.next == Next::Head
                && matches!(
                    self.region,
                    Region::Type(_) | Region::Block | Region::Parameters | Region::Accessors
                ) =>
            {
                Region::Attribute
            }
            b'[' => Region::Array,
            b'<' if matches!(self.next, Next::Parameters | Next::Declared) => {
                Region::TypeParameters
            }
            b'<' => Region::TypeArguments,
            _ => unreachable!(),
        };
        self.generics = false;
        let mut child = Self::new(region);
        if byte == b'(' {
            if self.next == Next::TypeOperand
                || matches!(self.next, Next::Operand | Next::Argument) && cast_follows(rest)
            {
                child.next = Next::Type;
            } else if region == Region::Arguments {
                child.next = Next::Argument;
            }
            self.next = if self.next == Next::Declared {
                Next::Declared
            } else {
                Next::Value
            };
        }
        child
    }

    fn comma(&mut self) {
        self.next = match self.region {
            Region::SwitchArms => {
                self.pattern = true;
                Next::Head
            }
            Region::Arguments => Next::Argument,
            Region::Parameters
            | Region::Enum
            | Region::Attribute
            | Region::TypeParameters
            | Region::TypeArguments => Next::Head,
            _ if self.bases => Next::Type,
            _ if self.binding.is_some() => Next::Typed,
            _ => Next::Value,
        };
    }
}

fn starts_word(bytes: &[u8], word: &[u8]) -> bool {
    bytes.strip_prefix(word).is_some_and(|rest| {
        !rest
            .first()
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_' || !b.is_ascii())
    })
}

fn starts_identifier(bytes: &[u8]) -> bool {
    bytes
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || matches!(*b, b'_' | b'@') || !b.is_ascii())
}

fn trim(bytes: &[u8]) -> &[u8] {
    &bytes[bytes.iter().take_while(|b| b.is_ascii_whitespace()).count()..]
}

fn typed_name_follows(mut bytes: &[u8], nullable: bool) -> bool {
    if let Some(rest) = bytes.strip_prefix(b"?") {
        if !nullable {
            return false;
        }
        bytes = trim(rest);
    }
    bytes.starts_with(b"[]") || bytes.starts_with(b"[,") || non_operator_identifier(bytes)
}

fn non_operator_identifier(bytes: &[u8]) -> bool {
    if !starts_identifier(bytes) {
        return false;
    }
    // Contextual operators can follow an expression without punctuation.
    !matches!(
        &bytes[..ascii::word_len(bytes)],
        b"in"
            | b"is"
            | b"as"
            | b"switch"
            | b"where"
            | b"when"
            | b"and"
            | b"or"
            | b"with"
            | b"select"
            | b"orderby"
            | b"let"
            | b"join"
            | b"into"
            | b"by"
            | b"on"
            | b"equals"
            | b"group"
            | b"ascending"
            | b"descending"
    )
}

fn lambda_follows(bytes: &[u8]) -> bool {
    let window = &bytes[..bytes.len().min(256)];
    memchr::memchr3(b')', b'(', b';', window)
        .is_some_and(|end| window[end] == b')' && trim(&window[end + 1..]).starts_with(b"=>"))
}

fn cast_follows(bytes: &[u8]) -> bool {
    let bytes = trim(bytes);
    let name_end = ascii::word_len(bytes);
    name_end > 0
        && trim(&bytes[name_end..])
            .strip_prefix(b")")
            .is_some_and(|rest| non_operator_identifier(trim(rest)))
}

// Limit speculative work on '<'. Failed probes on a chain of comparisons
// must not repeatedly walk the entire remaining input.
fn generic_tail(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.first() != Some(&b'<') {
        return None;
    }
    let mut depth = 0;
    for (offset, &b) in bytes.iter().take(256).enumerate() {
        match b {
            b'<' => depth += 1,
            b'>' => {
                depth -= 1;
                if depth == 0 {
                    return Some(trim(&bytes[offset + 1..]));
                }
            }
            b',' | b'.' | b'?' | b'[' | b']' | b'_' | b'@' | b':' => {}
            _ if b.is_ascii_alphanumeric() || b.is_ascii_whitespace() || !b.is_ascii() => {}
            _ => return None,
        }
    }
    None
}

const MAX_CONTEXTS: usize = 256;

impl<'s, S: Sink<Part>> Scanner<'s, '_, S> {
    /// Return at EOF or just before the braces that resume an outer string.
    pub(super) fn tokens(
        &mut self,
        mut at: usize,
        braces: usize,
        depth: u8,
        region: Region<'s>,
    ) -> usize {
        let bytes = self.bytes;
        let mut ctx = Context::new(region);
        let mut parents = Vec::new();
        let mut line_head = at == 0;
        while at < bytes.len() {
            let b = bytes[at];
            let rest = &bytes[at..];
            let next = bytes.get(at + 1).copied();
            match b {
                b'\r' | b'\n' => {
                    line_head = true;
                    at += 1;
                    continue;
                }
                b' ' | b'\t' => {
                    let start = at;
                    at += ascii::skip_spaces(rest);
                    if line_head && bytes[at..].starts_with(b"//") {
                        let leading = if super::comments::documentation_line(&bytes[at..]) {
                            Part::LeadingDocSpace
                        } else {
                            Part::LeadingSpace
                        };
                        self.out.token(leading, start..at);
                    }
                    continue;
                }
                b'#' if line_head => at = self.directive(at),
                b'/' if matches!(next, Some(b'/' | b'*')) => at = self.comment(at),
                b'"' | b'\'' | b'$' | b'@' if b != b'@' || matches!(next, Some(b'"' | b'$')) => {
                    at = self.string(at, depth);
                    ctx.next = Next::Value;
                }
                b'0'..=b'9' | b'.' if b != b'.' || next.is_some_and(|n| n.is_ascii_digit()) => {
                    at = self.number(at);
                    ctx.next = Next::Value;
                }
                b'(' | b'[' | b'{' | b'<' if b != b'<' || ctx.generics => {
                    self.out.token(Part::Bracket(b), at..at + 1);
                    at += 1;
                    if parents.len() < MAX_CONTEXTS {
                        let child = ctx.open(b, &bytes[at..]);
                        if let Region::Accessor(getter) = child.region {
                            self.out.open(Part::AccessorBody(getter), at);
                        }
                        parents.push(ctx);
                        ctx = child;
                    }
                }
                b'}' if ctx.region == Region::Hole => {
                    let count = rest.iter().take(braces).take_while(|&&c| c == b'}').count();
                    if count >= braces {
                        break;
                    }
                    at += count;
                }
                b')' | b']' | b'}' | b'>'
                    if b != b'>'
                        || matches!(ctx.region, Region::TypeArguments | Region::TypeParameters) =>
                {
                    if let Some(parent) = parents.pop() {
                        ctx.close(self.out, at);
                        ctx = parent;
                        if b == b'}' && !ctx.expression_accessor {
                            ctx = Context::new(ctx.region);
                        }
                    }
                    self.out.token(Part::Bracket(b), at..at + 1);
                    at += 1;
                }
                b';' => {
                    if ctx.expression_accessor {
                        self.out.close(at);
                    }
                    self.out.token(Part::Semicolon, at..at + 1);
                    ctx = Context::new(ctx.region);
                    at += 1;
                }
                b',' => {
                    let part = if ctx.region == Region::Hole {
                        Part::Alignment
                    } else {
                        Part::Comma
                    };
                    self.out.token(part, at..at + 1);
                    ctx.comma();
                    at += 1;
                }
                b'.' if next != Some(b'.') => {
                    self.out.token(Part::Dot, at..at + 1);
                    ctx.next = match ctx.next {
                        Next::ImportType => ctx.next,
                        Next::Import | Next::Namespace => Next::Import,
                        Next::Typed => Next::Type,
                        _ => Next::Member,
                    };
                    at += 1;
                }
                b':' if ctx.region == Region::Hole && next != Some(b':') => {
                    self.out
                        .token(Part::Operator(Operator::Otherwise), at..at + 1);
                    at += 1;
                    let end = memchr::memchr3(b'}', b'\r', b'\n', &bytes[at..])
                        .map_or(bytes.len(), |n| at + n);
                    self.out.token(Part::Format, at..end);
                    at = end;
                }
                b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'!' | b'&' | b'|' | b'=' | b'>'
                | b'<' | b'~' | b'?' | b':' | b'.' => {
                    at = self.operation(&mut ctx, at);
                }
                _ if starts_identifier(rest) => {
                    at = self.identifier(&mut ctx, at);
                }
                _ => at += 1,
            }
            line_head = false;
        }
        ctx.close(self.out, at);
        for parent in parents.iter().rev() {
            parent.close(self.out, at);
        }
        at
    }

    fn identifier(&mut self, ctx: &mut Context<'s>, at: usize) -> usize {
        let start = at + usize::from(self.bytes[at] == b'@');
        let end = code::ident_end(self.text, start, b"");
        if start == end {
            return ascii::next_char(self.text, at);
        }
        let text = &self.text[at..end];
        let rest = trim(&self.bytes[end..]);
        let expected = ctx.next;
        ctx.generics = false;
        let allow_keyword = match expected {
            Next::Member => false,
            Next::Declare(Name::Class) => matches!(text, "class" | "struct"),
            Next::Declare(_) => false,
            Next::Typed => matches!(text, "this" | "operator" | "where" | "and" | "or" | "in"),
            _ => ctx.region != Region::Attribute,
        };
        if allow_keyword
            && let Some(word) = Word::lookup(text)
            && let Some(part) = ctx.keyword(word, rest)
        {
            if matches!(word, Word::Nameof | Word::Dynamic) {
                self.out.token(Part::Identifier, at..end);
            }
            if word == Word::Static && expected != Next::Import {
                self.out.token(Part::Modifier, at..end);
            }
            self.out.token(part, at..end);
            return end;
        }

        let name = ctx.name(text, rest);
        if !matches!(name, Name::Lambda | Name::AttributeTarget | Name::Discard) {
            self.out.token(Part::Identifier, at..end);
        }
        // Zed matches member access and invocation independently. The
        // parameter type is also matched by the general type-field query.
        if name == Name::Function && expected == Next::Member {
            self.out.token(Part::MemberAccess, at..end);
        }
        if name == Name::Type
            && ctx.region == Region::Parameters
            && !ctx.generics
            && starts_identifier(rest)
            || name == Name::Namespace && expected == Next::Namespace && rest.starts_with(b"{")
        {
            self.out.token(Part::TypeReference, at..end);
        }
        self.out.token(Part::Name(name), at..end);
        end
    }

    fn operation(&mut self, ctx: &mut Context<'s>, at: usize) -> usize {
        let (mut op, size) = operator(&self.bytes[at..]);
        let end = at + size;
        match op {
            Operator::Conditional if ctx.next == Next::Typed => op = Operator::Nullable,
            Operator::Otherwise if ctx.next == Next::Declared || ctx.bases => {
                op = Operator::Colon;
                ctx.bases = true;
                ctx.next = Next::Type;
            }
            Operator::Otherwise
                if ctx.region == Region::Attribute || ctx.pattern || ctx.next == Next::Label =>
            {
                op = Operator::Colon;
                ctx.next = Next::Head;
                ctx.pattern = false;
            }
            Operator::Assign if ctx.next == Next::Import => ctx.next = Next::ImportType,
            Operator::Pointer | Operator::Namespace => ctx.next = Next::Member,
            Operator::Arrow => {
                ctx.bases = false;
                ctx.pattern = false;
                ctx.next = Next::Operand;
            }
            _ => ctx.next = Next::Operand,
        }
        self.out.token(Part::Operator(op), at..end);
        if matches!(op, Operator::Arrow) && !ctx.expression_accessor {
            let getter = match ctx.body.take() {
                Some(Region::Accessors) => true,
                Some(Region::Accessor(getter)) => getter,
                _ => return end,
            };
            self.out.open(Part::AccessorBody(getter), end);
            ctx.expression_accessor = true;
        }
        end
    }
}

pub(super) fn operator(bytes: &[u8]) -> (Operator, usize) {
    use Operator::*;
    match bytes {
        [b'>', b'>', b'>', b'=', ..] => (CompoundBitwise, 4),
        [b'<', b'<', b'=', ..] | [b'>', b'>', b'=', ..] => (CompoundBitwise, 3),
        [b'>', b'>', b'>', ..] => (Shift, 3),
        [b'?', b'?', b'=', ..] => (Compound, 3),
        [b'<', b'<', ..] | [b'>', b'>', ..] => (Shift, 2),
        [b'&', b'&', ..] | [b'|', b'|', ..] => (Logical, 2),
        [b'?', b'?', ..] => (Coalesce, 2),
        [b'?', b'.' | b'[', ..] => (NullConditional, 1),
        [b'=' | b'!', b'=', ..] => (Comparison, 2),
        [b'<' | b'>', b'=', ..] => (Relational, 2),
        [b'+' | b'-' | b'/' | b'*' | b'%', b'=', ..] => (Compound, 2),
        [b'&' | b'|' | b'^', b'=', ..] => (CompoundBitwise, 2),
        [b'+', b'+', ..] => (Increment, 2),
        [b'-', b'-', ..] => (Decrement, 2),
        [b'-', b'>', ..] => (Pointer, 2),
        [b'=', b'>', ..] => (Arrow, 2),
        [b'.', b'.', ..] => (Range, 2),
        [b':', b':', ..] => (Namespace, 2),
        [b'=', ..] => (Assign, 1),
        [b'?', ..] => (Conditional, 1),
        [b':', ..] => (Otherwise, 1),
        [b'<' | b'>', ..] => (Relational, 1),
        [b'!', ..] => (Logical, 1),
        [b'&' | b'|' | b'~' | b'^', ..] => (Bitwise, 1),
        _ => (Arithmetic, 1),
    }
}
