//! Syntax roles follow Zed's Go query; names are specialized by grammar context.

use lumink_core::{ByteRange, Capture, CaptureId};
use lumink_parser_go::token::{TokenGroup, TokenKind};
use lumink_parser_go::{NameRole as Role, Token, span_text};

use crate::semantic::Kind;

// Reference: Zed e231594b6b8818ea8d668ee2eb73e1fb09300654,
// crates/grammars/src/go/highlights.scm. The independent query is exercised in
// tests/conformance/zed_conformance.rs. Builtin spellings additionally require binding evidence.
pub(super) const CAPTURE_NAMES: &[&str] = &[
    "variable",
    "type",
    "type.definition",
    "type.builtin",
    "property",
    "namespace",
    "label",
    "function.call",
    "function.method.call",
    "function.builtin",
    "function",
    "function.method",
    "punctuation.delimiter",
    "punctuation.bracket",
    "operator",
    "keyword",
    "keyword.control",
    "string",
    "string.escape",
    "number",
    "constant",
    "boolean",
    "constant.builtin",
    "comment",
    "preproc",
];

#[derive(Clone, Copy)]
#[repr(u8)]
enum CaptureKind {
    Variable,
    Type,
    TypeDefinition,
    BuiltinType,
    Property,
    Namespace,
    Label,
    FunctionCall,
    MethodCall,
    BuiltinFunction,
    Function,
    Method,
    Delimiter,
    Bracket,
    Operator,
    Keyword,
    Control,
    String,
    Escape,
    Number,
    Constant,
    Boolean,
    BuiltinConstant,
    Comment,
    Preprocessor,
}

#[derive(Clone, Copy)]
struct CapturePair {
    base: Option<CaptureKind>,
    overlay: Option<CaptureKind>,
}

impl CapturePair {
    const fn plain(base: CaptureKind) -> Self {
        Self {
            base: Some(base),
            overlay: None,
        }
    }

    const fn with(base: CaptureKind, overlay: CaptureKind) -> Self {
        Self {
            base: Some(base),
            overlay: Some(overlay),
        }
    }
}

#[derive(Default)]
pub(super) struct Projection {
    captures: Vec<Capture>,
}

const fn name_captures(role: Role) -> CapturePair {
    use CaptureKind as C;
    match role {
        Role::Package | Role::Import | Role::Qualifier => CapturePair::plain(C::Namespace),
        Role::BlankImport => CapturePair {
            base: None,
            overlay: None,
        },
        Role::Type => CapturePair::plain(C::Type),
        Role::TypeDefinition => CapturePair::with(C::Type, C::TypeDefinition),
        Role::TypeParameter => CapturePair::with(C::Variable, C::Type),
        Role::Constant => CapturePair::with(C::Variable, C::Constant),
        Role::Label => CapturePair::plain(C::Label),
        Role::Function => CapturePair::with(C::Variable, C::Function),
        Role::Method | Role::InterfaceMethod => CapturePair::with(C::Property, C::Method),
        Role::Property | Role::Field => CapturePair::plain(C::Property),
        Role::Key => CapturePair::with(C::Variable, C::Property),
        Role::Call => CapturePair::with(C::Variable, C::FunctionCall),
        Role::MethodCall => CapturePair::with(C::Property, C::MethodCall),
        Role::Variable | Role::Receiver | Role::Parameter | Role::Assignment => {
            CapturePair::plain(C::Variable)
        }
    }
}

const fn lexical_captures(kind: TokenKind) -> CapturePair {
    use TokenKind::*;
    let base = match kind {
        Invalid => {
            return CapturePair {
                base: None,
                overlay: None,
            };
        }
        Comment => CaptureKind::Comment,
        Ident => CaptureKind::Variable,
        String | Rune => CaptureKind::String,
        Integer | Float | Imag => CaptureKind::Number,
        Break | Case | Continue | Default | Defer | Else | Fallthrough | For | Go | Goto | If
        | Range | Return | Select | Switch => CaptureKind::Control,
        ParenLeft | ParenRight | BraceLeft | BraceRight | BracketLeft | BracketRight => {
            CaptureKind::Bracket
        }
        Comma | Colon | Dot | Semicolon => CaptureKind::Delimiter,
        _ => match kind.group() {
            TokenGroup::Keyword(_) => CaptureKind::Keyword,
            TokenGroup::Operator(_) => CaptureKind::Operator,
            _ => unreachable!(),
        },
    };
    CapturePair::plain(base)
}

