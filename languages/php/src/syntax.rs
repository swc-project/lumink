//! Map PHP syntax to Zed captures while preserving the original token ranges.

use std::cmp::Reverse;

use lumink_core::{ByteRange, Capture, CaptureId};
use mago_database::file::FileId;
use mago_span::HasSpan;
use mago_syntax::cst::{
    ClassConstantAccess, ClassLikeConstantSelector, ClassLikeMemberSelector, CompositeString,
    DirectVariable, Expression, Function, FunctionCall, Hint, Instantiation, LiteralString,
    LocalIdentifier, Method, MethodCall, NamedArgument, NullSafeMethodCall, NullSafePropertyAccess,
    PlainProperty, Program, PropertyAccess, StaticMethodCall,
};
use mago_syntax::token::TokenKind;
use mago_syntax::walker::Walker;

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

pub(super) fn collect(program: &Program<'_>, file: FileId, source: &str) -> Vec<Capture> {
    let mut roles = Roles::default();
    CaptureWalker.walk_program(program, &mut roles);
    debug_assert!(roles.pending.is_empty());

    let mut contextual = roles.ordered.as_slice();
    let mut captures = Vec::new();
    let mut emit = |range: ByteRange, kind| {
        if range.is_empty() {
            return;
        }
        // At equal ranges the lexer precedes the CST, including duplicate strings.
        while let Some((&role, rest)) = contextual.split_first()
            && (role.range.start, Reverse(role.range.end)) < (range.start, Reverse(range.end))
        {
            captures.push(role);
            contextual = rest;
        }
        captures.push(Capture {
            range,
            kind: CaptureId(kind as u32),
        });
    };
    for token in crate::collect::tokens(file, source) {
        let start = token.start.offset;
        let end = start + token.value.len() as u32;
        let kind = match token.kind {
            TokenKind::OpenTag
            | TokenKind::ShortOpenTag
            | TokenKind::EchoTag
            | TokenKind::CloseTag => Some(Kind::Tag),
            TokenKind::LiteralInteger | TokenKind::LiteralFloat | TokenKind::OffsetNumber => {
                Some(Kind::Number)
            }
            TokenKind::LiteralString
            | TokenKind::PartialLiteralString
            | TokenKind::StringPart
            | TokenKind::DoubleQuote
            | TokenKind::DocumentStart(_)
            | TokenKind::DocumentEnd => Some(Kind::String),
            TokenKind::True | TokenKind::False | TokenKind::Null => Some(Kind::ConstantBuiltin),
            TokenKind::Variable | TokenKind::StringVariableName => {
                let variable = ByteRange { start, end };
                if token.value == b"$" {
                    emit(variable, Kind::Operator);
                }
                emit(variable, Kind::Variable);
                if token.value.starts_with(b"$") && token.value.len() > 1 {
                    emit((start..start + 1).into(), Kind::Operator);
                }
                if token.value == b"$this" {
                    emit((start + 1..end).into(), Kind::VariableBuiltin);
                }
                None
            }
            TokenKind::LeftParenthesis
            | TokenKind::RightParenthesis
            | TokenKind::LeftBracket
            | TokenKind::RightBracket
            | TokenKind::LeftBrace
            | TokenKind::RightBrace => Some(Kind::Bracket),
            TokenKind::Self_ | TokenKind::Parent => Some(Kind::Constructor),
            TokenKind::Array | TokenKind::List => Some(Kind::FunctionBuiltin),
            kind if kind.is_comment() => Some(Kind::Comment),
            kind if kind.is_magic_constant() => Some(Kind::ConstantBuiltin),
            kind if kind.is_cast() => {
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
                None
            }
            kind if keyword(kind) => Some(Kind::Keyword),
            kind if operator(kind) => Some(Kind::Operator),
            TokenKind::InlineText => None,
            TokenKind::Identifier
            | TokenKind::QualifiedIdentifier
            | TokenKind::FullyQualifiedIdentifier => {
                for (offset, segment) in identifier_segments(token.value) {
                    let range = ByteRange {
                        start: start + offset as u32,
                        end: start + (offset + segment.len()) as u32,
                    };
                    if segment.first().is_some_and(u8::is_ascii_uppercase) {
                        emit(range, Kind::Constructor);
                    }
                    let constant = segment.strip_prefix(b"_").unwrap_or(segment);
                    if constant.len() >= 2
                        && constant[0].is_ascii_uppercase()
                        && constant[1..]
                            .iter()
                            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
                    {
                        emit(range, Kind::Constant);
                    }
                }
                None
            }
            _ => None,
        };
        if let Some(kind) = kind {
            emit(ByteRange { start, end }, kind);
        }
    }
    captures.extend_from_slice(contextual);
    captures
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
}

impl Roles {
    fn leaf(&mut self, node: &impl HasSpan) {
        if let Some(role) = self.pending.pop_if(|role| role.range == range(node)) {
            self.ordered.push(role);
        }
    }
}

