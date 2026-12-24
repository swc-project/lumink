//! Map PHP syntax to Zed captures while preserving the original token ranges.

use crate::phpdoc;
use crate::strings::{Quote, escapes};
use lumink_core::{ByteRange, Capture, CaptureId, SyntaxMode};
use mago_database::file::FileId;
use mago_span::HasSpan;
use mago_syntax::cst::{
    ClassConstantAccess, ClassLikeConstantSelector, ClassLikeMemberSelector, CompositeString,
    Expression, Function, FunctionCall, Hint, Keyword, LiteralStringPart, LocalIdentifier, Method,
    MethodCall, NamedArgument, NullSafeMethodCall, NullSafePropertyAccess, Program, PropertyAccess,
    PropertyItem, StaticMethodCall, StaticMethodPartialApplication,
    TraitUseAbsoluteMethodReference, YieldFrom,
};
use mago_syntax::walker::Walker;
use mago_syntax::{T, token::TokenKind};

macro_rules! vocabulary {
    ($($kind:ident => $name:literal),+ $(,)?) => {
        #[repr(u32)]
        #[derive(Clone, Copy)]
        pub(super) enum Kind { $($kind),+ }
        pub(super) const CAPTURE_NAMES: &[&str] = &[$($name),+];
    };
}

vocabulary! {
    Tag => "tag",
    TypeBuiltin => "type.builtin",
    Type => "type",
    Parameter => "variable.parameter",
    FunctionBuiltin => "function.builtin",
    Method => "function.method",
    Function => "function",
    Property => "property",
    Constant => "constant",
    Constructor => "constructor",
    ConstantBuiltin => "constant.builtin",
    VariableBuiltin => "variable.builtin",
    Variable => "variable",
    String => "string",
    Number => "number",
    Comment => "comment",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Keyword => "keyword",
}

enum Lexical {
    Ignore,
    Whitespace,
    Scope,
    Contextual,
    Plain(Kind),
    Keyword(Kind),
    Literal,
    Interpolated,
    Variable,
    Visibility,
    Comment,
    Identifier,
    Qualified,
    Cast,
}

fn lexical(kind: TokenKind) -> Lexical {
    match kind {
        TokenKind::Whitespace => Lexical::Whitespace,
        T!["::"] => Lexical::Scope,
        T![";" | "," | "->" | "?->" | "=>"]
        | T!["${" | "`" | "&&=" | "#[" | "<>" | "..." | "\\" | "|>"]
        | TokenKind::InlineText
        | TokenKind::InlineShebang
        | TokenKind::OffsetString => Lexical::Ignore,
        T!["self" | "parent" | "callable" | "unset" | "exit" | "__halt_compiler" | "from"] => {
            Lexical::Contextual
        }
        TokenKind::OpenTag | TokenKind::ShortOpenTag | TokenKind::EchoTag | TokenKind::CloseTag => {
            Lexical::Plain(Kind::Tag)
        }
        TokenKind::LiteralInteger | TokenKind::LiteralFloat | TokenKind::OffsetNumber => {
            Lexical::Plain(Kind::Number)
        }
        TokenKind::PartialLiteralString => Lexical::Plain(Kind::String),
        TokenKind::LiteralString => Lexical::Literal,
        TokenKind::StringPart
        | TokenKind::DoubleQuote
        | TokenKind::DocumentStart(_)
        | TokenKind::DocumentEnd => Lexical::Interpolated,
        TokenKind::Variable | TokenKind::StringVariableName => Lexical::Variable,
        T!["(" | ")" | "[" | "]" | "{" | "}"] => Lexical::Plain(Kind::Bracket),
        T!["private(set)" | "public(set)" | "protected(set)"] => Lexical::Visibility,
        T!["array" | "list"] => Lexical::Keyword(Kind::FunctionBuiltin),
        T!["isset" | "empty" | "eval" | "die"] => Lexical::Keyword(Kind::Function),
        TokenKind::SingleLineComment
        | TokenKind::MultiLineComment
        | TokenKind::DocBlockComment
        | TokenKind::HashComment => Lexical::Comment,
        TokenKind::Identifier => Lexical::Identifier,
        TokenKind::QualifiedIdentifier | TokenKind::FullyQualifiedIdentifier => Lexical::Qualified,
        T!["=" | "+=" | "-=" | "*=" | "/=" | "%=" | "**=" | ".=" | "??="]
        | T!["&=" | "|=" | "^=" | "<<=" | ">>=" | "+" | "-" | "*" | "/" | "%" | "**" | "."]
        | T!["==" | "!=" | "===" | "!==" | "<" | ">" | "<=" | ">=" | "<=>"]
        | T!["&&" | "||" | "!" | "??" | "?" | ":" | "&" | "|" | "^" | "~" | "<<" | ">>"]
        | T!["++" | "--" | "@" | "$"] => Lexical::Plain(Kind::Operator),
        T!["true" | "false" | "null"]
        | T!["__CLASS__" | "__DIR__" | "__FILE__" | "__FUNCTION__" | "__LINE__"]
        | T!["__METHOD__" | "__NAMESPACE__" | "__PROPERTY__" | "__TRAIT__"] => {
            Lexical::Keyword(Kind::ConstantBuiltin)
        }
        T!["(array)" | "(bool)" | "(boolean)" | "(double)" | "(float)" | "(real)"]
        | T!["(int)" | "(integer)" | "(object)" | "(string)" | "(binary)"]
        | T!["(unset)" | "(void)"] => Lexical::Cast,
        T!["abstract" | "and" | "as" | "break" | "case" | "catch" | "class" | "clone"]
        | T!["const" | "continue" | "declare" | "default" | "do" | "echo" | "else" | "elseif"]
        | T!["enddeclare" | "endfor" | "endforeach" | "endif" | "endswitch" | "endwhile"]
        | T!["enum" | "extends" | "final" | "finally" | "fn" | "for" | "foreach" | "function"]
        | T!["global" | "goto" | "if" | "implements" | "include" | "include_once"]
        | T!["instanceof" | "insteadof" | "interface" | "match" | "namespace" | "new"]
        | T!["or" | "print" | "private" | "protected" | "public" | "readonly"]
        | T!["require" | "require_once" | "return" | "static" | "switch" | "throw"]
        | T!["trait" | "try" | "use" | "var" | "while" | "xor" | "yield"] => {
            Lexical::Keyword(Kind::Keyword)
        }
    }
}

