use super::{Plan, Scopes, scopes, token_range};
use lumink_core::ByteRange;
use mago_syntax::token::{Token, TokenKind as K};

pub(super) fn token(plan: &mut Plan<'_>, token: Token<'_>) {
    let r = token_range(token);
    let text = token.value;
    let scopes: Scopes = match token.kind {
        K::InlineShebang => scopes!("comment.line.shebang.php"),
        K::Variable | K::StringVariableName | K::Dollar => {
            plan.variable(
                r,
                if text == b"$this" {
                    scopes!("variable.language.this.php")
                } else {
                    scopes!("variable.other.php")
                },
            );
            return;
        }
        K::LiteralInteger | K::LiteralFloat | K::OffsetNumber => {
            plan.layer(
                r,
                if text.starts_with(b"0x") || text.starts_with(b"0X") {
                    scopes!("constant.numeric.hex.php")
                } else if text.starts_with(b"0b") || text.starts_with(b"0B") {
                    scopes!("constant.numeric.binary.php")
                } else if text.starts_with(b"0o")
                    || text.starts_with(b"0O")
                    || (text.len() > 1
                        && text[0] == b'0'
                        && text[1].is_ascii_digit()
                        && token.kind != K::LiteralFloat)
                {
                    scopes!("constant.numeric.octal.php")
                } else {
                    scopes!("constant.numeric.decimal.php")
                },
            );
            if let Some(dot) = text.iter().position(|&b| b == b'.') {
                plan.layer(
                    (r.start + dot as u32..r.start + dot as u32 + 1).into(),
                    scopes!("punctuation.separator.decimal.period.php"),
                );
            }
            return;
        }
        K::True | K::False | K::Null => scopes!("constant.language.php"),
        K::Semicolon => scopes!("punctuation.terminator.expression.php"),
        K::Comma => scopes!("punctuation.separator.delimiter.php"),
        K::LeftParenthesis => scopes!("punctuation.definition.begin.bracket.round.php"),
        K::RightParenthesis => scopes!("punctuation.definition.end.bracket.round.php"),
        K::LeftBrace => scopes!("punctuation.definition.begin.bracket.curly.php"),
        K::RightBrace => scopes!("punctuation.definition.end.bracket.curly.php"),
        K::LeftBracket => scopes!("punctuation.section.array.begin.php"),
        K::RightBracket => scopes!("punctuation.section.array.end.php"),
        K::Dot | K::DotEqual => scopes!("keyword.operator.string.php"),
        K::DotDotDot => scopes!("keyword.operator.spread.php"),
        K::Colon => scopes!("punctuation.separator.colon.php"),
        K::Question => scopes!("keyword.operator.ternary.php"),
        K::QuestionQuestion => scopes!("keyword.operator.null-coalescing.php"),
        K::ColonColon | K::MinusGreaterThan | K::QuestionMinusGreaterThan => {
            scopes!("keyword.operator.class.php")
        }
        K::EqualGreaterThan => scopes!("keyword.operator.key.php"),
        K::Equal
        | K::PlusEqual
        | K::MinusEqual
        | K::AsteriskEqual
        | K::AsteriskAsteriskEqual
        | K::SlashEqual
        | K::PercentEqual
        | K::AmpersandEqual
        | K::PipeEqual
        | K::CaretEqual
        | K::LeftShiftEqual
        | K::RightShiftEqual
        | K::QuestionQuestionEqual => scopes!("keyword.operator.assignment.php"),
        K::Plus | K::Minus | K::Asterisk | K::AsteriskAsterisk | K::Slash | K::Percent => {
            scopes!("keyword.operator.arithmetic.php")
        }
        K::EqualEqual
        | K::EqualEqualEqual
        | K::BangEqual
        | K::BangEqualEqual
        | K::LessThan
        | K::LessThanEqual
        | K::GreaterThan
        | K::GreaterThanEqual
        | K::LessThanGreaterThan
        | K::LessThanEqualGreaterThan => scopes!("keyword.operator.comparison.php"),
        K::Bang | K::AmpersandAmpersand | K::PipePipe | K::And | K::Or | K::Xor => {
            scopes!("keyword.operator.logical.php")
        }
        K::Ampersand | K::Pipe | K::Caret | K::Tilde | K::LeftShift | K::RightShift => {
            scopes!("keyword.operator.bitwise.php")
        }
        K::PlusPlus | K::MinusMinus => scopes!("keyword.operator.increment-decrement.php"),
        K::At => scopes!("keyword.operator.error-control.php"),
        K::Function | K::Fn => scopes!("storage.type.function.php"),
        K::Class => scopes!("storage.type.class.php"),
        K::Interface => scopes!("storage.type.interface.php"),
        K::Trait => scopes!("storage.type.trait.php"),
        K::Enum => scopes!("storage.type.enum.php"),
        K::Const => scopes!("storage.type.const.php"),
        K::Namespace => scopes!("keyword.other.namespace.php"),
        K::Use => scopes!("keyword.other.use.php"),
        K::Public => scopes!(
            "storage.modifier.php",
            "storage.modifier.visibility.public.php"
        ),
        K::Protected => scopes!(
            "storage.modifier.php",
            "storage.modifier.visibility.protected.php"
        ),
        K::Private => scopes!(
            "storage.modifier.php",
            "storage.modifier.visibility.private.php"
        ),
        K::PrivateSet => scopes!(
            "storage.modifier.php",
            "storage.modifier.visibility.set.private.php"
        ),
        K::ProtectedSet => scopes!(
            "storage.modifier.php",
            "storage.modifier.visibility.set.protected.php"
        ),
        K::PublicSet => scopes!(
            "storage.modifier.php",
            "storage.modifier.visibility.set.public.php"
        ),
        K::Static => scopes!("storage.modifier.php", "storage.modifier.static.php"),
        K::Readonly => scopes!("storage.modifier.php", "storage.modifier.readonly.php"),
        K::Abstract => scopes!(
            "storage.modifier.php",
            "storage.modifier.inheritance.abstract.php"
        ),
        K::Final => scopes!(
            "storage.modifier.php",
            "storage.modifier.inheritance.final.php"
        ),
        K::New => scopes!("keyword.other.new.php"),
        K::Clone => scopes!("keyword.other.clone.php"),
        K::Extends => scopes!("storage.modifier.extends.php"),
        K::Implements => scopes!("storage.modifier.implements.php"),
        K::As => scopes!("keyword.operator.as.php"),
        K::Instanceof => scopes!("keyword.operator.type.php"),
        K::Self_ | K::Parent | K::Var => scopes!("storage.type.php"),
        K::Global => scopes!("storage.modifier.php", "storage.modifier.global.php"),
        K::Include | K::IncludeOnce | K::Require | K::RequireOnce => {
            scopes!("keyword.control.import.include.php")
        }
        K::Echo | K::Print => scopes!("support.function.construct.output.php"),
        K::Die => scopes!("keyword.control.die.php"),
        K::Exit => scopes!("keyword.control.exit.php"),
        K::Try | K::Throw | K::Finally => scopes!("keyword.control.exception.php"),
        K::Catch => scopes!("keyword.control.exception.catch.php"),
        K::If => scopes!("keyword.control.if.php"),
        K::Else => scopes!("keyword.control.else.php"),
        K::ElseIf => scopes!("keyword.control.elseif.php"),
        K::EndIf => scopes!("keyword.control.endif.php"),
        K::Return => scopes!("keyword.control.return.php"),
        K::For => scopes!("keyword.control.for.php"),
        K::Foreach => scopes!("keyword.control.foreach.php"),
        K::While => scopes!("keyword.control.while.php"),
        K::Do => scopes!("keyword.control.do.php"),
        K::Break => scopes!("keyword.control.break.php"),
        K::Continue => scopes!("keyword.control.continue.php"),
        K::Switch => scopes!("keyword.control.switch.php"),
        K::Case => scopes!("keyword.control.case.php"),
        K::Default => scopes!("keyword.control.default.php"),
        K::Declare => scopes!("keyword.control.declare.php"),
        K::Goto => scopes!("keyword.control.goto.php"),
        K::Yield => scopes!("keyword.control.yield.php"),
        kind if kind.is_magic_constant() => scopes!("constant.language.php"),
        kind if kind.is_comment() => {
            plan.comment(r, text);
            return;
        }
        kind if kind.is_cast() => {
            let inner = &text[1..text.len() - 1];
            let trimmed = inner.trim_ascii();
            let start = r.start + 1 + (inner.len() - inner.trim_ascii_start().len()) as u32;
            let end = start + trimmed.len() as u32;
            let scopes: Scopes = if trimmed.eq_ignore_ascii_case(b"int") {
                scopes!("storage.type.php", "storage.type.cast.int.php")
            } else if trimmed.eq_ignore_ascii_case(b"bool") {
                scopes!("storage.type.php", "storage.type.cast.bool.php")
            } else if trimmed.eq_ignore_ascii_case(b"float") {
                scopes!("storage.type.php", "storage.type.cast.float.php")
            } else if trimmed.eq_ignore_ascii_case(b"string") {
                scopes!("storage.type.php", "storage.type.cast.string.php")
            } else if trimmed.eq_ignore_ascii_case(b"array") {
                scopes!("storage.type.php", "storage.type.cast.array.php")
            } else if trimmed.eq_ignore_ascii_case(b"object") {
                scopes!("storage.type.php", "storage.type.cast.object.php")
            } else {
                scopes!("storage.type.php")
            };
            plan.layer(
                (r.start..r.start + 1).into(),
                scopes!("punctuation.definition.storage-type.begin.bracket.round.php"),
            );
            plan.layer(ByteRange { start, end }, scopes);
            plan.layer(
                (r.end - 1..r.end).into(),
                scopes!("punctuation.definition.storage-type.end.bracket.round.php"),
            );
            return;
        }
        K::Identifier | K::FullyQualifiedIdentifier => {
            super::builtins::constant(text.strip_prefix(b"\\").unwrap_or(text))
        }
        K::QualifiedIdentifier => scopes!("constant.other.php"),
        _ => return,
    };
    plan.layer(r, scopes);
    if token.kind == K::InlineShebang {
        plan.layer(
            (r.start..(r.start + 2).min(r.end)).into(),
            scopes!("punctuation.definition.comment.php"),
        );
    }
}
