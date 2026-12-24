//! Syntax roles from parser events, independent of name resolution.

use lumink_core::{ByteRange, Capture, CaptureId};
use ra_ap_rustc_lexer::{is_id_continue, is_whitespace};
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
    None => "none",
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
    attribute: Attribute,
    token_tree: bool,
    macro_definition: bool,
    repetition: bool,
    has_colon: bool,
}

impl Context {
    fn enter(mut self, kind: SyntaxKind, previous: SyntaxKind) -> Self {
        self.has_colon = false;
        self.repetition = false;
        match kind {
            SyntaxKind::ATTR => self.attribute = Attribute::Path,
            // cfg_attr's first argument list is parsed as metadata.
            SyntaxKind::CFG_ATTR_META => self.attribute = Attribute::Arguments,
            SyntaxKind::TOKEN_TREE => {
                self.token_tree = true;
                self.repetition = self.macro_definition && previous == T![$];
                self.attribute = match self.attribute {
                    Attribute::Outside => Attribute::Outside,
                    Attribute::Path => Attribute::Arguments,
                    Attribute::Arguments | Attribute::Nested => Attribute::Nested,
                };
            }
            SyntaxKind::MACRO_RULES | SyntaxKind::MACRO_DEF => self.macro_definition = true,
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
        after_repetition: false,
    };
    input.walk(&mut collector);
    collector.captures
}

struct Collector<'s> {
    source: &'s str,
    captures: Vec<Capture>,
    path: Vec<(SyntaxKind, Context)>,
    previous: [SyntaxKind; 3],
    after_repetition: bool,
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
        self.path.push((kind, outer.enter(kind, self.previous[2])));
    }

    fn exit(&mut self) {
        let (_, context) = self.path.pop().expect("balanced parser events");
        self.after_repetition = context.repetition;
    }

    fn token(&mut self, kind: SyntaxKind, range: ByteRange) {
        match kind {
            SyntaxKind::WHITESPACE => return,
            SyntaxKind::COMMENT => {
                push(&mut self.captures, range, Kind::Comment);
                return;
            }
            _ => {}
        }
        // Only a direct colon distinguishes an explicit field from shorthand.
        if kind == T![:]
            && let Some((SyntaxKind::RECORD_PAT_FIELD, context)) = self.path.last_mut()
        {
            context.has_colon = true;
        }
        let token = Token {
            kind,
            source: self.source,
            range,
        };
        self.capture(token);
        self.after_repetition = false;
        self.previous = [self.previous[1], self.previous[2], kind];
    }
}

#[derive(Clone, Copy)]
struct Token<'s> {
    kind: SyntaxKind,
    source: &'s str,
    range: ByteRange,
}

// Look past trivia without joining punctuation across a comment.
fn skip_trivia(mut source: &str) -> &str {
    loop {
        source = source.trim_start_matches(is_whitespace);
        source = match source.as_bytes() {
            [b'/', b'/', ..] => source.split_once('\n').map_or("", |(_, tail)| tail),
            [b'/', b'*', ..] => after_block_comment(source),
            _ => return source,
        };
    }
}

#[cold]
fn after_block_comment(source: &str) -> &str {
    let mut depth = 1;
    let mut pos = 2;
    while let Some(pair) = source.as_bytes().get(pos..pos + 2) {
        match pair {
            b"/*" => depth += 1,
            b"*/" if depth == 1 => return &source[pos + 2..],
            b"*/" => depth -= 1,
            _ => {
                pos += 1;
                continue;
            }
        }
        pos += 2;
    }
    ""
}

impl<'s> Token<'s> {
    fn text(self) -> &'s str {
        &self.source[self.range.start as usize..self.range.end as usize]
    }

    fn tail(self) -> &'s str {
        &self.source[self.range.end as usize..]
    }

    fn following(self) -> &'s str {
        skip_trivia(self.tail())
    }

    fn turbofish(self) -> bool {
        self.following()
            .strip_prefix("::")
            .is_some_and(|tail| skip_trivia(tail).starts_with('<'))
    }

    fn bare_trait(self, outer: &Path, previous: SyntaxKind) -> bool {
        if matches!(previous, T![::] | T![?]) {
            return false;
        }
        match outer {
            [.., (SyntaxKind::TYPE_BOUND, _)] => !self.following().starts_with(['(', '<']),
            [.., (SyntaxKind::IMPL, _)] => self
                .following()
                .strip_prefix("for")
                .is_some_and(|rest| !rest.starts_with(is_id_continue)),
            _ => false,
        }
    }
}