pub(super) fn collect(program: &Program<'_>, file: FileId, source: &str) -> Vec<Capture> {
    let mut roles = Roles::default();
    CaptureWalker { source }.walk_program(program, &mut roles);
    debug_assert!(roles.pending.is_empty());
    debug_assert!(roles.quotes.is_empty());

    let mut contextual = roles.ordered.as_slice();
    let mut strings = roles.composites.into_iter().peekable();
    let mut captures = Vec::new();
    let mut after_scope = false;
    for token in crate::collect::tokens(file, source) {
        let scoped = after_scope;
        after_scope = false;
        // A token with no lexical captures can leave its CST roles queued
        // until the next captured token.
        let lexical = lexical(token.kind);
        match lexical {
            Lexical::Whitespace => {
                after_scope = scoped;
                continue;
            }
            Lexical::Scope => {
                after_scope = true;
                continue;
            }
            Lexical::Ignore => continue,
            Lexical::Identifier if !matches!(token.value, [b'A'..=b'Z' | b'_', ..]) => continue,
            _ => {}
        }
        let start = token.start.offset;
        let end = start + token.value.len() as u32;
        // A declaration or selector supplies the role before spelling-based
        // captures. PHP permits reserved words in member names.
        let mut bound = false;
        while let Some((&role, rest)) = contextual.split_first()
            && role.range.start <= start
        {
            contextual = rest;
            if role.range.start == start {
                if role.kind == CaptureId(Kind::Function as u32)
                    && !scoped
                    && token.kind != TokenKind::Identifier
                    && token.kind.is_keyword()
                    && !token.kind.is_identifier_maybe_soft_reserved()
                {
                    continue;
                }
                // A relative scope such as static:: retains its keyword capture.
                bound |= role.kind != CaptureId(Kind::Constructor as u32);
            }
            captures.push(role);
        }

        let mut emit = |range, kind| append(&mut captures, range, kind);
        let range = ByteRange { start, end };
        match lexical {
            Lexical::Ignore | Lexical::Whitespace | Lexical::Scope | Lexical::Contextual => {}
            Lexical::Plain(kind) => emit(range, kind),
            Lexical::Keyword(kind) => {
                if !bound {
                    emit(range, kind)
                }
            }
            Lexical::Literal => {
                let text = token.value;
                emit(range, Kind::String);
                let first = if matches!(text.first(), Some(b'b' | b'B')) {
                    2
                } else {
                    1
                };
                if let Some(body) = text.get(first..text.len().saturating_sub(1)) {
                    let quote = if text[first - 1] == b'\'' {
                        Quote::Single
                    } else {
                        Quote::Double
                    };
                    content(&mut captures, start + first as u32, body, quote);
                }
            }
            Lexical::Interpolated => {
                // An unfinished interpolation may have lexer tokens but no CST.
                while strings.next_if(|span| span.end <= start).is_some() {}
                if strings.peek().is_none_or(|span| span.start > start) {
                    emit(range, Kind::String);
                }
            }
            Lexical::Variable => match token.value {
                [b'$', _, ..] => {
                    variable(&mut captures, range);
                    if token.value == b"$this" {
                        append(
                            &mut captures,
                            (start + 1..end).into(),
                            Kind::VariableBuiltin,
                        );
                    }
                }
                b"$" => {
                    emit(range, Kind::Operator);
                    emit(range, Kind::Variable);
                }
                _ => emit(range, Kind::Variable),
            },
            Lexical::Visibility => {
                if bound && token.kind == TokenKind::PrivateSet {
                    continue;
                }
                if let Some(open) = token.value.iter().position(|&c| c == b'(') {
                    let mid = start + open as u32;
                    emit((start..mid).into(), Kind::Keyword);
                    emit((mid..mid + 1).into(), Kind::Bracket);
                    emit((end - 1..end).into(), Kind::Bracket);
                }
            }
            Lexical::Comment => {
                after_scope = scoped;
                emit(range, Kind::Comment);
                if token.value.starts_with(b"/**") && token.value.get(3) != Some(&b'*') {
                    document(&mut captures, start, token.value);
                }
            }
            Lexical::Identifier => identifier(&mut captures, range, token.value),
            Lexical::Qualified => {
                for (offset, segment) in identifier_segments(token.value) {
                    let range = ByteRange {
                        start: start + offset as u32,
                        end: start + (offset + segment.len()) as u32,
                    };
                    if offset == 0
                        && segment.eq_ignore_ascii_case(b"namespace")
                        && token.kind == TokenKind::QualifiedIdentifier
                    {
                        append(&mut captures, range, Kind::Keyword);
                    } else {
                        identifier(&mut captures, range, segment);
                    }
                }
            }
            Lexical::Cast => {
                // Mago includes the parentheses in a cast token; Zed captures
                // its type separately from the punctuation.
                emit((start..start + 1).into(), Kind::Bracket);
                let inner = &token.value[1..token.value.len() - 1];
                let leading = inner.len() - inner.trim_ascii_start().len();
                let trailing = inner.len() - inner.trim_ascii_end().len();
                emit(
                    (start + 1 + leading as u32..end - 1 - trailing as u32).into(),
                    Kind::TypeBuiltin,
                );
                emit((end - 1..end).into(), Kind::Bracket);
            }
        }
    }
    captures.extend_from_slice(contextual);
    captures
}

