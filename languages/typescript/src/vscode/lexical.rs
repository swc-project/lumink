use swc_next_ecma_ast::Span;
use swc_next_ecma_parser::{Token, TokenTag};

use crate::token_index::lexical_roles;

use super::{
    plan::{Plan, Scopes},
    scopes,
};

#[derive(Clone, Copy)]
pub(super) enum Role {
    Plain(Scopes),
    Number,
    LogicalAssignment,
}

pub(super) fn classify(tag: TokenTag) -> Role {
    use Role::{LogicalAssignment, Number, Plain};
    lexical_roles! {
        tag, default: Role = Plain(scopes!()),
        Plain(scopes!()) => [
            Eof, StringLiteral, NoSubstitutionTemplate, TemplateHead, TemplateMiddle, TemplateTail,
            RegexLiteral, At, Identifier, PrivateIdentifier, Accessor, Constructor, JsxIdentifier,
            JsxText,
        ],
        Plain(scopes!("constant.language.boolean.true.ts")) => [True],
        Plain(scopes!("constant.language.boolean.false.ts")) => [False],
        Plain(scopes!("constant.language.null.ts")) => [NullLiteral],
        Plain(scopes!("variable.language.this.ts")) => [This],
        Plain(scopes!("variable.language.super.ts")) => [Super],
        Plain(scopes!("storage.type.ts")) => [Const, Let, Var],
        Plain(scopes!("storage.type.function.ts")) => [Function],
        Plain(scopes!("keyword.control.flow.ts")) => [Return, Yield, Await],
        Plain(scopes!("keyword.other.debugger.ts")) => [Debugger],
        Plain(scopes!("keyword.control.with.ts")) => [With],
        Plain(scopes!("keyword.control.conditional.ts")) => [If, Else],
        Plain(scopes!("keyword.control.loop.ts")) => [For, While, Do, Break, Continue],
        Plain(scopes!("keyword.control.trycatch.ts")) => [Try, Catch, Finally, Throw],
        Plain(scopes!("keyword.control.switch.ts")) => [Switch, Case, Default],
        Plain(scopes!("keyword.control.import.ts")) => [Import],
        Plain(scopes!("keyword.control.from.ts")) => [From],
        Plain(scopes!("storage.type.class.ts")) => [Class],
        Plain(scopes!("storage.type.interface.ts")) => [Interface],
        Plain(scopes!("storage.type.type.ts")) => [Type],
        Plain(scopes!("keyword.operator.expression.keyof.ts")) => [Keyof],
        Plain(scopes!("keyword.control.export.ts")) => [Export],
        Plain(scopes!("keyword.control.as.ts")) => [As],
        Plain(scopes!("keyword.control.satisfies.ts")) => [Satisfies],
        Plain(scopes!("storage.modifier.async.ts")) => [Async],
        Plain(scopes!("keyword.operator.new.ts")) => [New],
        Plain(scopes!("keyword.operator.expression.typeof.ts")) => [Typeof],
        Plain(scopes!("keyword.operator.expression.void.ts")) => [Void],
        Plain(scopes!("keyword.operator.expression.delete.ts")) => [Delete],
        Plain(scopes!("keyword.operator.expression.instanceof.ts")) => [Instanceof],
        Plain(scopes!("keyword.operator.expression.in.ts")) => [In],
        Plain(scopes!("meta.brace.round.ts")) => [LeftParen, RightParen],
        Plain(scopes!("meta.brace.square.ts")) => [LeftBracket, RightBracket],
        Plain(scopes!("punctuation.definition.block.ts")) => [LeftBrace, RightBrace],
        Plain(scopes!("punctuation.terminator.statement.ts")) => [Semicolon],
        Plain(scopes!("punctuation.separator.comma.ts")) => [Comma],
        Plain(scopes!("punctuation.accessor.ts")) => [Dot],
        Plain(scopes!("punctuation.accessor.optional.ts")) => [OptionalChaining],
        Plain(scopes!("punctuation.separator.key-value.ts")) => [Colon],
        Plain(scopes!("keyword.operator.ternary.ts")) => [Question],
        Plain(scopes!("keyword.operator.spread.ts")) => [Spread],
        Plain(scopes!("storage.type.function.arrow.ts")) => [Arrow],
        Plain(scopes!("keyword.operator.increment.ts")) => [Increment],
        Plain(scopes!("keyword.operator.decrement.ts")) => [Decrement],
        Plain(scopes!("keyword.operator.assignment.compound.ts")) => [
            PlusAssign, MinusAssign, StarAssign, SlashAssign, PercentAssign,
        ],
        Plain(scopes!("keyword.operator.assignment.compound.bitwise.ts")) => [
            BitwiseAndAssign, BitwiseOrAssign, BitwiseXorAssign, LeftShiftAssign, RightShiftAssign,
            UnsignedRightShiftAssign,
        ],
        Plain(scopes!("keyword.operator.bitwise.ts")) => [
            BitwiseNot, BitwiseAnd, BitwiseOr, BitwiseXor,
        ],
        Plain(scopes!("keyword.operator.assignment.ts")) => [Assign, ExponentAssign],
        Plain(scopes!("keyword.operator.comparison.ts")) => [
            Equal, NotEqual, StrictEqual, StrictNotEqual,
        ],
        Plain(scopes!("keyword.operator.relational.ts")) => [
            LessThan, GreaterThan, LessThanEqual, GreaterThanEqual,
        ],
        Plain(scopes!("keyword.operator.bitwise.shift.ts")) => [
            LeftShift, RightShift, UnsignedRightShift,
        ],
        Plain(scopes!("keyword.operator.logical.ts")) => [
            LogicalAnd, LogicalOr, NullishCoalescing, LogicalNot,
        ],
        Plain(scopes!("keyword.operator.arithmetic.ts")) => [
            Plus, Minus, Star, Slash, Percent, Exponent,
        ],
        Number => [NumericLiteral, HexLiteral, OctalLiteral, BinaryLiteral, BigIntLiteral],
        LogicalAssignment => [NullishAssign, LogicalAndAssign, LogicalOrAssign],
        Plain(scopes!("storage.modifier.ts")) => [
            Using, Extends, Static, Enum, Public, Private, Protected, Implements, Package,
            Namespace, Assert, Source, Defer, Of, Get, Set, Declare, Abstract, Override, Readonly,
            Unique, Infer, Out, Asserts, Intrinsic, Is, Global, Module, Require, Any, Bigint,
            Boolean, Never, Number, Object, String, Symbol, Undefined, Unknown,
        ],
    }
}

