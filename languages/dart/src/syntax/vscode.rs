//! Publish ordinary tokens immediately. Only a directive or an interpolated
//! string needs to wait for the closing token before its layers can be emitted.

use lumink_core::{InvalidOutput, VscodeSyntax};
use scope_ids::{Builder, Scopes, scopes};

use super::Projection;
use crate::parser::{
    Binding, Comment, CommentKind, EventKind, Role, Span, TokenKind as T, span_text,
};

lumink_scope_macros::scope_catalog!(crate::syntax::vscode);

pub(crate) struct Vscode<'a> {
    source: &'a str,
    builder: Builder,
    pending: Vec<(Span, Scopes)>,
    directive: bool,
    angles: usize,
    doc_end: Option<u32>,
    fence: usize,
}

impl<'a> Vscode<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        let mut builder = Builder::new();
        builder.push_layer((0..source.len() as u32).into(), scopes!("source.dart"));
        Self {
            source,
            builder,
            pending: Vec::new(),
            directive: false,
            angles: 0,
            doc_end: None,
            fence: 0,
        }
    }

    pub(crate) fn finish(mut self) -> Result<VscodeSyntax, InvalidOutput> {
        if self.directive {
            self.end(0, self.source.len() as u32);
        }
        self.builder.finish(self.source)
    }

    fn layer(&mut self, range: Span, scopes: Scopes) {
        if scopes == scopes!() {
            return;
        }
        if self.pending.is_empty() {
            self.builder.push_layer(range, scopes);
        } else {
            self.pending.push((range, scopes));
        }
    }

    fn open(&mut self, range: Span, scopes: Scopes) -> usize {
        let index = self.pending.len();
        self.pending.push((range, scopes));
        index
    }

    fn declaration(&mut self, mut span: Span, token: T) {
        let scopes = match token {
            T::Of => {
                span.start = self.source[..span.start as usize]
                    .trim_end_matches([' ', '\t'])
                    .len() as u32;
                scopes!("keyword.other.import.dart")
            }
            T::Augment | T::As | T::Show | T::Hide => scopes!("keyword.other.import.dart"),
            T::If => scopes!("keyword.control.dart"),
            T::Semicolon => scopes!("punctuation.terminator.dart"),
            _ => scopes!(),
        };
        self.layer(span, scopes);
        if token == T::Semicolon {
            self.directive = false;
            self.end(0, span.end);
        }
    }

    fn name(&self, role: Role, span: Span, token: T, embedded: bool) -> Scopes {
        let source = self.source.as_bytes();
        match role {
            Role::Annotation => scopes!("storage.type.annotation.dart"),
            _ if class_name(source, span, token) => scopes!("support.class.dart"),
            Role::Call | Role::Method | Role::Declaration(Binding::Function | Binding::Method) => {
                scopes!("entity.name.function.dart")
            }
            _ if token == T::New
                || match source.get(span.end as usize) {
                    Some(b'(') => true,
                    Some(b'<') => role == Role::Declaration(Binding::EnumMember),
                    Some(b'!' | b'?') => source.get(span.end as usize + 1) == Some(&b'('),
                    _ => false,
                } =>
            {
                scopes!("entity.name.function.dart")
            }
            _ if embedded => scopes!("variable.parameter.dart"),
            _ => scopes!(),
        }
    }

    fn operator_name(&mut self, span: Span) {
        match span_text(self.source, span) {
            "[]" => (),
            "[]=" => self.operator((span.end - 1..span.end).into(), "="),
            text => self.operator(span, text),
        }
    }

    // Directives and strings buffer their children until the final span is known.
    #[inline(never)]
    fn nested(&mut self, kind: EventKind, span: Span, token: T, embedded: bool) {
        let scopes = match kind {
            EventKind::String => string_scopes(span_text(self.source, span)),
            EventKind::Escape => scopes!("constant.character.escape.dart"),
            EventKind::Interpolation => return,
            _ if self.directive && !embedded => return self.declaration(span, token),
            EventKind::Boolean | EventKind::Null => scopes!("constant.language.dart"),
            EventKind::Number => scopes!("constant.numeric.dart"),
            EventKind::Name(Role::Declaration(Binding::Operator)) => {
                return self.operator_name(span);
            }
            EventKind::Name(role) => self.name(role, span, token, embedded),
            EventKind::Keyword if embedded => match token {
                T::This | T::Super | T::InterpolatedName => scopes!("variable.language.dart"),
                _ => scopes!("variable.parameter.dart"),
            },
            _ => return,
        };
        self.layer(span, scopes);
    }

    #[inline(never)]
    fn contextual(&mut self, event: EventKind, mut span: Span, token: T) {
        if let EventKind::Name(role) = event {
            if role == Role::Declaration(Binding::Operator) {
                return self.operator_name(span);
            }
            return self.layer(span, self.name(role, span, token, false));
        }
        let scopes = match token {
            T::Error => scopes!("invalid.illegal.dart"),
            T::InterpolatedName => scopes!("variable.language.dart"),
            T::Function => scopes!("support.class.dart"),
            T::Augment => scopes!("storage.modifier.dart"),
            T::Identifier => scopes!("keyword.declaration.dart"),
            T::Out | T::Inout | T::Underscore => scopes!("keyword.control.dart"),
            T::String => string_scopes(span_text(self.source, span)),
            T::Import | T::Library | T::Part | T::Export => {
                if span.start == 0 || self.source.as_bytes()[span.start as usize - 1] == b'\n' {
                    self.directive = true;
                    self.open(span, scopes!("meta.declaration.dart"));
                    return self.layer(span, scopes!("keyword.other.import.dart"));
                }
                scopes!("keyword.control.dart")
            }
            T::Type => {
                let prefix = self.source[..span.start as usize].trim_end_matches([' ', '\t']);
                if prefix.ends_with("extension") {
                    span.start = prefix.len() as u32;
                }
                scopes!("keyword.declaration.dart")
            }
            _ => return self.operator(span, span_text(self.source, span)),
        };
        self.builder.push_layer(span, scopes);
    }

    fn punctuation(&mut self, token: T, assigned: Option<EventKind>) -> Option<Scopes> {
        Some(match token {
            T::Lt | T::Gt if assigned == Some(EventKind::Bracket) => {
                if token == T::Lt {
                    self.angles += 1;
                } else {
                    self.angles = self.angles.saturating_sub(1);
                }
                scopes!("other.source.dart")
            }
            T::Lt | T::Gt => scopes!("keyword.operator.comparison.dart"),
            T::Comma | T::Question if self.angles != 0 => scopes!(),
            T::Comma => scopes!("punctuation.comma.dart"),
            T::Question => scopes!("keyword.operator.ternary.dart"),
            _ => return None,
        })
    }

    fn operator(&mut self, span: Span, text: &str) {
        let scopes = match text {
            "?." | "?.." => {
                self.layer(
                    (span.start..span.start + 1).into(),
                    scopes!("keyword.operator.ternary.dart"),
                );
                return self.layer(
                    (span.start + 1..span.end).into(),
                    scopes!("punctuation.dot.dart"),
                );
            }
            ".." | "..." => scopes!("punctuation.dot.dart"),
            "?" | "??" | ":" => scopes!("keyword.operator.ternary.dart"),
            "~" | "|" | "&" | "^" | "<<" | ">>" | ">>>" => scopes!("keyword.operator.bitwise.dart"),
            "|=" | "&=" | "^=" | "<<=" | ">>=" | ">>>=" => {
                scopes!("keyword.operator.assignment.bitwise.dart")
            }
            "=>" => scopes!("keyword.operator.closure.dart"),
            "==" | "!=" | "<" | "<=" | ">" | ">=" => scopes!("keyword.operator.comparison.dart"),
            "+=" | "-=" | "*=" | "/=" | "%=" | "~/=" => {
                scopes!("keyword.operator.assignment.arithmetic.dart")
            }
            "=" | "??=" => scopes!("keyword.operator.assignment.dart"),
            "++" | "--" => scopes!("keyword.operator.increment-decrement.dart"),
            "+" | "-" | "*" | "/" | "~/" | "%" => scopes!("keyword.operator.arithmetic.dart"),
            "!" | "&&" | "||" => scopes!("keyword.operator.logical.dart"),
            _ => scopes!("keyword.operator.dart"),
        };
        self.layer(span, scopes);
    }

    fn documentation(&mut self, span: Span) {
        let body = span_text(self.source, span);
        let text = &body[3..];
        let trimmed = text.trim_start();
        let ticks = trimmed.bytes().take_while(|b| *b == b'`').count();
        if self.fence > 0 {
            if ticks >= self.fence {
                self.fence = 0;
            } else if !trimmed.is_empty() {
                let start = span.end - trimmed.len() as u32;
                self.layer(
                    (start..span.end).into(),
                    scopes!("variable.other.source.dart"),
                );
            }
            return;
        }
        if ticks >= 3 {
            self.fence = ticks;
            return;
        }
        let mut pos = 3;
        let mut links = true;
        while let Some(offset) = marker(&body.as_bytes()[pos..]) {
            let start = pos + offset;
            pos = start + 1;
            let code = body.as_bytes()[start] == b'`';
            if !code && !links {
                continue;
            }
            let Some(end) = body[pos..].find(if code { '`' } else { ']' }) else {
                if !code {
                    links = false;
                }
                continue;
            };
            pos += end + 1;
            let scopes = if code {
                scopes!("variable.other.source.dart")
            } else {
                scopes!("variable.name.source.dart")
            };
            self.layer(
                (span.start + start as u32..span.start + pos as u32).into(),
                scopes,
            );
        }
    }
}