fn range(node: &impl HasSpan) -> ByteRange {
    let span = node.span();
    (span.start.offset..span.end.offset).into()
}

fn mark(captures: &mut Vec<Capture>, node: &impl HasSpan, kind: Kind) {
    let range = range(node);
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

struct CaptureWalker;

impl<'ast, 'arena> Walker<'ast, 'arena, Roles> for CaptureWalker {
    fn walk_in_local_identifier(&self, node: &'ast LocalIdentifier<'arena>, roles: &mut Roles) {
        roles.leaf(node);
    }

    fn walk_in_direct_variable(&self, node: &'ast DirectVariable<'arena>, roles: &mut Roles) {
        roles.leaf(node);
    }

    fn walk_in_hint(&self, hint: &'ast Hint<'arena>, roles: &mut Roles) {
        match hint {
            Hint::Identifier(name) => mark(&mut roles.ordered, name, Kind::Type),
            Hint::Self_(name) | Hint::Parent(name) | Hint::Static(name) => {
                mark(&mut roles.ordered, name, Kind::Type)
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

    fn walk_in_plain_property(&self, node: &'ast PlainProperty<'arena>, roles: &mut Roles) {
        for item in node.items.iter().rev() {
            mark(&mut roles.pending, item.variable(), Kind::Property);
        }
    }

    fn walk_in_class_constant_access(
        &self,
        node: &'ast ClassConstantAccess<'arena>,
        roles: &mut Roles,
    ) {
        if let ClassLikeConstantSelector::Identifier(name) = &node.constant
            && !name.value.eq_ignore_ascii_case(b"class")
        {
            mark(&mut roles.pending, name, Kind::Constant);
        }
    }

    fn walk_in_named_argument(&self, node: &'ast NamedArgument<'arena>, roles: &mut Roles) {
        mark(&mut roles.ordered, &node.name, Kind::Parameter);
    }

    fn walk_in_instantiation(&self, node: &'ast Instantiation<'arena>, roles: &mut Roles) {
        if let Expression::Self_(keyword) | Expression::Parent(keyword) = node.class {
            mark(&mut roles.ordered, keyword, Kind::Constructor);
        }
    }

    fn walk_in_composite_string(&self, node: &'ast CompositeString<'arena>, roles: &mut Roles) {
        mark(&mut roles.ordered, node, Kind::String);
    }

    fn walk_in_literal_string(&self, node: &'ast LiteralString<'arena>, roles: &mut Roles) {
        mark(&mut roles.ordered, node, Kind::String);
    }
}

fn keyword(kind: TokenKind) -> bool {
    kind.is_keyword()
        && !matches!(
            kind,
            TokenKind::Self_
                | TokenKind::Parent
                | TokenKind::True
                | TokenKind::False
                | TokenKind::Null
                | TokenKind::Array
                | TokenKind::List
                | TokenKind::Callable
                | TokenKind::Isset
                | TokenKind::Unset
                | TokenKind::Empty
                | TokenKind::Eval
                | TokenKind::Die
                | TokenKind::Exit
                | TokenKind::HaltCompiler
                | TokenKind::From
        )
}

fn operator(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Equal
            | TokenKind::PlusEqual
            | TokenKind::MinusEqual
            | TokenKind::AsteriskEqual
            | TokenKind::SlashEqual
            | TokenKind::PercentEqual
            | TokenKind::AsteriskAsteriskEqual
            | TokenKind::DotEqual
            | TokenKind::QuestionQuestionEqual
            | TokenKind::AmpersandEqual
            | TokenKind::PipeEqual
            | TokenKind::CaretEqual
            | TokenKind::LeftShiftEqual
            | TokenKind::RightShiftEqual
            | TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Asterisk
            | TokenKind::Slash
            | TokenKind::Percent
            | TokenKind::AsteriskAsterisk
            | TokenKind::Dot
            | TokenKind::EqualEqual
            | TokenKind::BangEqual
            | TokenKind::EqualEqualEqual
            | TokenKind::BangEqualEqual
            | TokenKind::LessThan
            | TokenKind::GreaterThan
            | TokenKind::LessThanEqual
            | TokenKind::GreaterThanEqual
            | TokenKind::LessThanEqualGreaterThan
            | TokenKind::AmpersandAmpersand
            | TokenKind::PipePipe
            | TokenKind::Bang
            | TokenKind::QuestionQuestion
            | TokenKind::Question
            | TokenKind::Colon
            | TokenKind::Ampersand
            | TokenKind::Pipe
            | TokenKind::Caret
            | TokenKind::Tilde
            | TokenKind::LeftShift
            | TokenKind::RightShift
            | TokenKind::PlusPlus
            | TokenKind::MinusMinus
            | TokenKind::At
            | TokenKind::Dollar
    )
}
