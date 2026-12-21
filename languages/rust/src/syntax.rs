//! Syntax roles from parser events, independent of name resolution.

use lumink_core::{ByteRange, Capture, CaptureId};
use ra_ap_syntax::{Edition, SyntaxKind, T};

use crate::collect::{Input, Sink};
use crate::literal::Literal;

vocabulary!(Kind, pub(super) CAPTURE_NAMES, {
    Variable => "variable",
    Type => "type",
    BuiltinType => "type.builtin",
    SelfValue => "variable.special",
    Property => "property",
    Interface => "type.interface",
    Function => "function",
    Method => "function.method",
    FunctionDefinition => "function.definition",
    Macro => "function.special",
    MacroDefinition => "function.special.definition",
    Constant => "constant",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Special => "punctuation.special",
    Keyword => "keyword",
    Control => "keyword.control",
    String => "string",
    Escape => "string.escape",
    Number => "number",
    Boolean => "boolean",
    Comment => "comment",
    DocComment => "comment.doc",
    Lifetime => "lifetime",
    Parameter => "variable.parameter",
    Attribute => "attribute",
    Operator => "operator",
});

// Only the outermost attribute argument list treats keys as attributes.
#[derive(Clone, Copy, Default, PartialEq)]
enum Attribute {
    #[default]
    Outside,
    Path,
    Arguments,
    Nested,
}

#[derive(Clone, Copy, Default)]
struct Context {
    type_role: Option<Kind>,
    attribute: Attribute,
    parameter: bool,
    token_tree: bool,
    macro_definition: bool,
    has_colon: bool,
}

impl Context {
    fn enter(mut self, kind: SyntaxKind) -> Self {
        self.has_colon = false;
        match kind {
            SyntaxKind::ATTR => self.attribute = Attribute::Path,
            SyntaxKind::TOKEN_TREE => {
                self.token_tree = true;
                self.attribute = match self.attribute {
                    Attribute::Outside => Attribute::Outside,
                    Attribute::Path => Attribute::Arguments,
                    Attribute::Arguments | Attribute::Nested => Attribute::Nested,
                };
            }
            SyntaxKind::MACRO_RULES | SyntaxKind::MACRO_DEF => self.macro_definition = true,
            SyntaxKind::PARAM => self.parameter = true,
            SyntaxKind::PATH_TYPE if self.type_role.is_none() => self.type_role = Some(Kind::Type),
            SyntaxKind::GENERIC_ARG_LIST => self.type_role = Some(Kind::Type),
            SyntaxKind::PARENTHESIZED_ARG_LIST | SyntaxKind::RET_TYPE => {
                self.type_role = Some(Kind::Type)
            }
            SyntaxKind::TYPE_BOUND => self.type_role = Some(Kind::Interface),
            _ => {}
        }
        self
    }
}

// Each frame holds the inherited roles and the state of this node's direct children.
type Path = [(SyntaxKind, Context)];

pub(super) fn collect(input: Input<'_>) -> Vec<Capture> {
    let mut collector = Collector {
        source: input.source,
        captures: Vec::new(),
        path: Vec::new(),
        previous: [SyntaxKind::EOF; 3],
    };
    input.walk(&mut collector);
    collector.captures
}

struct Collector<'s> {
    source: &'s str,
    captures: Vec<Capture>,
    path: Vec<(SyntaxKind, Context)>,
    previous: [SyntaxKind; 3],
}

impl Sink for Collector<'_> {
    fn reserve(&mut self, tokens: usize) {
        self.captures.reserve(tokens);
    }

    fn enter(&mut self, kind: SyntaxKind) {
        let outer = self
            .path
            .last()
            .map_or(Context::default(), |&(_, context)| context);
        self.path.push((kind, outer.enter(kind)));
    }

    fn exit(&mut self) {
        self.path.pop();
    }

    fn token(&mut self, kind: SyntaxKind, range: ByteRange) {
        if kind == SyntaxKind::WHITESPACE {
            return;
        }
        // In both record patterns and expressions a direct colon precedes
        // the value. A colon inside an attribute or a nested path doesn't count.
        if kind == T![:]
            && let Some((SyntaxKind::RECORD_EXPR_FIELD | SyntaxKind::RECORD_PAT_FIELD, context)) =
                self.path.last_mut()
        {
            context.has_colon = true;
        }
        let token = Token {
            kind,
            source: self.source,
            range,
        };
        if let Some(role) = classify(token, &self.path, self.previous) {
            push(&mut self.captures, range, role);
            if matches!(role, Kind::String) {
                add_escapes(&mut self.captures, kind, token.text(), range.start);
            }
        }
        if !kind.is_trivia() {
            self.previous = [self.previous[1], self.previous[2], kind];
        }
    }
}