fn marker(bytes: &[u8]) -> Option<usize> {
    let is_marker = |byte| matches!(byte, b'[' | b'`');
    let (blocks, _) = bytes.as_chunks::<16>();
    let start = blocks
        .iter()
        .take_while(|block| block.map(is_marker) == [false; 16])
        .count()
        * 16;
    bytes[start..]
        .iter()
        .position(|&byte| is_marker(byte))
        .map(|offset| start + offset)
}

fn string_scopes(text: &str) -> Scopes {
    let raw = text.starts_with('r');
    let quoted = text.strip_prefix('r').unwrap_or(text);
    let single = quoted.starts_with('\'');
    let triple = quoted.starts_with("'''") || quoted.starts_with("\"\"\"");
    match (raw, triple, single) {
        (true, true, true) => scopes!("string.quoted.triple.single.dart"),
        (true, true, false) => scopes!("string.quoted.triple.double.dart"),
        (true, false, true) => scopes!("string.quoted.single.dart"),
        (true, false, false) => scopes!("string.quoted.double.dart"),
        (false, true, true) => scopes!("string.interpolated.triple.single.dart"),
        (false, true, false) => scopes!("string.interpolated.triple.double.dart"),
        (false, false, true) => scopes!("string.interpolated.single.dart"),
        (false, false, false) => scopes!("string.interpolated.double.dart"),
    }
}

