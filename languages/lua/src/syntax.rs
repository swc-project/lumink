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
    Macro,
    Namespace,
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
    comment: usize,
    tag: &'source [u8],
    prose: bool,
}

impl<'source> Collector<'source> {
    pub fn new(source: &'source str) -> Self {
        Self {
            source,
            captures: Vec::with_capacity((source.len() / 3 + 64).min(16_384)),
            comment: 0,
            tag: b"",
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
        let text = || &self.source.as_bytes()[span.start as usize..span.end as usize];
        let mut add = |kind| push(&mut self.captures, span.start, span.end, kind);
        match event.kind {
            D::Comment { prefix } => {
                self.comment = self.captures.len();
                self.comment(span);
                if prefix < span.end {
                    self.comment((span.start..prefix).into());
                }
                self.tag = b"";
                self.prose = false;
            }
            D::LongComment { .. } => add(Kind::Comment),
            D::TrailingSpace => self.captures[self.comment].range.end = span.start,
            _ if self.prose => {}
            D::Tag => {
                self.tag = text();
                if matches!(self.tag, b"@[" | b"@source") {
                    return;
                }
                add(Kind::Keyword);
                // Zed treats the legacy vararg payload as documentation.
                if self.tag == b"@vararg" {
                    self.prose = true;
                    let end = self.captures[self.comment].range.end;
                    push(&mut self.captures, span.end, end, Kind::Documentation);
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
            D::Version if matches!(text().first(), Some(b'>' | b'<')) => add(Kind::Constant),
            D::Name(Word::Return) | D::Description | D::See | D::Version | D::Documentation => {
                self.description(span, event.kind == D::Documentation);
            }
            D::VariantDescription => add(Kind::Comment),
            D::Name(Word::Parameter) => add(Kind::DocParameter),
            D::Name(Word::Field) => add(Kind::DocMember),
            D::Name(Word::Operator)
                if self.source[..span.start as usize].trim_end().ends_with('(') =>
            {
                add(Kind::Operator)
            }
            D::Name(Word::Type) => match text() {
                b"nil" => add(Kind::BuiltinConstant),
                b"table" => {
                    add(Kind::KeywordType);
                    add(Kind::BuiltinType);
                }
                name => doc_name(&mut self.captures, span, name, Word::Type),
            },
            D::Name(Word::Base)
                if self.source[span.end as usize..]
                    .trim_start()
                    .starts_with('<') =>
            {
                doc_name(&mut self.captures, span, text(), Word::Type);
            }
            D::Name(Word::Other) if self.tag == b"@language" => {
                add(Kind::Variable);
                add(Kind::Constant);
            }
            D::Name(role) => doc_name(&mut self.captures, span, text(), role),
            D::Optional(role) => {
                let kind = if role == Word::Field {
                    Kind::DocMember
                } else {
                    Kind::DocParameter
                };
                if let Some(name) = self.captures.last_mut()
                    && name.range.end == span.start
                    && name.kind.0 == kind as u32
                {
                    name.range.end = span.end;
                } else {
                    push(&mut self.captures, span.start, span.end, Kind::Delimiter);
                }
            }
            D::Modifier => add(Kind::KeywordModifier),
            D::TypeKeyword | D::Async => add(Kind::KeywordType),
            D::Function => {
                add(Kind::KeywordType);
                add(Kind::KeywordFunction);
            }
            D::Bracket => add(Kind::Bracket),
            D::Delimiter => add(Kind::Delimiter),
            D::Nil => add(Kind::BuiltinConstant),
            D::String | D::LiteralString => {
                add(Kind::String);
                if self.tag == b"@using" {
                    add(Kind::String);
                }
            }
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
                self.template((literal.start + 1..literal.end - 1).into());
            }
            _ => {}
        }
    }

    fn description(&mut self, span: ByteRange, documentation: bool) {
        // Return names start the description unless another type follows.
        let line_end = self.captures[self.comment].range.end;
        let end = if span.end < line_end
            && self.source[span.end as usize..line_end as usize]
                .trim_start()
                .starts_with(',')
        {
            span.end
        } else {
            line_end
        };
        let start = if span.start < span.end && self.source.as_bytes()[span.start as usize] == b':'
        {
            push(
                &mut self.captures,
                span.start,
                span.start + 1,
                Kind::Delimiter,
            );
            span.start + 1
        } else {
            self.source[..span.start as usize]
                .trim_end_matches([' ', '\t'])
                .len() as u32
        };
        self.comment((start..end).into());
        if documentation {
            push(&mut self.captures, start, end, Kind::Documentation);
        }
        self.prose = end == line_end;
    }

    fn template(&mut self, contents: ByteRange) {
        let mut start = contents.start;
        let mut text = span_text(self.source, contents);
        while let Some((prefix, interpolation)) = text.split_once("${") {
            let Some((name, tail)) = interpolation.split_once('}') else {
                break;
            };
            if name.is_empty()
                || !name
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '.'))
            {
                break;
            }
            let end = start + prefix.len() as u32;
            push(&mut self.captures, start, end, Kind::String);
            let begin = end + 2;
            let close = begin + name.len() as u32;
            doc_name(
                &mut self.captures,
                (begin..close).into(),
                name.as_bytes(),
                Word::Type,
            );
            push(&mut self.captures, close, close + 1, Kind::Bracket);
            start = close + 1;
            text = tail;
        }
        push(&mut self.captures, start, contents.end, Kind::String);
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

fn doc_name(captures: &mut Vec<Capture>, span: ByteRange, text: &[u8], word: Word) {
    let ByteRange { start, end } = span;
    match (word, text) {
        (Word::Flag, b"exact" | b"partial" | b"constructor" | b"key") => {
            return push(captures, start, end, Kind::KeywordModifier);
        }
        (Word::Diagnostic, b"disable" | b"enable" | b"disable-next-line" | b"disable-line") => {
            return push(captures, start, end, Kind::KeywordDirective);
        }
        _ => {}
    }
    push(captures, start, end, Kind::Variable);
    if matches!(word, Word::Type | Word::Base) {
        push(captures, start, end, Kind::Type);
    }
    if matches!(
        text,
        b"string"
            | b"number"
            | b"integer"
            | b"boolean"
            | b"table"
            | b"function"
            | b"thread"
            | b"userdata"
            | b"nil"
            | b"any"
            | b"unknown"
            | b"self"
    ) {
        push(captures, start, end, Kind::BuiltinType);
    }
    let role = match word {
        Word::Class | Word::Alias | Word::Enum => Some(Kind::TypeDefinition),
        Word::Generic => Some(Kind::TypeParameter),
        Word::FunctionParameter => Some(Kind::DocParameter),
        // Simple parents match both the basic-type and class-parent queries.
        Word::Base => Some(Kind::Type),
        Word::Attribute => Some(Kind::Macro),
        Word::ObjectField => Some(Kind::Property),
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
