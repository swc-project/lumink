//! Lua syntax captures corresponding to the Zed Lua extension's query.

use emmylua_parser::{LuaSyntaxKind as N, LuaSyntaxNode, LuaSyntaxToken, LuaTokenKind as T};
use lumink_core::{ByteRange, Capture, CaptureId};

#[derive(Clone, Copy)]
#[repr(u32)]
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
];

pub(super) struct Collector<'source> {
    source: &'source str,
    captures: Vec<Capture>,
    comments: Vec<ByteRange>,
    documentation: Vec<ByteRange>,
}

impl<'source> Collector<'source> {
    pub fn new(source: &'source str) -> Self {
        #[cfg(test)]
        crate::collect::record_syntax_collection();
        Self {
            source,
            captures: Vec::new(),
            comments: Vec::new(),
            documentation: Vec::new(),
        }
    }

    pub fn into_projection(self) -> Projection<'source> {
        Projection {
            collector: self,
            comment_index: 0,
            doc_index: 0,
        }
    }
}

impl crate::walk::Pass for Collector<'_> {
    fn node(&mut self, node: &LuaSyntaxNode) {
        if node.kind().to_syntax() != N::Comment {
            return;
        }
        let range = node.text_range();
        let start = u32::from(range.start());
        let end = u32::from(range.end());
        self.documentation
            .extend(comment(&mut self.captures, self.source, start, end));
        self.comments.push(ByteRange { start, end });
    }
}

pub(super) struct Projection<'source> {
    collector: Collector<'source>,
    comment_index: usize,
    doc_index: usize,
}

impl Projection<'_> {
    pub fn token(&mut self, token: &LuaSyntaxToken) {
        let range = token.text_range();
        let start = u32::from(range.start());
        let end = u32::from(range.end());
        while self
            .collector
            .comments
            .get(self.comment_index)
            .is_some_and(|range| range.end <= start)
        {
            self.comment_index += 1;
        }
        if self
            .collector
            .comments
            .get(self.comment_index)
            .is_some_and(|range| range.start <= start && end <= range.end)
        {
            while self
                .collector
                .documentation
                .get(self.doc_index)
                .is_some_and(|range| range.end <= start)
            {
                self.doc_index += 1;
            }
            if let Some(range) = self.collector.documentation.get(self.doc_index)
                && range.start <= start
                && end <= range.end
            {
                doc_token(
                    &mut self.collector.captures,
                    token,
                    self.collector.source,
                    range.end,
                );
            }
            return;
        }
        self.collector.token(token);
    }

    pub fn finish(self) -> Vec<Capture> {
        self.collector.captures
    }
}

impl Collector<'_> {
    fn token(&mut self, token: &LuaSyntaxToken) {
        let range = token.text_range();
        let start = u32::from(range.start());
        let end = u32::from(range.end());
        let kind = token.kind().to_token();
        match kind {
            T::TkName => name(&mut self.captures, token),
            T::TkShortComment | T::TkLongComment => {
                push(&mut self.captures, start, end, Kind::Comment)
            }
            T::TkShebang => push(&mut self.captures, start, end, Kind::Preproc),
            T::TkString | T::TkLongString => {
                push(&mut self.captures, start, end, Kind::String);
                if kind == T::TkString {
                    escapes(&mut self.captures, token.text(), start);
                }
            }
            T::TkInt | T::TkFloat | T::TkComplex => {
                push(&mut self.captures, start, end, Kind::Number)
            }
            T::TkTrue | T::TkFalse => push(&mut self.captures, start, end, Kind::Boolean),
            T::TkNil => push(&mut self.captures, start, end, Kind::BuiltinConstant),
            T::TkDots => push(&mut self.captures, start, end, Kind::Constant),
            T::TkLocal | T::TkGlobal => push(&mut self.captures, start, end, Kind::Keyword),
            T::TkBreak
            | T::TkDo
            | T::TkElse
            | T::TkElseIf
            | T::TkEnd
            | T::TkFor
            | T::TkFunction
            | T::TkGoto
            | T::TkIf
            | T::TkIn
            | T::TkRepeat
            | T::TkReturn
            | T::TkThen
            | T::TkUntil
            | T::TkWhile => {
                push(&mut self.captures, start, end, Kind::Control);
            }
            T::TkAnd | T::TkNot | T::TkOr => {
                push(&mut self.captures, start, end, Kind::KeywordOperator);
            }
            T::TkPlus
            | T::TkMinus
            | T::TkMul
            | T::TkDiv
            | T::TkIDiv
            | T::TkConcat
            | T::TkAssign
            | T::TkEq
            | T::TkGe
            | T::TkLe
            | T::TkNe
            | T::TkShl
            | T::TkShr
            | T::TkLt
            | T::TkGt
            | T::TkMod
            | T::TkPow
            | T::TkLen
            | T::TkBitAnd
            | T::TkBitOr
            | T::TkBitXor => {
                push(&mut self.captures, start, end, Kind::Operator);
                if matches!(kind, T::TkLt | T::TkGt)
                    && token
                        .parent()
                        .is_some_and(|node| node.kind().to_syntax() == N::Attribute)
                {
                    push(&mut self.captures, start, end, Kind::Bracket);
                }
            }
            T::TkLeftBracket
            | T::TkRightBracket
            | T::TkLeftParen
            | T::TkRightParen
            | T::TkLeftBrace
            | T::TkRightBrace => {
                push(&mut self.captures, start, end, Kind::Bracket);
                if matches!(kind, T::TkLeftBrace | T::TkRightBrace)
                    && token.parent().is_some_and(|node| {
                        matches!(
                            node.kind().to_syntax(),
                            N::TableArrayExpr | N::TableObjectExpr | N::TableEmptyExpr
                        )
                    })
                {
                    push(&mut self.captures, start, end, Kind::Constructor);
                }
            }
            T::TkSemicolon | T::TkColon | T::TkComma | T::TkDot => {
                push(&mut self.captures, start, end, Kind::Delimiter);
            }
            _ => {}
        }
    }
}