const LEXICAL: [Option<Scopes>; 256] = token_table! {
    Some(scopes!("keyword.control.dart"));
    This | Super => Some(scopes!("variable.language.dart")),
    Dynamic => Some(scopes!("support.class.dart")),
    Var | Void => Some(scopes!("storage.type.primitive.dart")),
    As => Some(scopes!("keyword.cast.dart")),
    Try | On | Catch | Finally | Throw | Rethrow => Some(scopes!("keyword.control.catch-exception.dart")),
    New => Some(scopes!("keyword.new.dart")),
    Return => Some(scopes!("keyword.control.return.dart")),
    Abstract | Sealed | Base | Interface | Class | Enum | Extends | Extension | External
        | Factory | Implements | Get | Set | Mixin | Operator | Typedef
        | With | Covariant => Some(scopes!("keyword.declaration.dart")),
    Static | Final | Const | Required | Late => Some(scopes!("storage.modifier.dart")),
    Is => Some(scopes!("keyword.operator.dart")),
    True | False | Null => Some(scopes!("constant.language.dart")),
    Number => Some(scopes!("constant.numeric.dart")),
    Escape => Some(scopes!("constant.character.escape.dart")),
    Semicolon => Some(scopes!("punctuation.terminator.dart")),
    Dot | Cascade => Some(scopes!("punctuation.dot.dart")),
    Colon => Some(scopes!("keyword.operator.ternary.dart")),
    At => Some(scopes!("storage.type.annotation.dart")),
    Eq => Some(scopes!("keyword.operator.assignment.dart")),
    Arrow => Some(scopes!("keyword.operator.closure.dart")),
    EqEq | NotEq => Some(scopes!("keyword.operator.comparison.dart")),
    Bang | And | Or => Some(scopes!("keyword.operator.logical.dart")),
    Star => Some(scopes!("keyword.operator.arithmetic.dart")),
    LParen | RParen | LBracket | RBracket | LBrace | RBrace | Hash
        | Dollar | InterpolationStart | InterpolationEnd => Some(scopes!()),
    Identifier | Function | Out | Inout | Underscore | Augment | InterpolatedName | Error
        | String | Type | Import | Library | Part | Export | Lt | Gt | Comma
        | Question | NullDot | NullCascade | OtherOperator => None,
};

