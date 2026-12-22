//! Lua syntax captures corresponding to the Zed Lua extension's query.

use lumink_core::{ByteRange, Capture, CaptureId};
use lumink_parser_lua::{
    Role, TokenKind as T,
    doc::{self, EventKind as D, Name as Word},
    span_text,
};

#[derive(Clone, Copy)]
#[repr(u8)]
enum Kind {
    Comment,
    Preproc,
    String,
    Escape,
    Number,
    Boolean,
    BuiltinConstant,
    Constant,
    Variable,
    SpecialVariable,
    Property,
    Parameter,
    Attribute,
    Keyword,
    Control,
    KeywordOperator,
    Operator,
    Bracket,
    Delimiter,
    Constructor,
    Function,
    FunctionDefinition,
    Method,
    BuiltinFunction,
    Type,
    BuiltinType,
    TypeDefinition,
    TypeParameter,
    DocParameter,
    DocMember,
    KeywordModifier,
    KeywordType,
    KeywordFunction,
    KeywordDirective,
    Module,
    // Capture 35 is reserved for function.macro in the Zed vocabulary.
    Namespace = 36,
    Documentation,
}

pub(super) const CAPTURE_NAMES: &[&str] = &[
    "comment",
    "preproc",
    "string",
    "string.escape",
    "number",
    "boolean",
    "constant.builtin",
    "constant",
    "variable",
    "variable.special",
    "property",
    "parameter",
    "attribute",
    "keyword",
    "keyword.control",
    "keyword.operator",
    "operator",
    "punctuation.bracket",
    "punctuation.delimiter",
    "constructor",
    "function",
    "function.definition",
    "function.method",
    "function.builtin",
    "type",
    "type.builtin",
    "type.definition",
    "type.parameter",
    "variable.parameter",
    "variable.member",
    "keyword.modifier",
    "keyword.type",
    "keyword.function",
    "keyword.directive",
    "module",
    "function.macro",
    "namespace",
    "string.documentation",
];

pub(super) struct Collector<'source> {
    source: &'source str,
    captures: Vec<Capture>,
    comment_end: u32,
    prose: bool,
}

impl<'source> Collector<'source> {
    pub fn new(source: &'source str) -> Self {
        Self {
            source,
            captures: Vec::with_capacity((source.len() / 3 + 64).min(16_384)),
            comment_end: 0,
            prose: false,
        }
    }

    pub fn finish(self) -> Vec<Capture> {
        self.captures
    }

    fn name(&mut self, role: Role, range: ByteRange) {
        let text = &self.source.as_bytes()[range.start as usize..range.end as usize];
        let captures = &mut self.captures;
        name_base(captures, range.start, range.end, text);
        let mut add = |kind| push(captures, range.start, range.end, kind);
        match role {
            Role::Attribute => add(Kind::Attribute),
            Role::Parameter => add(Kind::Parameter),
            Role::TableKey | Role::Field => add(Kind::Property),
            Role::Function | Role::LocalFunction | Role::GlobalFunction => {
                add(Kind::FunctionDefinition)
            }
            Role::Callee => {
                add(Kind::Function);
                if is_builtin(text) {
                    add(Kind::BuiltinFunction);
                }
            }
            Role::FieldFunction | Role::FieldCallee => {
                add(Kind::Property);
                add(if role == Role::FieldFunction {
                    Kind::FunctionDefinition
                } else {
                    Kind::Function
                });
            }
            Role::Method | Role::MethodFunction => add(Kind::Method),
            _ => {}
        }
    }

    pub fn comment(&mut self, range: ByteRange) {
        push(&mut self.captures, range.start, range.end, Kind::Comment);
    }