#[derive(Clone, Copy)]
struct Token<'s> {
    kind: SyntaxKind,
    source: &'s str,
    range: ByteRange,
}

impl<'s> Token<'s> {
    fn text(self) -> &'s str {
        &self.source[self.range.start as usize..self.range.end as usize]
    }

    // Within a token tree the parser emits each colon separately.
    fn adjacent_colon(self) -> bool {
        self.source.as_bytes().get(self.range.end as usize) == Some(&b':')
            || self.source[..self.range.start as usize].ends_with(':')
    }
}

fn classify(token: Token<'_>, path: &Path, previous: [SyntaxKind; 3]) -> Option<Kind> {
    use SyntaxKind::{
        BYTE, BYTE_STRING, C_STRING, CHAR, COMMENT, FLOAT_NUMBER, IDENT, INT_NUMBER,
        LIFETIME_IDENT, STRING,
    };
    let kind = token.kind;
    let (&(parent, context), ancestors) = path.split_last()?;
    match kind {
        COMMENT => return Some(Kind::Comment),
        SyntaxKind::INNER_DOC_COMMENT | SyntaxKind::OUTER_DOC_COMMENT => {
            return Some(Kind::DocComment);
        }
        STRING | BYTE_STRING | C_STRING | CHAR | BYTE => return Some(Kind::String),
        INT_NUMBER | FLOAT_NUMBER => return Some(Kind::Number),
        LIFETIME_IDENT => return Some(Kind::Lifetime),
        T![true] | T![false] => return Some(Kind::Boolean),
        T![self] => return Some(Kind::SelfValue),
        T![Self] => return Some(Kind::Type),
        _ => {}
    }
    if context.attribute != Attribute::Outside && matches!(kind, IDENT | T![cfg] | T![cfg_attr]) {
        return Some(attribute_name(token.text(), context, ancestors));
    }
    if kind.is_keyword(Edition::CURRENT) {
        return Some(
            if matches!(
                kind,
                T![await]
                    | T![break]
                    | T![continue]
                    | T![else]
                    | T![if]
                    | T![in]
                    | T![loop]
                    | T![match]
                    | T![return]
                    | T![while]
                    | T![yield]
            ) || (kind == T![for] && parent == SyntaxKind::FOR_EXPR)
            {
                Kind::Control
            } else {
                Kind::Keyword
            },
        );
    }
    if kind.is_punct() {
        return punctuation(token, parent, context);
    }
    if kind != IDENT {
        return None;
    }

    let text = token.text();
    if parent == SyntaxKind::NAME {
        return Some(definition(ancestors, context, text));
    }
    if parent == SyntaxKind::NAME_REF {
        return Some(reference(ancestors, context, text));
    }
    if context.token_tree {
        if is_primitive(text) {
            return Some(Kind::BuiltinType);
        }
        if context.macro_definition
            && previous == [T![$], IDENT, T![:]]
            && matches!(
                text,
                "block"
                    | "expr"
                    | "expr_2021"
                    | "ident"
                    | "item"
                    | "lifetime"
                    | "literal"
                    | "meta"
                    | "pat"
                    | "pat_param"
                    | "path"
                    | "stmt"
                    | "tt"
                    | "ty"
                    | "vis"
            )
        {
            return Some(Kind::Type);
        }
        return Some(convention(text, Kind::Variable));
    }
    Some(convention(
        text,
        context.type_role.unwrap_or(Kind::Variable),
    ))
}

fn definition(ancestors: &Path, context: Context, text: &str) -> Kind {
    use SyntaxKind::*;
    match ancestors {
        [.., (FN, _)] => Kind::FunctionDefinition,
        [.., (MACRO_RULES | MACRO_DEF, _)] => Kind::MacroDefinition,
        [.., (TRAIT, _)] => Kind::Interface,
        [
            ..,
            (STRUCT | ENUM | UNION | TYPE_ALIAS | TYPE_PARAM | VARIANT, _),
        ] => Kind::Type,
        [.., (CONST | STATIC | CONST_PARAM, _)] => Kind::Constant,
        [.., (RECORD_FIELD, _)] => Kind::Property,
        [.., (RECORD_PAT_FIELD, field), (IDENT_PAT, _)] if !field.has_colon => Kind::Property,
        [.., (IDENT_PAT, _)] if context.parameter => Kind::Parameter,
        _ => convention(text, Kind::Variable),
    }
}