impl Collector<'_> {
    fn capture(&mut self, token: Token<'_>) {
        use SyntaxKind::*;
        let Some(&(parent, context)) = self.path.last() else {
            return;
        };
        let mut range = token.range;
        if (context.token_tree || context.macro_definition) && self.macro_token(token, context) {
            return;
        }
        let kind = match token.kind {
            INNER_DOC_COMMENT | OUTER_DOC_COMMENT => {
                if token.text().starts_with("//") {
                    let tail = token.tail();
                    range.end += if tail.starts_with("\r\n") {
                        2
                    } else {
                        u32::from(tail.starts_with('\n'))
                    };
                }
                push(&mut self.captures, range, Kind::Comment);
                Kind::DocComment
            }
            STRING | BYTE_STRING | C_STRING | CHAR | BYTE => {
                push(&mut self.captures, range, Kind::String);
                add_escapes(&mut self.captures, token.kind, token.text(), range.start);
                return;
            }
            INT_NUMBER | FLOAT_NUMBER => Kind::Number,
            LIFETIME_IDENT => Kind::Lifetime,
            T![_] if parent == INFER_TYPE => Kind::Type,
            T![_] if parent == RENAME => Kind::Variable,
            T![true] | T![false] => Kind::Boolean,
            T![self] => Kind::SelfValue,
            IDENT | T![Self] | T![cfg] | T![cfg_attr] => {
                self.name(token);
                return;
            }
            T![macro_rules] if parent == MACRO_RULES && token.tail().starts_with('!') => {
                range.end += 1;
                Kind::Keyword
            }
            T![for] if parent == FOR_EXPR => {
                push(&mut self.captures, range, Kind::Keyword);
                Kind::Control
            }
            T![in] | T![dyn] | T![extern] | T![move] | T![ref] | T![else] | T![try] | T![yield]
                if context.token_tree =>
            {
                Kind::Variable
            }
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
            | T![yield] => Kind::Control,
            k if k.is_keyword(Edition::CURRENT) => Kind::Keyword,
            T![<] | T![>]
                if matches!(
                    parent,
                    GENERIC_ARG_LIST
                        | GENERIC_PARAM_LIST
                        | FOR_BINDER
                        | TYPE_ANCHOR
                        | USE_BOUND_GENERIC_ARGS
                ) =>
            {
                push(&mut self.captures, range, Kind::Bracket);
                Kind::Operator
            }
            T![!] if parent == MACRO_CALL => Kind::Macro,
            T![!] if parent != PREFIX_EXPR => return,
            k if k.is_punct() => {
                let Some(kind) = punctuation(k) else { return };
                kind
            }
            _ => return,
        };
        push(&mut self.captures, range, kind);
    }

    fn macro_token(&mut self, token: Token<'_>, context: Context) -> bool {
        let mut range = token.range;
        // A compound token in a macro can consume several parser events.
        if self
            .captures
            .last()
            .is_some_and(|last| last.range.end > range.start)
        {
            return true;
        }
        if token.kind.is_punct() {
            // In $(...),* the separator belongs to the repetition itself.
            if self.after_repetition
                && !matches!(token.kind, T![+] | T![*] | T![?])
                && token.following().starts_with(['+', '*', '?'])
            {
                return true;
            }
            if context.token_tree {
                if let Some((kind, width)) = tree_punctuation(token) {
                    range.end = range.start + width;
                    push(&mut self.captures, range, kind);
                }
                return true;
            }
        } else if context.macro_definition
            && self.previous[2] == T![$]
            && token.kind.is_any_identifier()
            && self.source[..range.start as usize].ends_with('$')
        {
            range.start -= 1;
            push(&mut self.captures, range, Kind::Variable);
            return true;
        }
        false
    }

    fn name(&mut self, token: Token<'_>) {
        use SyntaxKind::*;
        let (&(parent, context), ancestors) = self.path.split_last().expect("name inside a node");
        let text = token.text();
        let (base, role) = match parent {
            NAME => definition(ancestors),
            NAME_REF => reference(token, ancestors, self.previous[2]),
            _ if context.token_tree && is_primitive(text) => (Kind::BuiltinType, None),
            _ if context.macro_definition
                && matches!(self.previous, [T![$], _, T![:]])
                && is_fragment(text) =>
            {
                (Kind::Type, None)
            }
            _ => (Kind::Variable, None),
        };
        // Identical ranges retain query order. Only ordinary identifiers
        // participate in naming conventions and parameter or attribute rules.
        let mut emit = |kind| push(&mut self.captures, token.range, kind);
        emit(base);
        if let Some(kind) = role {
            emit(kind);
        }
        if !matches!(base, Kind::Variable) {
            return;
        }
        let bytes = text.as_bytes();
        if bytes.first().is_some_and(u8::is_ascii_uppercase) {
            emit(Kind::Type);
        }
        let mut plain = bytes.iter().copied().skip_while(|&c| c == b'_');
        if matches!(plain.next(), Some(b'A'..=b'Z'))
            && plain.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
        {
            emit(Kind::Constant);
        }
        if parent == NAME {
            match ancestors {
                [.., (VARIANT, _)] => emit(Kind::Type),
                [.., (PARAM_LIST, _), (PARAM, _), (IDENT_PAT, _)]
                    if token.following().starts_with(':') =>
                {
                    emit(Kind::Parameter)
                }
                _ => {}
            }
        }
        match context.attribute {
            Attribute::Path
                if !matches!(ancestors, [.., (PATH, _), (PATH, _), (PATH_SEGMENT, _)]) =>
            {
                emit(Kind::Attribute)
            }
            Attribute::Arguments
                if text
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') =>
            {
                emit(Kind::Attribute);
                if token.following().starts_with("::") {
                    emit(Kind::None);
                }
            }
            _ => {}
        }
    }
}