    pub fn annotation(&mut self, event: doc::Event) {
        let span = event.span;
        if matches!(event.kind, D::Comment { .. } | D::LongComment { .. }) {
            self.comment_end = span.end;
            self.prose = false;
        } else if self.prose && event.kind != D::TrailingSpace {
            return;
        }
        let text = || span_text(self.source, span);
        let mut add = |kind| push(&mut self.captures, span.start, span.end, kind);
        match event.kind {
            D::Comment { .. } | D::LongComment { .. } => add(Kind::Comment),
            D::TrailingSpace => {
                if let Some(comment) = self
                    .captures
                    .iter_mut()
                    .rev()
                    .find(|c| c.kind.0 == Kind::Comment as u32)
                {
                    comment.range.end = span.start;
                }
            }
            D::Tag => {
                add(Kind::Keyword);
                // Zed treats the legacy vararg payload as documentation.
                if text() == "@vararg" {
                    self.prose = true;
                    push(
                        &mut self.captures,
                        span.end,
                        self.comment_end,
                        Kind::Documentation,
                    );
                }
            }
            D::Continuation => {
                if self.source[..span.start as usize].ends_with("---") {
                    push(
                        &mut self.captures,
                        span.start,
                        span.start + 1,
                        Kind::Delimiter,
                    );
                }
            }
            D::Name(Word::Return) => {}
            D::Name(Word::Type) if text() == "nil" => add(Kind::BuiltinConstant),
            D::Name(role) => doc_name(&mut self.captures, span, text(), role),
            D::Optional(role) => {
                let kind = if role == Word::Field {
                    Kind::DocMember
                } else {
                    Kind::DocParameter
                };
                if let Some(name) = self.captures.last()
                    && name.range.end == span.start
                    && name.kind.0 == kind as u32
                {
                    // Extend the fallback captures along with the most
                    // specific role so all layers retain the same boundary.
                    let range = name.range;
                    for c in self
                        .captures
                        .iter_mut()
                        .rev()
                        .take_while(|c| c.range == range)
                    {
                        c.range.end = span.end;
                    }
                } else {
                    push(&mut self.captures, span.start, span.end, Kind::Delimiter);
                }
            }
            D::Version if text().starts_with(['>', '<']) => add(Kind::Constant),
            D::Modifier => add(Kind::KeywordModifier),
            D::TypeKeyword | D::Async => add(Kind::KeywordType),
            D::Function => {
                add(Kind::KeywordType);
                add(Kind::KeywordFunction);
            }
            D::Bracket => add(Kind::Bracket),
            D::Delimiter => add(Kind::Delimiter),
            D::Nil => add(Kind::BuiltinConstant),
            D::String | D::LiteralString => add(Kind::String),
            D::Module => {
                add(Kind::String);
                add(Kind::Module);
            }
            D::Number => add(Kind::Number),
            D::Boolean => add(Kind::Boolean),
            D::Template(literal)
                if literal.end > literal.start + 1
                    && span_text(self.source, literal).ends_with('`') =>
            {
                push(
                    &mut self.captures,
                    literal.start + 1,
                    literal.end - 1,
                    Kind::String,
                );
            }
            _ => {}
        }
    }

    #[inline(always)]
    pub fn token(&mut self, kind: T, role: Role, range: ByteRange) {
        let ByteRange { start, end } = range;
        let Some(mut capture) = TOKEN_CAPTURES[kind as usize] else {
            return;
        };
        if role == Role::ParameterDelimiter {
            capture = Kind::Bracket;
        }
        debug_assert!(start < end);
        self.captures.push(Capture {
            range,
            kind: CaptureId(capture as u32),
        });
        if kind == T::Name {
            self.name(role, range);
        } else if kind == T::String {
            escapes(
                &mut self.captures,
                &self.source[start as usize..end as usize],
                start,
            );
        } else if role == Role::Attribute {
            push(&mut self.captures, start, end, Kind::Bracket);
        } else if role == Role::Constructor {
            push(&mut self.captures, start, end, Kind::Constructor);
        }
    }
}

// The parser supplies the contextual role separately from the token's
// base capture. Labels use their own region, so :: has no base capture.
const TOKEN_CAPTURES: [Option<Kind>; T::Eof as usize + 1] = {
    let mut table = [None; T::Eof as usize + 1];
    macro_rules! capture {
        ($kind:ident, $($token:ident),+ $(,)?) => {
            $(table[T::$token as usize] = Some(Kind::$kind);)+
        };
    }
    capture!(Comment, Comment, LongComment);
    capture!(Preproc, Shebang);
    capture!(String, String, LongString);
    capture!(Number, Number);
    capture!(Boolean, True, False);
    capture!(BuiltinConstant, Nil);
    capture!(Constant, Dots);
    capture!(Keyword, Local, Const, Global);
    capture!(
        Control, Continue, Break, Do, Else, ElseIf, End, For, Function, Goto, If, In, Repeat,
        Return, Then, Until, While
    );
    capture!(KeywordOperator, And, Not, Or);
    capture!(
        Operator, Plus, Minus, Mul, Div, IDiv, Concat, Assign, Mod, Pow, Len
    );
    capture!(
        Operator, Eq, Ge, Le, Ne, Lt, Gt, Shl, Shr, BitAnd, BitOr, BitXor
    );
    capture!(
        Operator,
        CompoundAssign,
        ArithmeticShr,
        LogicalAnd,
        LogicalOr,
        Bang,
        NotEqual
    );
    capture!(Operator, Question, ConditionalColon, Coalesce, Safe, Arrow);
    capture!(
        Bracket,
        LeftBracket,
        RightBracket,
        LeftParen,
        RightParen,
        LeftBrace,
        RightBrace
    );
    capture!(Delimiter, Semicolon, Colon, Comma, Dot);
    capture!(Variable, Name);
    // Require a deliberate decision for each new token in the grammar.
    let mut i = 0;
    while i < table.len() {
        assert!(
            table[i].is_some()
                || i == T::DbColon as usize
                || i == T::Invalid as usize
                || i == T::Eof as usize
        );
        i += 1;
    }
    table
};