fn reference(ancestors: &Path, context: Context, text: &str) -> Kind {
    use SyntaxKind::*;
    match ancestors {
        [.., (METHOD_CALL_EXPR, _)] => Kind::Method,
        [.., (FIELD_EXPR | RECORD_EXPR_FIELD | RECORD_PAT_FIELD, _)] => Kind::Property,
        [.., (ASSOC_TYPE_ARG, _)] => Kind::Type,
        [.., (MACRO_CALL, _), (PATH, _), (PATH_SEGMENT, _)] => Kind::Macro,
        [
            ..,
            (RECORD_EXPR_FIELD, field),
            (PATH_EXPR, _),
            (PATH, _),
            (PATH_SEGMENT, _),
        ] if !field.has_colon => Kind::Property,
        // Arguments are nested under ARG_LIST. Only the callee is a direct child.
        [
            ..,
            (CALL_EXPR, _),
            (PATH_EXPR, _),
            (PATH, _),
            (PATH_SEGMENT, _),
        ] => Kind::Function,
        [.., (PATH_SEGMENT, _)] if context.type_role.is_some() && is_primitive(text) => {
            Kind::BuiltinType
        }
        _ => convention(text, context.type_role.unwrap_or(Kind::Variable)),
    }
}

fn attribute_name(text: &str, context: Context, ancestors: &Path) -> Kind {
    if context.token_tree {
        if is_primitive(text) {
            return Kind::BuiltinType;
        }
        if context.attribute == Attribute::Nested {
            return convention(text, Kind::Variable);
        }
        if text
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Kind::Attribute;
        }
        return convention(text, Kind::Variable);
    }
    if matches!(ancestors, [.., (SyntaxKind::PATH, _), _, _]) {
        return convention(text, Kind::Variable);
    }
    Kind::Attribute
}

fn convention(text: &str, fallback: Kind) -> Kind {
    if matches!(fallback, Kind::Type | Kind::Interface) {
        return fallback;
    }
    let plain = text.strip_prefix("r#").unwrap_or(text);
    let trimmed = plain.trim_start_matches('_');
    if trimmed.starts_with(|ch: char| ch.is_ascii_uppercase())
        && trimmed
            .bytes()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == b'_')
    {
        return Kind::Constant;
    }
    if plain.starts_with(|ch: char| ch.is_ascii_uppercase()) {
        return Kind::Type;
    }
    fallback
}

fn is_primitive(text: &str) -> bool {
    matches!(
        text,
        "bool"
            | "char"
            | "str"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "f16"
            | "f32"
            | "f64"
            | "f128"
    )
}

fn punctuation(token: Token<'_>, parent: SyntaxKind, context: Context) -> Option<Kind> {
    Some(match token.kind {
        T!['('] | T![')'] | T!['['] | T![']'] | T!['{'] | T!['}'] => Kind::Bracket,
        T![<] | T![>]
            if matches!(
                parent,
                SyntaxKind::GENERIC_ARG_LIST
                    | SyntaxKind::GENERIC_PARAM_LIST
                    | SyntaxKind::FOR_BINDER
            ) =>
        {
            Kind::Bracket
        }
        T![.] | T![;] | T![,] | T![::] => Kind::Delimiter,
        T![:] if context.token_tree && token.adjacent_colon() => Kind::Delimiter,
        T![#] => Kind::Special,
        T![$] if context.token_tree => Kind::Variable,
        T![!] if parent == SyntaxKind::MACRO_CALL => Kind::Macro,
        T![!] if parent == SyntaxKind::MACRO_RULES => Kind::Keyword,
        T![!] if context.attribute != Attribute::Outside => return None,
        T![_] => return None,
        _ => Kind::Operator,
    })
}

fn add_escapes(captures: &mut Vec<Capture>, kind: SyntaxKind, text: &str, start: u32) {
    if let Some(literal) = Literal::new(kind, text) {
        literal.escapes(|range, valid| {
            if valid {
                push(
                    captures,
                    (start + range.start as u32..start + range.end as u32).into(),
                    Kind::Escape,
                );
            }
        });
    }
}

fn push(captures: &mut Vec<Capture>, range: ByteRange, kind: Kind) {
    if !range.is_empty() {
        captures.push(Capture {
            range,
            kind: CaptureId(kind as u32),
        });
    }
}