#[inline(never)]
fn document(captures: &mut Vec<Capture>, start: u32, text: &[u8]) {
    phpdoc::visit_tags(start, text, SyntaxMode::Zed, |mut tag| {
        append(captures, tag.name.range(), Kind::Keyword);
        tag.visit_type(SyntaxMode::Zed, |token, tail| {
            let range = token.range();
            match token.text {
                b"is" | b"not" => {}
                b"array" if tail.starts_with(b"{") => {}
                [b'$', _, ..] => variable(captures, range),
                _ if token.is_name() => {
                    if tail.starts_with(b"?:") || tail.starts_with(b":") {
                        return;
                    }
                    match token.text {
                        b"array" | b"bool" | b"boolean" | b"int" | b"integer" | b"float"
                        | b"string" | b"mixed" | b"object" | b"resource" | b"iterable"
                        | b"void" | b"null" | b"true" | b"false" | b"list"
                        | b"non-empty-string" | b"positive-int" | b"non-negative-int"
                        | b"numeric-string" | b"lowercase-string" | b"uppercase-string" => {
                            append(captures, range, Kind::TypeBuiltin)
                        }
                        _ => named_type(captures, range),
                    }
                }
                _ => {}
            }
        });
        if let Some(range) = tag.tail.variable() {
            variable(captures, range);
        }
    });
}

fn named_type(captures: &mut Vec<Capture>, range: ByteRange) {
    // The query captures both a named type and the name it contains.
    if !range.is_empty() {
        captures.extend(
            [Capture {
                range,
                kind: CaptureId(Kind::Type as u32),
            }; 2],
        );
    }
}