#[cold]
pub(super) fn logical_assignment(plan: &mut Plan, span: Span) {
    plan.token(
        Span::new(span.start, span.end - 1),
        scopes!("keyword.operator.logical.ts"),
    );
    plan.token(
        Span::new(span.end - 1, span.end),
        scopes!("keyword.operator.assignment.ts"),
    );
}

#[inline(never)]
pub(super) fn number(plan: &mut Plan, source: &str, token: Token, leaf: Option<Scopes>) {
    let span = token.span();
    let scopes = leaf.unwrap_or_else(|| match token.text(source).as_bytes() {
        [b'0', b'x' | b'X', ..] => scopes!("constant.numeric.hex.ts"),
        [b'0', b'b' | b'B', ..] => scopes!("constant.numeric.binary.ts"),
        [b'0', b'o' | b'O', ..] => scopes!("constant.numeric.octal.ts"),
        _ => scopes!("constant.numeric.decimal.ts"),
    });
    plan.token(span, scopes);
    if token.tag() == TokenTag::BigIntLiteral {
        plan.token(
            Span::new(span.end - 1, span.end),
            scopes!("storage.type.numeric.bigint.ts"),
        );
    }
}

pub(super) fn string(plan: &mut Plan, source: &str, span: Span, jsx: bool) {
    let text = &source[span.start as usize..span.end as usize];
    let scope = match text.as_bytes().first() {
        Some(b'\'') => scopes!("string.quoted.single.ts"),
        _ => scopes!("string.quoted.double.ts"),
    };
    plan.add(span, scope);
    plan.add(
        Span::new(span.start, span.start + 1),
        scopes!("punctuation.definition.string.begin.ts"),
    );
    let mut escapes = escapes(source, span).peekable();
    if jsx {
        crate::jsx::entities(source, span, |entity| {
            while let Some(escape) = escapes.next_if(|escape| escape.start < entity.start) {
                plan.add(escape, scopes!("constant.character.escape.ts"));
            }
            super::jsx::entity(plan, entity);
        });
    }
    for escape in escapes {
        plan.add(escape, scopes!("constant.character.escape.ts"));
    }
    if text.len() > 1 && text.as_bytes().first() == text.as_bytes().last() {
        plan.add(
            Span::new(span.end - 1, span.end),
            scopes!("punctuation.definition.string.end.ts"),
        );
    }
}

pub(super) fn escapes(source: &str, span: Span) -> impl Iterator<Item = Span> + '_ {
    let text = &source[span.start as usize..span.end as usize];
    let mut cursor = 0;
    text.match_indices('\\').filter_map(move |(offset, _)| {
        if offset < cursor {
            return None;
        }
        let length = crate::syntax::escape_payload_len(&text[offset + 1..])?;
        cursor = offset + length + 1;
        Some(Span::new(
            span.start + offset as u32,
            span.start + cursor as u32,
        ))
    })
}