fn definition(ancestors: &Path) -> (Kind, Option<Kind>) {
    use SyntaxKind::*;
    match ancestors {
        [.., (FN, _)] => (Kind::Variable, Some(Kind::FunctionDefinition)),
        [.., (MACRO_RULES | MACRO_DEF, _)] => (Kind::Variable, Some(Kind::MacroDefinition)),
        [.., (TRAIT, _)] => (Kind::Type, Some(Kind::Interface)),
        [.., (STRUCT | ENUM | UNION | TYPE_ALIAS | TYPE_PARAM, _)] => (Kind::Type, None),
        [.., (RECORD_FIELD, _)] => (Kind::Property, None),
        [.., (RECORD_PAT_FIELD, field), (IDENT_PAT, _)] if !field.has_colon => {
            (Kind::Property, None)
        }
        _ => (Kind::Variable, None),
    }
}

fn reference(token: Token<'_>, ancestors: &Path, previous: SyntaxKind) -> (Kind, Option<Kind>) {
    use SyntaxKind::*;
    match ancestors {
        [.., (METHOD_CALL_EXPR, _)] => (Kind::Property, Some(Kind::Method)),
        [.., (FIELD_EXPR | RECORD_EXPR_FIELD | RECORD_PAT_FIELD, _)] => (Kind::Property, None),
        [.., (ASSOC_TYPE_ARG | USE_BOUND_GENERIC_ARGS, _)] => (Kind::Type, None),
        [
            ..,
            (PATH | TUPLE_STRUCT_PAT, _),
            (PATH, _),
            (PATH_SEGMENT, _),
        ] if previous != T![::] && token.turbofish() => (Kind::Type, None),
        [
            ..,
            (RECORD_EXPR | RECORD_PAT, _),
            (PATH, _),
            (PATH_SEGMENT, _),
        ] => (Kind::Type, None),
        [outer @ .., (PATH_TYPE, _), (PATH, _), (PATH_SEGMENT, _)] => {
            if is_primitive(token.text()) {
                return (Kind::BuiltinType, None);
            }
            let interface = token.bare_trait(outer, previous).then_some(Kind::Interface);
            (Kind::Type, interface)
        }
        [.., (MACRO_CALL, _), (PATH, _), (PATH_SEGMENT, _)] => (Kind::Variable, Some(Kind::Macro)),
        [outer @ .., (PATH_EXPR, _), (PATH, _), (PATH_SEGMENT, _)]
            if matches!(outer, [.., (CALL_EXPR, _)]) || token.turbofish() =>
        {
            (Kind::Variable, Some(Kind::Function))
        }
        _ => (Kind::Variable, None),
    }
}

fn is_fragment(text: &str) -> bool {
    matches!(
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

fn punctuation(kind: SyntaxKind) -> Option<Kind> {
    Some(match kind {
        T!['('] | T![')'] | T!['['] | T![']'] | T!['{'] | T!['}'] => Kind::Bracket,
        T![.] | T![;] | T![,] | T![::] => Kind::Delimiter,
        T![#] => Kind::Special,
        T![_] | T![$] => return None,
        _ => Kind::Operator,
    })
}

// Token trees retain the lexer's individual punctuation marks.
fn tree_punctuation(token: Token<'_>) -> Option<(Kind, u32)> {
    let bytes = token.source.as_bytes();
    let start = token.range.start as usize;
    Some(match &bytes[start..] {
        [b':', b':', ..] => (Kind::Delimiter, 2),
        [b'<', b'<', b'=', ..] | [b'>', b'>', b'=', ..] | [b'.', b'.', b'.' | b'=', ..] => {
            (Kind::Operator, 3)
        }
        [b'<', b'<', ..]
        | [b'>', b'>', ..]
        | [b'&', b'&', ..]
        | [b'|', b'|', ..]
        | [b'.', b'.', ..]
        | [b'-' | b'=', b'>', ..]
        | [
            b'!' | b'=' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'&' | b'|',
            b'=',
            ..,
        ] => (Kind::Operator, 2),
        [b'!' | b'/', ..] => return None,
        _ => (
            punctuation(token.kind)?,
            token.range.end - token.range.start,
        ),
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

#[cfg(test)]
mod tests {
    use super::skip_trivia;
    use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};

    #[test]
    fn lookahead_matches_the_lexer_at_each_edit_boundary() {
        for source in [
            " \u{200e}/* 名 /* 🦀 */ *//**/ // doc\r\n::<T>",
            "/// doc\n/** block */ /=",
            "/*/**/*/ /***/ :",
        ] {
            for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
                let text = &source[..end];
                let len: usize = tokenize(text, FrontmatterAllowed::No)
                    .take_while(|token| {
                        matches!(
                            token.kind,
                            TokenKind::Whitespace
                                | TokenKind::LineComment { .. }
                                | TokenKind::BlockComment { .. }
                        )
                    })
                    .map(|token| token.len as usize)
                    .sum();
                assert_eq!(skip_trivia(text), &text[len..], "{text:?}");
            }
        }
    }
}