fn variable(captures: &mut Vec<Capture>, range: ByteRange) {
    captures.extend([
        Capture {
            range,
            kind: CaptureId(Kind::Variable as u32),
        },
        Capture {
            range: (range.start..range.start + 1).into(),
            kind: CaptureId(Kind::Operator as u32),
        },
    ]);
}

fn identifier(captures: &mut Vec<Capture>, range: ByteRange, segment: &[u8]) {
    if segment.first().is_some_and(u8::is_ascii_uppercase) {
        append(captures, range, Kind::Constructor);
    }
    let constant = segment.strip_prefix(b"_").unwrap_or(segment);
    if constant.len() >= 2
        && constant[0].is_ascii_uppercase()
        && constant[1..]
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
    {
        append(captures, range, Kind::Constant);
    }
}

fn identifier_segments(value: &[u8]) -> impl Iterator<Item = (usize, &[u8])> {
    let mut offset = 0;
    value.split(|b| *b == b'\\').map(move |segment| {
        let start = offset;
        offset += segment.len() + 1;
        (start, segment)
    })
}

#[derive(Default)]
struct Roles {
    ordered: Vec<Capture>,
    // Declaration names follow attributes. Selectors follow their receiver.
    // Both are visited as leaves, innermost first for chained accesses.
    pending: Vec<Capture>,
    composites: Vec<ByteRange>,
    quotes: Vec<Quote>,
}

fn range(node: &impl HasSpan) -> ByteRange {
    let span = node.span();
    (span.start.offset..span.end.offset).into()
}

fn mark(captures: &mut Vec<Capture>, node: &impl HasSpan, kind: Kind) {
    append(captures, range(node), kind);
}

fn append(captures: &mut Vec<Capture>, range: ByteRange, kind: Kind) {
    if !range.is_empty() {
        captures.push(Capture {
            range,
            kind: CaptureId(kind as u32),
        });
    }
}

fn expression_name(captures: &mut Vec<Capture>, expression: &Expression<'_>, kind: Kind) {
    if let Expression::Identifier(name) = expression {
        mark(captures, name, kind);
    }
}

fn member(captures: &mut Vec<Capture>, selector: &ClassLikeMemberSelector<'_>, kind: Kind) {
    if let ClassLikeMemberSelector::Identifier(name) = selector {
        mark(captures, name, kind);
    }
}

struct CaptureWalker<'a> {
    source: &'a str,
}

