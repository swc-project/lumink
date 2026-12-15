use super::{Collector, Scopes, token_range};
use lumink_core::ByteRange;
use mago_syntax::token::{Token, TokenKind as K};

pub(super) fn token(plan: &mut Collector<'_>, token: Token<'_>) {
    let r = token_range(token);
    let text = token.value;
    let scopes: Scopes = match token.kind {
        K::InlineShebang => &["comment.line.shebang.php"],
        K::Variable | K::StringVariableName => {
            plan.variable(
                r,
                if text == b"$this" {
                    &["variable.language.this.php"]
                } else {
                    &["variable.other.php"]
                },
            );
            return;
        }
        K::LiteralInteger | K::LiteralFloat | K::OffsetNumber => {
            plan.layer(
                r,
                if text.starts_with(b"0x") || text.starts_with(b"0X") {
                    &["constant.numeric.hex.php"]
                } else if text.starts_with(b"0b") || text.starts_with(b"0B") {
                    &["constant.numeric.binary.php"]
                } else if text.starts_with(b"0o")
                    || text.starts_with(b"0O")
                    || (text.len() > 1
                        && text[0] == b'0'
                        && text[1].is_ascii_digit()
                        && token.kind != K::LiteralFloat)
                {
                    &["constant.numeric.octal.php"]
                } else {
                    &["constant.numeric.decimal.php"]
                },
            );
            if let Some(dot) = text.iter().position(|&b| b == b'.') {
                plan.layer(
                    (r.start + dot as u32..r.start + dot as u32 + 1).into(),
                    &["punctuation.separator.decimal.period.php"],
                );
            }
            return;
        }
        K::True | K::False | K::Null => &["constant.language.php"],
        K::Semicolon => &["punctuation.terminator.expression.php"],
        K::Comma => &["punctuation.separator.delimiter.php"],
        K::LeftParenthesis => &["punctuation.definition.begin.bracket.round.php"],
        K::RightParenthesis => &["punctuation.definition.end.bracket.round.php"],
        K::LeftBrace => &["punctuation.definition.begin.bracket.curly.php"],
        K::RightBrace => &["punctuation.definition.end.bracket.curly.php"],
        K::LeftBracket => &["punctuation.section.array.begin.php"],
        K::RightBracket => &["punctuation.section.array.end.php"],
        K::Dot => &["keyword.operator.string.php"],
        K::Colon => &["punctuation.separator.colon.php"],
        K::Question => &["keyword.operator.ternary.php"],
        K::QuestionQuestion => &["keyword.operator.null-coalescing.php"],
        K::ColonColon | K::MinusGreaterThan | K::QuestionMinusGreaterThan => {
            &["keyword.operator.class.php"]
        }
        K::EqualGreaterThan => &["keyword.operator.key.php"],
        K::Equal
        | K::PlusEqual
        | K::MinusEqual
        | K::AsteriskEqual
        | K::AsteriskAsteriskEqual
        | K::SlashEqual
        | K::PercentEqual
        | K::DotEqual
        | K::AmpersandEqual
        | K::PipeEqual
        | K::CaretEqual
        | K::LeftShiftEqual
        | K::RightShiftEqual
        | K::QuestionQuestionEqual => &["keyword.operator.assignment.php"],
        K::Plus | K::Minus | K::Asterisk | K::AsteriskAsterisk | K::Slash | K::Percent => {
            &["keyword.operator.arithmetic.php"]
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
        | K::LessThanEqualGreaterThan => &["keyword.operator.comparison.php"],
        K::Bang | K::AmpersandAmpersand | K::PipePipe | K::And | K::Or | K::Xor => {
            &["keyword.operator.logical.php"]
        }
        K::Ampersand | K::Pipe | K::Caret | K::Tilde | K::LeftShift | K::RightShift => {
            &["keyword.operator.bitwise.php"]
        }
        K::PlusPlus | K::MinusMinus => &["keyword.operator.increment-decrement.php"],
        K::At => &["keyword.operator.error-control.php"],
        K::Function | K::Fn => &["storage.type.function.php"],
        K::Class => &["storage.type.class.php"],
        K::Interface => &["storage.type.interface.php"],
        K::Trait => &["storage.type.trait.php"],
        K::Enum => &["storage.type.enum.php"],
        K::Const => &["storage.type.const.php"],
        K::Namespace => &["keyword.other.namespace.php"],
        K::Use => &["keyword.other.use.php"],
        K::Public => &[
            "storage.modifier.php",
            "storage.modifier.visibility.public.php",
        ],
        K::Protected => &[
            "storage.modifier.php",
            "storage.modifier.visibility.protected.php",
        ],
        K::Private => &[
            "storage.modifier.php",
            "storage.modifier.visibility.private.php",
        ],
        K::Static => &["storage.modifier.php", "storage.modifier.static.php"],
        K::Readonly => &["storage.modifier.php", "storage.modifier.readonly.php"],
        K::Abstract => &[
            "storage.modifier.php",
            "storage.modifier.inheritance.abstract.php",
        ],
        K::Final => &[
            "storage.modifier.php",
            "storage.modifier.inheritance.final.php",
        ],
        K::New => &["keyword.other.new.php"],
        K::Clone => &["keyword.other.clone.php"],
        K::Extends => &["storage.modifier.extends.php"],
        K::Implements => &["storage.modifier.implements.php"],
        K::As => &["keyword.operator.as.php"],
        K::Instanceof => &["keyword.operator.type.php"],
        K::Self_ | K::Parent => &["storage.type.php"],
        K::Echo | K::Print => &["support.function.construct.output.php"],
        K::Try | K::Throw | K::Finally => &["keyword.control.exception.php"],
        K::Catch => &["keyword.control.exception.catch.php"],
        K::If => &["keyword.control.if.php"],
        K::Else => &["keyword.control.else.php"],
        K::ElseIf => &["keyword.control.elseif.php"],
        K::Return => &["keyword.control.return.php"],
        K::For => &["keyword.control.for.php"],
        K::Foreach => &["keyword.control.foreach.php"],
        K::While => &["keyword.control.while.php"],
        K::Do => &["keyword.control.do.php"],
        K::Break => &["keyword.control.break.php"],
        K::Continue => &["keyword.control.continue.php"],
        K::Switch => &["keyword.control.switch.php"],
        K::Case => &["keyword.control.case.php"],
        K::Default => &["keyword.control.default.php"],
        K::Declare => &["keyword.control.declare.php"],
        K::Goto => &["keyword.control.goto.php"],
        K::Yield => &["keyword.control.yield.php"],
        kind if kind.is_magic_constant() => &["constant.language.php"],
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
                &["storage.type.php", "storage.type.cast.int.php"]
            } else if trimmed.eq_ignore_ascii_case(b"bool") {
                &["storage.type.php", "storage.type.cast.bool.php"]
            } else if trimmed.eq_ignore_ascii_case(b"float") {
                &["storage.type.php", "storage.type.cast.float.php"]
            } else if trimmed.eq_ignore_ascii_case(b"string") {
                &["storage.type.php", "storage.type.cast.string.php"]
            } else if trimmed.eq_ignore_ascii_case(b"array") {
                &["storage.type.php", "storage.type.cast.array.php"]
            } else if trimmed.eq_ignore_ascii_case(b"object") {
                &["storage.type.php", "storage.type.cast.object.php"]
            } else {
                &["storage.type.php"]
            };
            plan.layer(
                (r.start..r.start + 1).into(),
                &["punctuation.definition.storage-type.begin.bracket.round.php"],
            );
            plan.layer(ByteRange { start, end }, scopes);
            plan.layer(
                (r.end - 1..r.end).into(),
                &["punctuation.definition.storage-type.end.bracket.round.php"],
            );
            return;
        }
        K::Identifier | K::QualifiedIdentifier | K::FullyQualifiedIdentifier => {
            &["constant.other.php"]
        }
        _ => return,
    };
    plan.layer(r, scopes);
    if token.kind == K::InlineShebang {
        plan.layer(
            (r.start..(r.start + 2).min(r.end)).into(),
            &["punctuation.definition.comment.php"],
        );
    }
}
