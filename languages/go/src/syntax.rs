//! Use the grammatical role of each name to choose its Zed capture.

use lumink_core::{ByteRange, Capture, CaptureId};
use lumink_parser_go::token::{TokenGroup, TokenKind};
use lumink_parser_go::{NameRole as Role, Token};

use crate::collect::{builtin_function, builtin_type};
use crate::semantic::{Facts, Kind};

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
enum NameCaptures {
    Skip,
    One(CaptureKind),
    Two(CaptureKind, CaptureKind),
    Three(CaptureKind, CaptureKind, CaptureKind),
}

const fn name_captures(role: Role) -> NameCaptures {
    use CaptureKind as C;
    match role {
        Role::Package | Role::Import | Role::Qualifier => NameCaptures::One(C::Namespace),
        Role::BlankImport => NameCaptures::Skip,
        Role::Type => NameCaptures::One(C::Type),
        Role::TypeDefinition => NameCaptures::Two(C::Type, C::TypeDefinition),
        Role::TypeParameter => NameCaptures::Two(C::Variable, C::Type),
        Role::Constant => NameCaptures::Two(C::Variable, C::Constant),
        Role::Label => NameCaptures::One(C::Label),
        Role::Function => NameCaptures::Two(C::Variable, C::Function),
        Role::Method | Role::InterfaceMethod => NameCaptures::Two(C::Property, C::Method),
        Role::Property | Role::Field => NameCaptures::One(C::Property),
        Role::Key => NameCaptures::Two(C::Variable, C::Property),
        Role::Call => NameCaptures::Two(C::Variable, C::FunctionCall),
        Role::MethodCall => NameCaptures::Two(C::Property, C::MethodCall),
        Role::Variable | Role::Receiver | Role::Parameter | Role::Assignment => {
            NameCaptures::One(C::Variable)
        }
    }
}

const fn lexical_capture(kind: TokenKind) -> Option<CaptureKind> {
    use TokenKind::*;
    Some(match kind {
        Ident | Invalid | Comment | Rune | String => return None,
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
    })
}

// Only names, directives and escapes need to inspect the source.
const LEXICAL: [Option<CaptureKind>; TokenKind::ALL.len()] = {
    let mut table = [None; TokenKind::ALL.len()];
    let mut i = 0;
    while i < table.len() {
        table[i] = lexical_capture(TokenKind::ALL[i]);
        i += 1;
    }
    table
};

const NAMES: [NameCaptures; Role::ALL.len()] = {
    let mut table = [NameCaptures::One(CaptureKind::Variable); Role::ALL.len()];
    let mut i = 0;
    while i < table.len() {
        table[i] = name_captures(Role::ALL[i]);
        i += 1;
    }
    table
};

pub(super) fn project(source: &str, tokens: &[Token], facts: Option<&Facts>) -> Vec<Capture> {
    use CaptureKind as C;
    use NameCaptures::*;
    const BUILTIN_CALL: NameCaptures = Three(C::Variable, C::FunctionCall, C::BuiltinFunction);
    const BUILTIN_TYPE: NameCaptures = Two(C::Type, C::BuiltinType);

    // A constant replaces both captures, including a key's property overlay.
    // A builtin type or call retains its grammatical captures.
    if let Some(facts) = facts {
        project_with(source, tokens, |id, role, token| match facts.builtin(id) {
            Some(Kind::Variable) if let Some(kind) = constant(source, token) => One(kind),
            Some(Kind::Type) if role == Role::Type => BUILTIN_TYPE,
            Some(Kind::Type) if role == Role::TypeDefinition => {
                Three(C::Type, C::TypeDefinition, C::BuiltinType)
            }
            Some(Kind::Function) if role == Role::Call => BUILTIN_CALL,
            _ => NAMES[role as usize],
        })
    } else {
        // Without binding information, only the corresponding grammatical
        // role permits a spelling match.
        project_with(source, tokens, |_, role, token| {
            let text = || &source.as_bytes()[token.span.start as usize..token.span.end as usize];
            match role {
                Role::Variable => One(constant(source, token).unwrap_or(C::Variable)),
                Role::Key if let Some(kind) = constant(source, token) => One(kind),
                Role::Type if builtin_type(text()).is_some() => BUILTIN_TYPE,
                Role::Call if builtin_function(text()) => BUILTIN_CALL,
                _ => NAMES[role as usize],
            }
        })
    }
}

#[inline(never)]
fn project_with(
    source: &str,
    tokens: &[Token],
    name: impl Fn(usize, Role, &Token) -> NameCaptures,
) -> Vec<Capture> {
    // Most tokens produce one capture. Leave room for name overlays and escapes.
    let mut captures = Vec::with_capacity(tokens.len() + tokens.len() / 4);
    for (id, token) in tokens.iter().enumerate() {
        let (start, end) = (token.span.start, token.span.end);
        if token.kind == TokenKind::Ident {
            let role = token.structural_role.unwrap_or(Role::Variable);
            let capture = |kind: CaptureKind| Capture {
                range: token.span,
                kind: CaptureId(kind as u32),
            };
            match name(id, role, token) {
                NameCaptures::Skip => {}
                NameCaptures::One(a) => captures.push(capture(a)),
                NameCaptures::Two(a, b) => captures.extend([a, b].map(capture)),
                NameCaptures::Three(a, b, c) => captures.extend([a, b, c].map(capture)),
            }
            continue;
        }
        if let Some(kind) = LEXICAL[token.kind as usize] {
            push(&mut captures, start, end, kind);
            continue;
        }
        let text = || &source.as_bytes()[start as usize..end as usize];
        match token.kind {
            TokenKind::Comment => {
                push(&mut captures, start, end, CaptureKind::Comment);
                let text = text();
                if text.starts_with(b"//go:") || text.starts_with(b"// +build") {
                    push(&mut captures, start, end, CaptureKind::Preprocessor);
                }
            }
            TokenKind::String | TokenKind::Rune => {
                push(&mut captures, start, end, CaptureKind::String);
                if !token.recovered && !text().starts_with(b"`") {
                    escapes(&mut captures, start, text());
                }
            }
            _ => {}
        }
    }
    captures
}

fn push(captures: &mut Vec<Capture>, start: u32, end: u32, kind: CaptureKind) {
    debug_assert!(start < end);
    captures.push(Capture {
        range: ByteRange { start, end },
        kind: CaptureId(kind as u32),
    });
}

#[inline]
fn constant(source: &str, token: &Token) -> Option<CaptureKind> {
    let (start, end) = (token.span.start, token.span.end);
    if !(3..=5).contains(&(end - start)) {
        return None;
    }
    match &source.as_bytes()[start as usize..end as usize] {
        b"true" | b"false" => Some(CaptureKind::Boolean),
        b"nil" | b"iota" => Some(CaptureKind::BuiltinConstant),
        _ => None,
    }
}

#[inline(never)]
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
        let mut parsed = lumink_parser_go::collect(source, Default::default()).unwrap();
        for token in &mut parsed.tokens {
            token.structural_role = None;
        }
        let captures = project(source, &parsed.tokens, None);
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
