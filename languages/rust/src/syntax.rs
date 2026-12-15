//! Syntax roles from the lossless native Rust tree, independent of name resolution.

use lumink_core::{ByteRange, Capture, CaptureId};
use ra_ap_syntax::ast::IsString;
use ra_ap_syntax::{
    AstNode, AstToken, Edition, NodeOrToken, SyntaxKind, SyntaxNode, SyntaxToken, T, TextRange,
    WalkEvent, ast,
};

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

#[derive(Clone, Copy, Default)]
struct Context {
    type_role: Option<Kind>,
    attribute: bool,
    parameter: bool,
    token_tree: bool,
    macro_definition: bool,
    attribute_tree_depth: u32,
}

impl Context {
    fn enter(mut self, kind: SyntaxKind) -> Self {
        match kind {
            SyntaxKind::ATTR => self.attribute = true,
            SyntaxKind::TOKEN_TREE => {
                self.token_tree = true;
                if self.attribute {
                    self.attribute_tree_depth += 1;
                }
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

pub(super) fn collect(file: &ast::SourceFile) -> Vec<Capture> {
    let mut captures = Vec::new();
    let mut contexts = vec![Context::default()];
    let mut previous = [SyntaxKind::EOF; 3];
    // Context follows the tree once rather than repeatedly walking ancestors
    // for each token, including deeply nested type and macro syntax.
    for event in file.syntax().preorder_with_tokens() {
        match event {
            WalkEvent::Enter(NodeOrToken::Node(node)) => {
                let context = contexts
                    .last()
                    .copied()
                    .unwrap_or_default()
                    .enter(node.kind());
                contexts.push(context);
            }
            WalkEvent::Leave(NodeOrToken::Node(_)) => {
                contexts.pop();
            }
            WalkEvent::Enter(NodeOrToken::Token(token)) => {
                let context = contexts.last().copied().unwrap_or_default();
                if let Some(kind) = classify(&token, context, previous) {
                    push(&mut captures, token.text_range(), kind);
                }
                add_escapes(&mut captures, &token);
                if !token.kind().is_trivia() {
                    previous.rotate_left(1);
                    previous[2] = token.kind();
                }
            }
            WalkEvent::Leave(NodeOrToken::Token(_)) => {}
        }
    }
    captures
}

fn classify(token: &SyntaxToken, context: Context, previous: [SyntaxKind; 3]) -> Option<Kind> {
    use SyntaxKind::{
        BYTE, BYTE_STRING, C_STRING, CHAR, COMMENT, FLOAT_NUMBER, IDENT, INT_NUMBER,
        LIFETIME_IDENT, STRING,
    };
    let kind = token.kind();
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
    if context.attribute && matches!(kind, IDENT | T![cfg] | T![cfg_attr]) {
        return Some(attribute_name(token, context));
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
            ) || (kind == T![for]
                && token
                    .parent()
                    .is_some_and(|node| node.kind() == SyntaxKind::FOR_EXPR))
            {
                Kind::Control
            } else {
                Kind::Keyword
            },
        );
    }
    if kind.is_punct() {
        return punctuation(token, context);
    }
    if kind != IDENT {
        return None;
    }

    let parent = token.parent()?;
    if parent.kind() == SyntaxKind::NAME {
        return Some(definition(&parent, context, token.text()));
    }
    if parent.kind() == SyntaxKind::NAME_REF {
        return Some(reference(&parent, context, token.text()));
    }
    if context.token_tree {
        if is_primitive(token.text()) {
            return Some(Kind::BuiltinType);
        }
        if context.macro_definition
            && previous == [T![$], IDENT, T![:]]
            && matches!(
                token.text(),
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
        return Some(convention(token.text(), Kind::Variable));
    }
    Some(convention(
        token.text(),
        context.type_role.unwrap_or(Kind::Variable),
    ))
}

fn definition(name: &SyntaxNode, context: Context, text: &str) -> Kind {
    let Some(owner) = name.parent() else {
        return Kind::Variable;
    };
    match owner.kind() {
        SyntaxKind::FN => Kind::FunctionDefinition,
        SyntaxKind::MACRO_RULES | SyntaxKind::MACRO_DEF => Kind::MacroDefinition,
        SyntaxKind::TRAIT => Kind::Interface,
        SyntaxKind::STRUCT
        | SyntaxKind::ENUM
        | SyntaxKind::UNION
        | SyntaxKind::TYPE_ALIAS
        | SyntaxKind::TYPE_PARAM
        | SyntaxKind::VARIANT => Kind::Type,
        SyntaxKind::CONST | SyntaxKind::STATIC | SyntaxKind::CONST_PARAM => Kind::Constant,
        SyntaxKind::RECORD_FIELD => Kind::Property,
        SyntaxKind::IDENT_PAT
            if owner
                .parent()
                .and_then(ast::RecordPatField::cast)
                .is_some_and(|field| field.colon_token().is_none()) =>
        {
            Kind::Property
        }
        SyntaxKind::IDENT_PAT if context.parameter => Kind::Parameter,
        _ => convention(text, Kind::Variable),
    }
}

fn reference(name: &SyntaxNode, context: Context, text: &str) -> Kind {
    let Some(owner) = name.parent() else {
        return Kind::Variable;
    };
    match owner.kind() {
        SyntaxKind::METHOD_CALL_EXPR => Kind::Method,
        SyntaxKind::FIELD_EXPR | SyntaxKind::RECORD_EXPR_FIELD | SyntaxKind::RECORD_PAT_FIELD => {
            Kind::Property
        }
        SyntaxKind::ASSOC_TYPE_ARG => Kind::Type,
        SyntaxKind::PATH_SEGMENT => {
            if let Some(path) = owner.parent()
                && let Some(parent) = path.parent()
            {
                if parent.kind() == SyntaxKind::MACRO_CALL {
                    return Kind::Macro;
                }
                if parent.kind() == SyntaxKind::PATH_EXPR
                    && parent
                        .parent()
                        .and_then(ast::RecordExprField::cast)
                        .is_some_and(|field| field.colon_token().is_none())
                {
                    return Kind::Property;
                }
                if parent.kind() == SyntaxKind::PATH_EXPR
                    && let Some(call) = parent.parent().and_then(ast::CallExpr::cast)
                    && call.expr().is_some_and(|expr| expr.syntax() == &parent)
                {
                    return Kind::Function;
                }
            }
            if context.type_role.is_some() && is_primitive(text) {
                return Kind::BuiltinType;
            }
            convention(text, context.type_role.unwrap_or(Kind::Variable))
        }
        _ => convention(text, context.type_role.unwrap_or(Kind::Variable)),
    }
}

fn attribute_name(token: &SyntaxToken, context: Context) -> Kind {
    if context.token_tree {
        if is_primitive(token.text()) {
            return Kind::BuiltinType;
        }
        if context.attribute_tree_depth > 1 {
            return convention(token.text(), Kind::Variable);
        }
        if token
            .text()
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Kind::Attribute;
        }
        return convention(token.text(), Kind::Variable);
    }
    if let Some(path) = token
        .parent()
        .and_then(|name| name.parent())
        .and_then(|segment| segment.parent())
        && path
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::PATH)
    {
        return convention(token.text(), Kind::Variable);
    }
    Kind::Attribute
}

fn is_path_separator(token: &SyntaxToken) -> bool {
    token.kind() == T![::]
        || (token.kind() == T![:]
            && token.next_token().is_some_and(|next| {
                next.kind() == T![:] && next.text_range().start() == token.text_range().end()
            }))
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

fn punctuation(token: &SyntaxToken, context: Context) -> Option<Kind> {
    let parent = token.parent().map(|node| node.kind());
    Some(match token.kind() {
        T!['('] | T![')'] | T!['['] | T![']'] | T!['{'] | T!['}'] => Kind::Bracket,
        T![<] | T![>]
            if matches!(
                parent,
                Some(
                    SyntaxKind::GENERIC_ARG_LIST
                        | SyntaxKind::GENERIC_PARAM_LIST
                        | SyntaxKind::FOR_BINDER
                )
            ) =>
        {
            Kind::Bracket
        }
        T![.] | T![;] | T![,] | T![::] => Kind::Delimiter,
        T![:]
            if context.token_tree
                && (is_path_separator(token)
                    || token.prev_token().is_some_and(|previous| {
                        previous.kind() == T![:]
                            && previous.text_range().end() == token.text_range().start()
                    })) =>
        {
            Kind::Delimiter
        }
        T![#] => Kind::Special,
        T![$] if context.token_tree => Kind::Variable,
        T![!] if parent == Some(SyntaxKind::MACRO_CALL) => Kind::Macro,
        T![!] if parent == Some(SyntaxKind::MACRO_RULES) => Kind::Keyword,
        T![!] if context.attribute => return None,
        T![_] => return None,
        _ => Kind::Operator,
    })
}

fn add_escapes(captures: &mut Vec<Capture>, token: &SyntaxToken) {
    if let Some(string) = ast::AnyString::cast(token.clone()) {
        if string.is_raw() {
            return;
        }
        let text = string.text();
        string.escaped_char_ranges(&mut |range, value| {
            if value.is_ok() && text[usize::from(range.start())..].starts_with('\\') {
                push(captures, range + token.text_range().start(), Kind::Escape);
            }
        });
        return;
    }
    let prefix = match token.kind() {
        SyntaxKind::CHAR
            if ast::Char::cast(token.clone()).is_some_and(|literal| literal.value().is_ok()) =>
        {
            1
        }
        SyntaxKind::BYTE
            if ast::Byte::cast(token.clone()).is_some_and(|literal| literal.value().is_ok()) =>
        {
            2
        }
        _ => return,
    };
    let text = token.text();
    if text[prefix..].starts_with('\\') && text.ends_with('\'') {
        let start = u32::from(token.text_range().start()) + prefix as u32;
        let end = u32::from(token.text_range().end()) - 1;
        captures.push(Capture {
            range: ByteRange { start, end },
            kind: CaptureId(Kind::Escape as u32),
        });
    }
}

fn push(captures: &mut Vec<Capture>, range: TextRange, kind: Kind) {
    if !range.is_empty() {
        captures.push(Capture {
            range: (u32::from(range.start())..u32::from(range.end())).into(),
            kind: CaptureId(kind as u32),
        });
    }
}