fn name_base(captures: &mut Vec<Capture>, start: u32, end: u32, text: &[u8]) {
    if !matches!(text.first(), Some(b'A'..=b'Z' | b's')) {
        return;
    }
    if text == b"self" {
        push(captures, start, end, Kind::SpecialVariable);
    }
    if text.first().is_some_and(u8::is_ascii_uppercase)
        && text
            .iter()
            .copied()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
    {
        push(captures, start, end, Kind::Constant);
    }
}

pub(super) fn is_builtin(name: &[u8]) -> bool {
    matches!(
        name,
        b"assert"
            | b"collectgarbage"
            | b"dofile"
            | b"error"
            | b"getfenv"
            | b"getmetatable"
            | b"ipairs"
            | b"load"
            | b"loadfile"
            | b"loadstring"
            | b"module"
            | b"next"
            | b"pairs"
            | b"pcall"
            | b"print"
            | b"rawequal"
            | b"rawget"
            | b"rawset"
            | b"require"
            | b"select"
            | b"setfenv"
            | b"setmetatable"
            | b"tonumber"
            | b"tostring"
            | b"type"
            | b"unpack"
            | b"xpcall"
    )
}

fn doc_name(captures: &mut Vec<Capture>, span: ByteRange, text: &str, word: Word) {
    let ByteRange { start, end } = span;
    push(captures, start, end, Kind::Variable);
    if matches!(word, Word::Type | Word::Base) {
        push(captures, start, end, Kind::Type);
    }
    if matches!(
        text,
        "string"
            | "number"
            | "integer"
            | "boolean"
            | "table"
            | "function"
            | "thread"
            | "userdata"
            | "nil"
            | "any"
            | "unknown"
            | "self"
    ) {
        push(captures, start, end, Kind::BuiltinType);
    }
    let role = match word {
        Word::Class | Word::Alias | Word::Enum => Some(Kind::TypeDefinition),
        Word::Generic => Some(Kind::TypeParameter),
        Word::Parameter | Word::FunctionParameter => Some(Kind::DocParameter),
        Word::Field => Some(Kind::DocMember),
        Word::ObjectField => Some(Kind::Property),
        Word::Flag if matches!(text, "exact" | "partial" | "constructor" | "key") => {
            Some(Kind::KeywordModifier)
        }
        Word::Diagnostic
            if matches!(
                text,
                "disable" | "enable" | "disable-next-line" | "disable-line"
            ) =>
        {
            Some(Kind::KeywordDirective)
        }
        Word::DiagnosticCode => Some(Kind::Constant),
        Word::Namespace => Some(Kind::Namespace),
        _ => None,
    };
    if let Some(role) = role {
        push(captures, start, end, role);
    }
}

fn escapes(captures: &mut Vec<Capture>, text: &str, start: u32) {
    let bytes = text.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'\\' {
            cursor += 1;
            continue;
        }
        let slash = cursor;
        cursor += 1;
        let Some(&first) = bytes.get(cursor) else {
            break;
        };
        let end = match first {
            b'\n' | b'a' | b'b' | b'f' | b'n' | b'r' | b't' | b'v' | b'\\' | b'\'' | b'"' => {
                cursor + 1
            }
            b'z' => {
                cursor += 1;
                while bytes.get(cursor).is_some_and(u8::is_ascii_whitespace) {
                    cursor += 1;
                }
                cursor
            }
            b'0'..=b'9' => {
                let limit = (cursor + 3).min(bytes.len());
                while cursor < limit && bytes[cursor].is_ascii_digit() {
                    cursor += 1;
                }
                cursor
            }
            b'x' if bytes
                .get(cursor + 1..cursor + 3)
                .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit)) =>
            {
                cursor + 3
            }
            b'u' if bytes.get(cursor + 1) == Some(&b'{') => {
                let mut pos = cursor + 2;
                while bytes.get(pos).is_some_and(u8::is_ascii_hexdigit) {
                    pos += 1;
                }
                if pos == cursor + 2 || bytes.get(pos) != Some(&b'}') {
                    continue;
                }
                pos + 1
            }
            _ => continue,
        };
        push(
            captures,
            start + slash as u32,
            start + end as u32,
            Kind::Escape,
        );
        cursor = end;
    }
}

fn push(captures: &mut Vec<Capture>, start: u32, end: u32, kind: Kind) {
    if start < end {
        captures.push(Capture {
            range: ByteRange { start, end },
            kind: CaptureId(kind as u32),
        });
    }
}