// Terminals and name roles occupy disjoint regions of one lookup table.
// The projection only needs a second pass over text for directives, escapes
// and names whose builtin identity has been proven by the semantic pass.
const TERMINALS: usize = TokenKind::ALL.len();
const CAPTURES: [CapturePair; TERMINALS + Role::ALL.len()] = {
    let mut table = [CapturePair::plain(CaptureKind::Variable); TERMINALS + Role::ALL.len()];
    let mut i = 0;
    while i < TERMINALS {
        table[i] = lexical_captures(TokenKind::ALL[i]);
        i += 1;
    }
    i = 0;
    while i < Role::ALL.len() {
        table[TERMINALS + i] = name_captures(Role::ALL[i]);
        i += 1;
    }
    table
};

impl Projection {
    pub(super) fn begin_tokens(&mut self, token_count: usize) {
        // Most tokens produce one capture. Leave room for name overlays and escapes.
        self.captures.reserve_exact(token_count + token_count / 8);
    }

    #[inline(always)]
    pub(super) fn token(&mut self, source: &str, token: &Token, builtin: Option<Kind>) {
        let (start, end) = (token.span.start, token.span.end);
        let index = if token.kind == TokenKind::Ident {
            TERMINALS + token.structural_role.unwrap_or(Role::Variable) as usize
        } else {
            token.kind as usize
        };
        let role = CAPTURES[index];
        // A resolved builtin replaces both captures, including the property
        // overlay that an unresolved composite literal key normally gets.
        let role = if builtin == Some(Kind::Variable) {
            match span_text(source, token.span) {
                "true" | "false" => CapturePair::plain(CaptureKind::Boolean),
                "nil" | "iota" => CapturePair::plain(CaptureKind::BuiltinConstant),
                _ => role,
            }
        } else {
            role
        };
        let Some(base) = role.base else { return };
        push(&mut self.captures, start, end, base);
        if let Some(overlay) = role.overlay {
            push(&mut self.captures, start, end, overlay);
        }
        match base {
            CaptureKind::Comment => {
                let text = &source.as_bytes()[start as usize..end as usize];
                if text.starts_with(b"//go:") || text.starts_with(b"// +build") {
                    push(&mut self.captures, start, end, CaptureKind::Preprocessor);
                }
            }
            CaptureKind::String if !token.recovered => {
                let text = &source.as_bytes()[start as usize..end as usize];
                if !text.starts_with(b"`") {
                    escapes(&mut self.captures, start, text);
                }
            }
            CaptureKind::Type if builtin == Some(Kind::Type) => {
                push(&mut self.captures, start, end, CaptureKind::BuiltinType);
            }
            _ if builtin == Some(Kind::Function)
                && matches!(role.overlay, Some(CaptureKind::FunctionCall)) =>
            {
                push(&mut self.captures, start, end, CaptureKind::BuiltinFunction);
            }
            _ => {}
        }
    }

    pub(super) fn finish(self) -> Vec<Capture> {
        self.captures
    }
}

fn push(captures: &mut Vec<Capture>, start: u32, end: u32, kind: CaptureKind) {
    debug_assert!(start < end);
    captures.push(Capture {
        range: ByteRange { start, end },
        kind: CaptureId(kind as u32),
    });
}

fn escapes(captures: &mut Vec<Capture>, start: u32, bytes: &[u8]) {
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'\\' {
            cursor += 1;
            continue;
        }
        // The scanner already validates Go's fixed-width escape forms.
        let length = match bytes.get(cursor + 1) {
            Some(b'x') => 4,
            Some(b'u') => 6,
            Some(b'U') => 10,
            Some(b'0'..=b'7') => 4,
            Some(_) => 2,
            None => break,
        };
        let end = (cursor + length).min(bytes.len());
        push(
            captures,
            start + cursor as u32,
            start + end as u32,
            CaptureKind::Escape,
        );
        cursor = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_name_roles_preserve_lexical_defaults_and_unicode_ranges() {
        let source = "package 示例\nfunc 问候(value string) { _ = len(value) }\n";
        let parsed = lumink_parser_go::collect(source, Default::default()).unwrap();
        let mut projection = Projection::default();
        for mut token in parsed.tokens {
            token.structural_role = None;
            projection.token(source, &token, None);
        }
        let captures = projection.finish();
        let function_start = source.find("问候").unwrap() as u32;
        assert!(captures.iter().any(|capture| {
            capture.range == (function_start..function_start + "问候".len() as u32).into()
                && CAPTURE_NAMES[capture.kind.0 as usize] == "variable"
        }));
        assert!(!captures.iter().any(|capture| {
            matches!(
                CAPTURE_NAMES[capture.kind.0 as usize],
                "function" | "function.call" | "type"
            )
        }));
    }
}