#[inline]
fn class_name(bytes: &[u8], span: Span, token: T) -> bool {
    let start = span.start as usize;
    let end = span.end as usize;
    match bytes[start] {
        b'A'..=b'Z' => true,
        b'_' | b'$' => bytes[start + 1..end]
            .iter()
            .find(|b| !matches!(b, b'_' | b'$'))
            .is_some_and(u8::is_ascii_uppercase),
        b'i' => &bytes[start..end] == b"int",
        b'n' => &bytes[start..end] == b"num",
        b'b' => &bytes[start..end] == b"bool",
        b'd' => token == T::Dynamic || &bytes[start..end] == b"double",
        _ => false,
    }
}

impl Projection for Vscode<'_> {
    fn reserve(&mut self, tokens: usize) {
        self.builder.reserve_layers(tokens / 2);
    }

    fn comment(&mut self, comment: Comment) {
        let mut span = comment.span;
        let scopes = match comment.kind {
            CommentKind::ScriptTag => scopes!("meta.preprocessor.script.dart"),
            CommentKind::Line => scopes!("comment.line.double-slash.dart"),
            CommentKind::DocumentationBlock if span_text(self.source, span) == "/**/" => scopes!(
                "comment.block.empty.dart",
                "punctuation.definition.comment.dart"
            ),
            CommentKind::Block => scopes!("comment.block.dart"),
            CommentKind::DocumentationLine => {
                if let Some(end) = self.doc_end {
                    let gap = &self.source[end as usize..span.start as usize];
                    if gap
                        .strip_prefix("\r\n")
                        .or_else(|| gap.strip_prefix('\n'))
                        .is_some_and(|s| s.bytes().all(|b| matches!(b, b' ' | b'\t')))
                    {
                        span.start = end;
                    } else {
                        self.fence = 0;
                    }
                }
                self.doc_end = Some(span.end);
                self.layer(span, scopes!("comment.block.documentation.dart"));
                self.documentation(comment.span);
                return;
            }
            CommentKind::DocumentationBlock => scopes!("comment.block.documentation.dart"),
        };
        self.layer(span, scopes);
        if comment.kind.is_block() {
            for range in nested_comments(self.source, span) {
                self.layer(range, scopes!("comment.block.dart"));
            }
        }
    }

    fn buffered(&self, _: bool) -> bool {
        // Both directives and open strings already have a pending layer.
        !self.pending.is_empty()
    }

    #[inline]
    fn simple(&mut self, token: T, span: Span, assigned: Option<EventKind>) -> bool {
        let scopes = match assigned {
            Some(EventKind::Name(Role::Declaration(Binding::Operator))) => return false,
            Some(EventKind::Name(role)) => self.name(role, span, token, false),
            Some(EventKind::Error) => scopes!("invalid.illegal.dart"),
            _ => match LEXICAL[token as usize].or_else(|| self.punctuation(token, assigned)) {
                Some(scopes) => scopes,
                None => return false,
            },
        };
        self.builder.push_layer(span, scopes);
        true
    }

    fn leaf(&mut self, kind: EventKind, span: Span, token: T, embedded: bool) {
        if !self.pending.is_empty() {
            self.nested(kind, span, token, embedded);
        } else {
            self.contextual(kind, span, token);
        }
    }

    fn string(&mut self, span: Span) -> usize {
        self.open(span, string_scopes(span_text(self.source, span)))
    }

    fn interpolation(&mut self, span: Span) -> usize {
        self.open(span, scopes!("meta.embedded.expression.dart"))
    }

    fn end(&mut self, index: usize, end: u32) {
        self.pending[index].0.end = end;
        if index == 0 {
            for (range, scopes) in self.pending.drain(..) {
                self.builder.push_layer(range, scopes);
            }
        }
    }

    fn shorthand(&mut self, span: Span) {
        self.layer(span, scopes!("variable.parameter.dart"));
    }
}