fn name(captures: &mut Vec<Capture>, token: &LuaSyntaxToken) {
    let range = token.text_range();
    let start = u32::from(range.start());
    let end = u32::from(range.end());
    let text = token.text();
    push(captures, start, end, Kind::Variable);
    if text == "self" {
        push(captures, start, end, Kind::SpecialVariable);
    }
    if text.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && text
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
    {
        push(captures, start, end, Kind::Constant);
    }

    let Some(parent) = token.parent() else {
        return;
    };
    let parent_kind = parent.kind().to_syntax();
    let grandparent = parent.parent().map(|node| node.kind().to_syntax());
    match parent_kind {
        N::Attribute => push(captures, start, end, Kind::Attribute),
        N::ParamName => push(captures, start, end, Kind::Parameter),
        N::TableFieldAssign => push(captures, start, end, Kind::Property),
        N::LocalName if grandparent == Some(N::LocalFuncStat) => {
            push(captures, start, end, Kind::FunctionDefinition);
        }
        N::NameExpr if grandparent == Some(N::FuncStat) => {
            push(captures, start, end, Kind::FunctionDefinition);
        }
        N::NameExpr if grandparent.is_some_and(is_call) => {
            push(captures, start, end, Kind::Function);
            if is_builtin(text) {
                push(captures, start, end, Kind::BuiltinFunction);
            }
        }
        N::IndexExpr | N::SafeIndexExpr => {
            let index = parent
                .children_with_tokens()
                .filter_map(|child| child.into_token())
                .find_map(|token| match token.kind().to_token() {
                    T::TkDot => Some(T::TkDot),
                    T::TkColon => Some(T::TkColon),
                    T::TkLeftBracket => Some(T::TkLeftBracket),
                    _ => None,
                });
            match index {
                Some(T::TkDot) => {
                    push(captures, start, end, Kind::Property);
                    if grandparent.is_some_and(is_call) {
                        push(captures, start, end, Kind::Function);
                    } else if grandparent == Some(N::FuncStat) {
                        push(captures, start, end, Kind::FunctionDefinition);
                    }
                }
                Some(T::TkColon) => push(captures, start, end, Kind::Method),
                _ => {}
            }
        }
        _ => {}
    }
}

fn is_call(kind: N) -> bool {
    matches!(
        kind,
        N::CallExpr
            | N::RequireCallExpr
            | N::ErrorCallExpr
            | N::AssertCallExpr
            | N::TypeCallExpr
            | N::SetmetatableCallExpr
    )
}

fn is_builtin(name: &str) -> bool {
    matches!(
        name,
        "assert"
            | "collectgarbage"
            | "dofile"
            | "error"
            | "getfenv"
            | "getmetatable"
            | "ipairs"
            | "load"
            | "loadfile"
            | "loadstring"
            | "module"
            | "next"
            | "pairs"
            | "pcall"
            | "print"
            | "rawequal"
            | "rawget"
            | "rawset"
            | "require"
            | "select"
            | "setfenv"
            | "setmetatable"
            | "tonumber"
            | "tostring"
            | "type"
            | "unpack"
            | "xpcall"
    )
}

fn comment(captures: &mut Vec<Capture>, source: &str, start: u32, end: u32) -> Vec<ByteRange> {
    let text = &source[start as usize..end as usize];
    let bytes = text.as_bytes();
    let mut cursor = 0;
    let mut documentation = Vec::new();
    while cursor < bytes.len() {
        if bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
            continue;
        }
        if !bytes[cursor..].starts_with(b"--") {
            break;
        }
        let begin = cursor;
        cursor += 2;
        if bytes.get(cursor) == Some(&b'[') {
            let mut delimiter_end = cursor + 1;
            while bytes.get(delimiter_end) == Some(&b'=') {
                delimiter_end += 1;
            }
            if bytes.get(delimiter_end) == Some(&b'[') {
                let closing = format!("]{}]", "=".repeat(delimiter_end - cursor - 1));
                cursor = delimiter_end + 1;
                cursor = text[cursor..]
                    .find(&closing)
                    .map_or(bytes.len(), |offset| cursor + offset + closing.len());
                push(
                    captures,
                    start + begin as u32,
                    start + cursor as u32,
                    Kind::Comment,
                );
                continue;
            }
        }
        while cursor < bytes.len() && !matches!(bytes[cursor], b'\r' | b'\n') {
            cursor += 1;
        }
        let range = ByteRange {
            start: start + begin as u32,
            end: start + cursor as u32,
        };
        push(captures, range.start, range.end, Kind::Comment);
        if bytes[begin..cursor].starts_with(b"---") {
            documentation.push(range);
        }
    }
    documentation
}

