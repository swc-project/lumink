//! Function headers and declarations provide the enclosing scopes for
//! each token, including those inside an incomplete function.

mod comments;
mod events;
mod lexical;
pub(super) use events::Events;

use lumink_core::{ByteRange, InvalidOutput, VscodeSyntax};
use lumink_parser_lua::{Role, TokenKind as T};
use scope_ids::{Builder, Scopes, scopes};

lumink_scope_macros::scope_catalog!(crate::vscode);

fn header_token(
    plan: &mut Builder,
    source: &str,
    kind: T,
    range: ByteRange,
    parameters: ByteRange,
) {
    if kind == T::Name {
        let scopes: Scopes = if range.start >= parameters.start {
            scopes!("variable.parameter.function.lua")
        } else if suffix(source, range.end).starts_with(':') {
            scopes!("entity.name.class.lua")
        } else {
            scopes!("entity.name.function.lua")
        };
        plan.push_layer(range, scopes);
        return;
    }
    let scopes: Scopes = match kind {
        T::LogicalOr => {
            // The lexer keeps the adjacent bars as one token, while the
            // parameter layer distinguishes its opening and closing bytes.
            plan.push_layer(
                (range.start..range.start + 1).into(),
                scopes!("punctuation.definition.parameters.begin.lua"),
            );
            plan.push_layer(
                (range.start + 1..range.end).into(),
                scopes!("punctuation.definition.parameters.finish.lua"),
            );
            return;
        }
        T::BitOr if range.start == parameters.start => {
            scopes!("punctuation.definition.parameters.begin.lua")
        }
        T::BitOr => scopes!("punctuation.definition.parameters.finish.lua"),
        T::LeftParen => scopes!("punctuation.definition.parameters.begin.lua"),
        T::RightParen => scopes!("punctuation.definition.parameters.finish.lua"),
        T::Comma => scopes!("punctuation.separator.arguments.lua"),
        T::Dots
            if !suffix(source, range.end)
                .starts_with(|c: char| c == '_' || c.is_ascii_alphabetic()) =>
        {
            scopes!()
        }
        _ => lexical::classify(kind),
    };
    plan.push_layer(range, scopes);
}

#[inline(always)]
fn lexical_token(plan: &mut Builder, source: &str, kind: T, range: ByteRange) {
    if matches!(kind, T::String | T::LongString) {
        lexical::string(plan, source, range, kind == T::LongString);
    } else if kind == T::Number {
        if range.end == range.start + 1 {
            plan.push_layer(range, scopes!("constant.numeric.float.lua"));
        } else {
            lexical::number(plan, source, range);
        }
    } else if kind == T::Shebang {
        plan.push_layer(range, scopes!("comment.line.shebang.lua"));
        let prefix = source.floor_char_boundary((range.start as usize + 2).min(range.end as usize));
        plan.push_layer(
            (range.start..prefix as u32).into(),
            scopes!("punctuation.definition.comment.lua"),
        );
    } else if kind == T::Goto {
        plan.push_layer(range, scopes!("keyword.control.goto.lua"));
    } else {
        plan.push_layer(range, lexical::classify(kind));
    }
}

#[inline(always)]
fn name_scopes(
    source: &str,
    range: ByteRange,
    role: Role,
    following: T,
    assigned_function: bool,
) -> Scopes {
    if role == Role::Goto {
        return scopes!("string.tag.lua");
    }
    let prefix = &source.as_bytes()[..range.start as usize];
    let member = prefix.ends_with(b":") || prefix.ends_with(b".") && !prefix.ends_with(b"..");
    if !member && range.end - range.start > 1 {
        let text = &source.as_bytes()[range.start as usize..range.end as usize];
        if matches!(text, b"_G" | b"_ENV" | b"_VERSION") {
            return scopes!("constant.language.lua");
        }
        if text == b"self" {
            return scopes!("variable.language.self.lua");
        }
        let assigned = following == T::Assign;
        if !assigned && lexical::builtin(text) {
            return scopes!("support.function.lua");
        }
        if !assigned && text == b"async" {
            return scopes!("entity.name.tag.lua");
        }
    }
    let called = match following {
        T::LeftParen | T::LeftBrace | T::String => true,
        T::LongString => suffix(source, range.end).starts_with("[["),
        T::Safe => matches!(role, Role::Callee | Role::FieldCallee | Role::Method),
        _ => false,
    };
    if called {
        return scopes!("support.function.any-method.lua");
    }
    if matches!(following, T::Colon | T::DbColon)
        && source[range.end as usize..]
            .trim_start_matches([' ', '\t'])
            .starts_with(':')
    {
        return scopes!("entity.name.class.lua");
    }
    if assigned_function {
        return scopes!("entity.name.function.lua");
    }
    if member {
        scopes!("entity.other.attribute.lua")
    } else {
        scopes!("variable.other.lua")
    }
}

fn library_scopes(source: &str, range: ByteRange) -> Option<(ByteRange, Scopes)> {
    let text = &source[range.start as usize..range.end as usize];
    let scopes = lexical::library(text)?;
    let next = suffix(source, range.end);
    if scopes == scopes!("support.function.library.lua")
        && next.starts_with('=')
        && !next.starts_with("==")
    {
        return None;
    }
    Some((range, scopes))
}

fn suffix(source: &str, end: u32) -> &str {
    source[end as usize..].trim_start_matches(char::is_whitespace)
}