impl<'ast, 'arena> Walker<'ast, 'arena, Roles> for CaptureWalker<'_> {
    fn walk_in_local_identifier(&self, node: &'ast LocalIdentifier<'arena>, roles: &mut Roles) {
        if let Some(role) = roles.pending.pop_if(|role| role.range == range(node)) {
            roles.ordered.push(role);
        }
    }

    fn walk_in_hint(&self, hint: &'ast Hint<'arena>, roles: &mut Roles) {
        match hint {
            Hint::Identifier(name) if crate::collect::namespace_relative(name.value()) => {}
            Hint::Identifier(_) | Hint::Self_(_) | Hint::Parent(_) | Hint::Static(_) => {
                named_type(&mut roles.ordered, range(hint));
            }
            Hint::Parenthesized(_) | Hint::Nullable(_) | Hint::Union(_) | Hint::Intersection(_) => {
            }
            _ => mark(&mut roles.ordered, hint, Kind::TypeBuiltin),
        }
    }

    fn walk_in_function(&self, node: &'ast Function<'arena>, roles: &mut Roles) {
        mark(&mut roles.pending, &node.name, Kind::Function);
    }

    fn walk_in_method(&self, node: &'ast Method<'arena>, roles: &mut Roles) {
        mark(&mut roles.pending, &node.name, Kind::Method);
    }

    fn walk_in_function_call(&self, node: &'ast FunctionCall<'arena>, roles: &mut Roles) {
        expression_name(&mut roles.ordered, node.function, Kind::Function);
    }

    fn walk_in_method_call(&self, node: &'ast MethodCall<'arena>, roles: &mut Roles) {
        member(&mut roles.pending, &node.method, Kind::Method);
    }

    fn walk_in_null_safe_method_call(
        &self,
        node: &'ast NullSafeMethodCall<'arena>,
        roles: &mut Roles,
    ) {
        member(&mut roles.pending, &node.method, Kind::Method);
    }

    fn walk_in_static_method_call(&self, node: &'ast StaticMethodCall<'arena>, roles: &mut Roles) {
        member(&mut roles.pending, &node.method, Kind::Function);
    }

    fn walk_in_static_method_partial_application(
        &self,
        node: &'ast StaticMethodPartialApplication<'arena>,
        roles: &mut Roles,
    ) {
        member(&mut roles.pending, &node.method, Kind::Function);
    }

    fn walk_in_property_access(&self, node: &'ast PropertyAccess<'arena>, roles: &mut Roles) {
        member(&mut roles.pending, &node.property, Kind::Property);
    }

    fn walk_in_null_safe_property_access(
        &self,
        node: &'ast NullSafePropertyAccess<'arena>,
        roles: &mut Roles,
    ) {
        member(&mut roles.pending, &node.property, Kind::Property);
    }

    fn walk_in_property_item(&self, node: &'ast PropertyItem<'arena>, roles: &mut Roles) {
        mark(&mut roles.ordered, node.variable(), Kind::Property);
    }

    fn walk_in_trait_use_absolute_method_reference(
        &self,
        node: &'ast TraitUseAbsoluteMethodReference<'arena>,
        roles: &mut Roles,
    ) {
        mark(&mut roles.pending, &node.method_name, Kind::Constant);
    }

    fn walk_in_class_constant_access(
        &self,
        node: &'ast ClassConstantAccess<'arena>,
        roles: &mut Roles,
    ) {
        if let ClassLikeConstantSelector::Identifier(name) = &node.constant {
            mark(&mut roles.pending, name, Kind::Constant);
        }
    }

    fn walk_in_named_argument(&self, node: &'ast NamedArgument<'arena>, roles: &mut Roles) {
        mark(&mut roles.ordered, &node.name, Kind::Parameter);
    }

    fn walk_in_static_keyword(&self, keyword: &'ast Keyword<'arena>, roles: &mut Roles) {
        mark(&mut roles.ordered, keyword, Kind::Constructor);
    }
    fn walk_in_self_keyword(&self, keyword: &'ast Keyword<'arena>, roles: &mut Roles) {
        mark(&mut roles.ordered, keyword, Kind::Constructor);
    }
    fn walk_in_parent_keyword(&self, keyword: &'ast Keyword<'arena>, roles: &mut Roles) {
        mark(&mut roles.ordered, keyword, Kind::Constructor);
    }
    fn walk_in_yield_from(&self, node: &'ast YieldFrom<'arena>, roles: &mut Roles) {
        if let Some(span) = crate::collect::yield_from(self.source, node) {
            append(&mut roles.ordered, span, Kind::Keyword);
        }
    }

    fn walk_in_composite_string(&self, node: &'ast CompositeString<'arena>, roles: &mut Roles) {
        let quote = Quote::composite(node);
        if roles.quotes.is_empty() {
            roles.composites.push(range(node));
        }
        if matches!(quote, Quote::Double | Quote::Heredoc) {
            mark(&mut roles.ordered, node, Kind::String);
        }
        if let CompositeString::Document(doc) = node {
            let open = doc.open.end.offset as usize;
            let close = doc.close.start.offset as usize;
            let first = self.source[..open].trim_end_matches(['\n', '\r']).len();
            let last = self.source[..close].trim_end_matches(['\n', '\r']).len();
            if first < last {
                append(
                    &mut roles.ordered,
                    (first as u32..last as u32).into(),
                    Kind::String,
                );
            }
        }
        roles.quotes.push(quote);
    }
    fn walk_out_composite_string(&self, _: &'ast CompositeString<'arena>, roles: &mut Roles) {
        roles.quotes.pop();
    }
    fn walk_in_literal_string_part(
        &self,
        node: &'ast LiteralStringPart<'arena>,
        roles: &mut Roles,
    ) {
        let Some(&quote) = roles.quotes.last() else {
            return;
        };
        if !matches!(quote, Quote::None) {
            content(&mut roles.ordered, node.span.start.offset, node.raw, quote);
        }
    }
}

fn content(captures: &mut Vec<Capture>, base: u32, text: &[u8], quote: Quote) {
    let mut cursor = 0;
    let mut part = |end: usize, next: usize| {
        if !matches!(quote, Quote::Heredoc) {
            append(
                captures,
                (base + cursor as u32..base + end as u32).into(),
                Kind::String,
            );
            cursor = next;
            return;
        }
        let mut start = cursor;
        for line in text[cursor..end].split(|b| matches!(b, b'\n' | b'\r')) {
            append(
                captures,
                (base + start as u32..base + (start + line.len()) as u32).into(),
                Kind::String,
            );
            start += line.len() + 1;
        }
        cursor = next;
    };
    escapes(text, quote, |from, to, _| part(from, to));
    part(text.len(), text.len());
}