fn nested_comments(source: &str, span: Span) -> Vec<Span> {
    // Parser events are disjoint. TextMate stacks a scope for each opener,
    // in source order, even when the outer comment ends at EOF.
    let text = span_text(source, span);
    let Some(first) = text[2..].find("/*") else {
        return Vec::new();
    };
    let mut ranges: Vec<Span> = Vec::new();
    let mut open = Vec::new();
    let mut pos = first + 2;
    let bytes = text.as_bytes();
    while pos + 1 < bytes.len() {
        match (bytes[pos], bytes[pos + 1]) {
            (b'/', b'*') => {
                open.push(ranges.len());
                ranges.push((span.start + pos as u32..span.end).into());
            }
            (b'*', b'/') => {
                let Some(index) = open.pop() else { break };
                ranges[index].end = span.start + pos as u32 + 2;
            }
            _ => {
                pos += 1;
                continue;
            }
        }
        pos += 2;
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumink_core::{Language, Mode, TokenStreams};

    fn syntax(source: &str) -> VscodeSyntax {
        let TokenStreams::Vscode { syntax, .. } = crate::Dart
            .collect_vscode_tokens(source, Mode::SyntaxOnly)
            .unwrap()
            .unwrap()
        else {
            unreachable!();
        };
        syntax
    }

    #[test]
    fn empty_block_has_its_own_scope() {
        let syntax = syntax("/**/");
        let (_, stack) = syntax.runs().next().unwrap();
        assert_eq!(
            stack.to_vec(),
            [
                "source.dart",
                "comment.block.empty.dart",
                "punctuation.definition.comment.dart"
            ]
        );
    }

    #[test]
    fn nested_interpolation_restores_the_enclosing_string() {
        let source = r#"'${"$x"}π' 'next'"#;
        let syntax = syntax(source);
        let stack = |text: &str| {
            syntax
                .runs()
                .find(|(range, _)| span_text(source, *range).contains(text))
                .unwrap()
                .1
        };
        assert_eq!(
            stack("x").to_vec(),
            [
                "source.dart",
                "string.interpolated.single.dart",
                "meta.embedded.expression.dart",
                "string.interpolated.double.dart",
                "meta.embedded.expression.dart",
                "variable.parameter.dart",
            ]
        );
        assert_eq!(
            stack("π").to_vec(),
            ["source.dart", "string.interpolated.single.dart"]
        );
        assert_eq!(stack(" ").to_vec(), ["source.dart"]);
    }

    #[test]
    fn nested_comment_layers_follow_openers_and_extend_to_eof() {
        let source = "π /* outer /* a /* b */ */ /* c";
        let span = (3..source.len() as u32).into();
        let layers = nested_comments(source, span)
            .into_iter()
            .map(|range| span_text(source, range))
            .collect::<Vec<_>>();
        assert_eq!(layers, ["/* a /* b */ */", "/* b */", "/* c"]);
    }
}