fn doc_token(captures: &mut Vec<Capture>, token: &LuaSyntaxToken, source: &str, limit: u32) {
    let token_range = token.text_range();
    let start = u32::from(token_range.start());
    let end = u32::from(token_range.end());
    let kind = token.kind().to_token();
    let parent = token.parent().map(|parent| parent.kind().to_syntax());
    match kind {
        T::TkDocStart => {
            if let Some(next) = token.next_token() {
                let next_range = next.text_range();
                if u32::from(next_range.start()) == end && u32::from(next_range.end()) <= limit {
                    push(
                        captures,
                        end - 1,
                        u32::from(next_range.end()),
                        Kind::Keyword,
                    );
                }
            }
        }
        T::TkName => {
            if parent != Some(N::TypeName) || !doc_template(captures, token, source, limit) {
                doc_name(captures, token, parent);
            }
        }
        T::TkDocVisibility => push(captures, start, end, Kind::KeywordModifier),
        T::TkDocKeyOf | T::TkDocExtends | T::TkIn | T::TkAnd | T::TkOr => {
            push(captures, start, end, Kind::KeywordType);
        }
        T::TkLeftParen
        | T::TkRightParen
        | T::TkLeftBracket
        | T::TkRightBracket
        | T::TkLeftBrace
        | T::TkRightBrace => push(captures, start, end, Kind::Bracket),
        T::TkLt | T::TkGt if parent != Some(N::DocVersion) => {
            push(captures, start, end, Kind::Bracket);
        }
        T::TkColon | T::TkComma | T::TkDocQuestion | T::TkDocOr => {
            push(captures, start, end, Kind::Delimiter);
        }
        T::TkDocContinueOr if token.text().starts_with("---|") => {
            push(captures, start + 3, start + 4, Kind::Delimiter);
        }
        T::TkString => {
            push(captures, start, end, Kind::String);
            if parent == Some(N::DocTagModule) {
                push(captures, start, end, Kind::Module);
            }
        }
        T::TkInt | T::TkFloat => push(captures, start, end, Kind::Number),
        T::TkTrue | T::TkFalse => push(captures, start, end, Kind::Boolean),
        T::TkNil => push(captures, start, end, Kind::BuiltinConstant),
        T::TkStringTemplateType => {
            doc_template(captures, token, source, limit);
        }
        _ => {}
    }
}

fn doc_template(
    captures: &mut Vec<Capture>,
    token: &LuaSyntaxToken,
    source: &str,
    limit: u32,
) -> bool {
    let Some(open) = token.text().find('`') else {
        return false;
    };
    let start = u32::from(token.text_range().start()) + open as u32 + 1;
    let Some(rest) = source.get(start as usize..limit as usize) else {
        return false;
    };
    let Some(close) = rest.find('`') else {
        return false;
    };
    push(captures, start, start + close as u32, Kind::String);
    true
}

fn doc_name(captures: &mut Vec<Capture>, token: &LuaSyntaxToken, parent: Option<N>) {
    let range = token.text_range();
    let start = u32::from(range.start());
    let end = u32::from(range.end());
    let text = token.text();
    if parent == Some(N::TypeFun) && matches!(text, "fun" | "async") {
        push(captures, start, end, Kind::KeywordType);
        if text == "fun" {
            push(captures, start, end, Kind::KeywordFunction);
        }
        return;
    }
    push(captures, start, end, Kind::Variable);
    if parent == Some(N::TypeName) {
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
    let role = match parent {
        Some(N::DocTagClass | N::DocTagAlias | N::DocTagEnum) => Some(Kind::TypeDefinition),
        Some(N::DocGenericParameter) => Some(Kind::TypeParameter),
        Some(N::DocTagParam | N::DocTypedParameter) => Some(Kind::DocParameter),
        Some(N::DocTagField) => Some(Kind::DocMember),
        Some(N::DocObjectField) => Some(Kind::Property),
        Some(N::DocTypeFlag) if matches!(text, "exact" | "partial" | "constructor") => {
            Some(Kind::KeywordModifier)
        }
        Some(N::DocTagDiagnostic)
            if matches!(
                text,
                "disable" | "enable" | "disable-next-line" | "disable-line"
            ) =>
        {
            Some(Kind::KeywordDirective)
        }
        Some(N::DocDiagnosticCodeList) => Some(Kind::Constant),
        Some(N::DocAttributeUse | N::DocTagAttributeUse) => Some(Kind::Macro),
        Some(N::DocTagNamespace | N::DocTagUsing) => Some(Kind::Namespace),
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
