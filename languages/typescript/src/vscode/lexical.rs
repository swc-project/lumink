use swc_next_ecma_ast::Span;
use swc_next_ecma_parser::TokenTag;

use super::{
    plan::{Plan, Scopes},
    scopes,
};

pub(super) fn classify(tag: TokenTag, text: &str) -> Scopes {
    use TokenTag as T;
    match tag {
        T::Eof
        | T::StringLiteral
        | T::NoSubstitutionTemplate
        | T::TemplateHead
        | T::TemplateMiddle
        | T::TemplateTail
        | T::RegexLiteral => scopes!(),
        T::True | T::False => scopes!("constant.language.boolean.ts"),
        T::NullLiteral => scopes!("constant.language.null.ts"),
        T::This | T::Super => scopes!("variable.language.this.ts"),
        T::Const | T::Let | T::Var => scopes!("storage.type.ts"),
        T::Function => scopes!("storage.type.function.ts"),
        T::Return | T::Yield => scopes!("keyword.control.flow.ts"),
        T::If | T::Else => scopes!("keyword.control.conditional.ts"),
        T::For | T::While | T::Do | T::Break | T::Continue => scopes!("keyword.control.loop.ts"),
        T::Try | T::Catch | T::Finally | T::Throw => scopes!("keyword.control.trycatch.ts"),
        T::Switch | T::Case | T::Default => scopes!("keyword.control.switch.ts"),
        T::Import => scopes!("keyword.control.import.ts"),
        T::From => scopes!("keyword.control.from.ts"),
        T::Class => scopes!("storage.type.class.ts"),
        T::Interface => scopes!("storage.type.interface.ts"),
        T::Type => scopes!("storage.type.type.ts"),
        T::Keyof => scopes!("keyword.operator.expression.keyof.ts"),
        T::Export => scopes!("keyword.control.export.ts"),
        T::As => scopes!("keyword.control.as.ts"),
        T::Satisfies => scopes!("keyword.control.satisfies.ts"),
        T::Async => scopes!("storage.modifier.async.ts"),
        T::Await => scopes!("keyword.control.flow.ts"),
        T::New => scopes!("keyword.operator.new.ts"),
        T::Typeof | T::Void | T::Delete => scopes!("keyword.operator.expression.ts"),
        T::Instanceof => scopes!("keyword.operator.expression.instanceof.ts"),
        T::In => scopes!("keyword.operator.expression.in.ts"),
        T::LeftParen | T::RightParen => scopes!("meta.brace.round.ts"),
        T::LeftBracket | T::RightBracket => scopes!("meta.brace.square.ts"),
        T::LeftBrace | T::RightBrace => scopes!("punctuation.definition.block.ts"),
        T::Semicolon => scopes!("punctuation.terminator.statement.ts"),
        T::Comma => scopes!("punctuation.separator.comma.ts"),
        T::Dot => scopes!("punctuation.accessor.ts"),
        T::OptionalChaining => scopes!("punctuation.accessor.optional.ts"),
        T::Colon => scopes!("punctuation.separator.key-value.ts"),
        T::Question => scopes!("keyword.operator.ternary.ts"),
        T::Spread => scopes!("keyword.operator.spread.ts"),
        T::Arrow => scopes!("storage.type.function.arrow.ts"),
        T::Increment | T::Decrement => scopes!("keyword.operator.increment.ts"),
        _ if tag.is_numeric_literal() => {
            if text.starts_with("0x") || text.starts_with("0X") {
                scopes!("constant.numeric.hex.ts")
            } else if text.starts_with("0b") || text.starts_with("0B") {
                scopes!("constant.numeric.binary.ts")
            } else if text.starts_with("0o") || text.starts_with("0O") {
                scopes!("constant.numeric.octal.ts")
            } else {
                scopes!("constant.numeric.decimal.ts")
            }
        }
        _ if tag.is_assignment_operator() => scopes!("keyword.operator.assignment.ts"),
        _ if tag.is_logical_operator() => scopes!("keyword.operator.logical.ts"),
        _ if tag.is_binary_operator() => match text {
            "==" | "===" | "!=" | "!==" => scopes!("keyword.operator.comparison.ts"),
            "<" | ">" | "<=" | ">=" => scopes!("keyword.operator.relational.ts"),
            "&" | "|" | "^" => scopes!("keyword.operator.bitwise.ts"),
            "<<" | ">>" | ">>>" => scopes!("keyword.operator.bitwise.shift.ts"),
            _ => scopes!("keyword.operator.arithmetic.ts"),
        },
        _ if tag.is_unary_operator() => scopes!("keyword.operator.logical.ts"),
        _ if tag.is_keyword() => scopes!("storage.modifier.ts"),
        _ => scopes!(),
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
