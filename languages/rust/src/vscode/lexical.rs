//! Context-sensitive token leaves and punctuation.

use ra_ap_syntax::SyntaxKind;

use super::{Projection, Region, Role, Scopes, Token, scopes};

impl Projection<'_> {
    pub(super) fn word(&mut self, index: usize, region: Region) -> bool {
        let token = self.tokens[index];
        let text = token.text;
        let identifier = token.kind == SyntaxKind::IDENT;
        if !identifier
            && (!text
                .as_bytes()
                .first()
                .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
                || !text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'#')))
        {
            return false;
        }
        let next = &self.source.as_bytes()[token.end() as usize..];
        let local = match text {
            "Self" | "self" if region != Region::Import => {
                scopes!("variable.language.self.rust")
            }
            "super" if region != Region::Import => scopes!("variable.language.super.rust"),
            "Some" | "None"
                if matches!(
                    region,
                    Region::Root
                        | Region::Function
                        | Region::Call
                        | Region::Attribute
                        | Region::Boxed
                ) =>
            {
                scopes!("entity.name.type.option.rust")
            }
            "Ok" | "Err"
                if matches!(
                    region,
                    Region::Root
                        | Region::Function
                        | Region::Call
                        | Region::Attribute
                        | Region::Boxed
                ) =>
            {
                scopes!("entity.name.type.result.rust")
            }
            _ => scopes!(),
        };
        if !local.is_empty() {
            self.leaf(index, local);
            return true;
        }
        if region.constants() && caps(text) {
            self.leaf(index, scopes!("constant.other.caps.rust"));
            return true;
        }
        if region == Region::Root
            && text == "const"
            && token.role != Role::PointerQualifier
            && let Some(name) = self.after_space(index)
            && type_name(self.tokens[name].text)
            && !self.tokens[name].text.starts_with('_')
        {
            self.leaf(index, scopes!("storage.type.rust"));
            // A later word visit keeps the default constant classification.
            let name_token = self.tokens[name];
            self.add(
                (name_token.start..name_token.end()).into(),
                scopes!("constant.other.caps.rust"),
            );
            self.covered_until = name_token.end();
            return true;
        }
        if region.functions() && text == "pub" {
            self.leaf(index, scopes!("storage.modifier.visibility.rust"));
            return true;
        }
        // Signatures and calls consult keywords before nested function
        // patterns. The root grammar does the reverse, including recovery.
        if region != Region::Root && region.keywords() {
            let scopes = keyword(text);
            if !scopes.is_empty() {
                self.leaf(index, scopes);
                return true;
            }
        }
        if region.functions()
            && identifier
            && (next.starts_with(b"(") || token.role == Role::GenericCall)
        {
            self.enter(token, Region::Call, scopes!("meta.function.call.rust"));
            self.leaf(index, scopes!("entity.name.function.rust"));
            return true;
        }
        if region.types() && next.starts_with(b"<") && type_name(text) {
            self.enter(token, Region::Type, scopes!());
            self.leaf(index, scopes!("entity.name.type.rust"));
            return true;
        }
        if region.constants() && matches!(text, "true" | "false") {
            self.leaf(index, scopes!("constant.language.bool.rust"));
            return true;
        }
        if region == Region::Root {
            let scopes = keyword(text);
            if !scopes.is_empty() {
                self.leaf(index, scopes);
                return true;
            }
        }
        // Call arguments keep namespace precedence inside block expressions.
        let namespace = next.starts_with(b"::") && namespace_name(text);
        if namespace
            && matches!(
                self.contexts.last().expect("root context").region,
                Region::Use | Region::Function | Region::Call | Region::Type
            )
        {
            self.leaf(index, scopes!("entity.name.namespace.rust"));
            return true;
        }
        if region.types() {
            let scopes = match text {
                "f16" | "f32" | "f64" | "f128" | "i128" | "i16" | "i32" | "i64" | "i8"
                | "isize" | "u128" | "u16" | "u32" | "u64" | "u8" | "usize" => {
                    scopes!("storage.type.numeric.rust")
                }
                "bool" | "char" | "str" => scopes!("storage.type.primitive.rust"),
                _ if type_name(text) && !next.starts_with(b"!") => {
                    scopes!("entity.name.type.rust")
                }
                _ => scopes!(),
            };
            if !scopes.is_empty() {
                self.leaf(index, scopes);
                return true;
            }
        }
        if region.functions() && next.starts_with(b"!") && namespace_name(text) {
            self.add(
                (token.start..token.end() + 1).into(),
                scopes!("meta.macro.rust"),
            );
            self.add(
                (token.start..token.end() + 1).into(),
                if text.starts_with(|character: char| character.is_ascii_uppercase()) {
                    scopes!("entity.name.type.macro.rust")
                } else {
                    scopes!("entity.name.function.macro.rust")
                },
            );
            self.covered_until = token.end() + 1;
            return true;
        }
        if region.functions() && namespace {
            self.leaf(index, scopes!("entity.name.namespace.rust"));
            return true;
        }
        let plain = text.strip_prefix("r#").unwrap_or(text);
        let previous = self
            .source
            .as_bytes()
            .get(token.start.saturating_sub(1) as usize);
        let before_previous = self
            .source
            .as_bytes()
            .get(token.start.saturating_sub(2) as usize);
        if region.variables()
            && ((identifier && !plain.is_ascii())
                || plain
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'))
            && (previous != Some(&b'.') || before_previous == Some(&b'.'))
        {
            self.leaf(index, scopes!("variable.other.rust"));
        }
        true
    }

    pub(super) fn operator(&self, index: usize, region: Region) -> (u32, Scopes) {
        let token = self.tokens[index];
        let tail = &self.source[token.start as usize..];
        if region.keywords() {
            for operator in ["<<=", ">>=", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|="] {
                if tail.starts_with(operator) {
                    return (
                        operator.len() as u32,
                        scopes!("keyword.operator.assignment.rust"),
                    );
                }
            }
            match tail.as_bytes() {
                [b'|', b'|', rest @ ..] | [b'&', b'&', rest @ ..] if !rest.starts_with(b"=") => {
                    return (2, scopes!("keyword.operator.logical.rust"));
                }
                [b'!', rest @ ..] if !rest.starts_with(b"=") => {
                    return (1, scopes!("keyword.operator.logical.rust"));
                }
                [b'<', b'<', ..] | [b'>', b'>', ..] => {
                    return (2, scopes!("keyword.operator.bitwise.rust"));
                }
                [b'^' | b'|', ..] => return (1, scopes!("keyword.operator.bitwise.rust")),
                _ => {}
            }
            for operator in ["==", "!=", "<=", ">="] {
                if tail.starts_with(operator) {
                    return (2, scopes!("keyword.operator.comparison.rust"));
                }
            }
            for (operator, scopes) in [
                ("::", scopes!("keyword.operator.namespace.rust")),
                ("->", scopes!("keyword.operator.arrow.skinny.rust")),
                ("<-", scopes!("keyword.operator.arrow.skinny.rust")),
                ("=>", scopes!("keyword.operator.arrow.fat.rust")),
                ("..=", scopes!("keyword.operator.range.rust")),
                ("...", scopes!("keyword.operator.range.rust")),
                ("..", scopes!("keyword.operator.range.rust")),
            ] {
                if tail.starts_with(operator) {
                    return (operator.len() as u32, scopes);
                }
            }
            let scopes = match token.text {
                "&" => scopes!("keyword.operator.borrow.and.rust"),
                "=" => scopes!("keyword.operator.assignment.equal.rust"),
                "+" | "%" | "-" | "/" => scopes!("keyword.operator.math.rust"),
                "*" if tail[1..].starts_with(|character: char| {
                    character.is_alphanumeric() || character == '_'
                }) =>
                {
                    scopes!("keyword.operator.dereference.rust")
                }
                "*" => scopes!("keyword.operator.math.rust"),
                "@" => scopes!("keyword.operator.subpattern.rust"),
                "." => scopes!("keyword.operator.access.dot.rust"),
                ":" => scopes!("keyword.operator.key-value.rust"),
                "$" => scopes!("keyword.operator.macro.dollar.rust"),
                "?" => scopes!("keyword.operator.question.rust"),
                "<" | ">"
                    if token.role == Role::Comparison
                        || comparison(self.source, &self.tokens, index, self.closed_at) =>
                {
                    scopes!("keyword.operator.comparison.rust")
                }
                _ => scopes!(),
            };
            if !scopes.is_empty() {
                return (1, scopes);
            }
        }
        (token.end() - token.start, punctuation(token.text))
    }
}

pub(super) fn function_name(text: &str) -> bool {
    let text = text.strip_prefix("r#").unwrap_or(text);
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn namespace_name(text: &str) -> bool {
    function_name(text) && !text.starts_with("r#")
}

pub(super) fn metavariable_name(text: &str) -> bool {
    text.starts_with(|character: char| character.is_ascii_alphabetic())
        && text
            .chars()
            .all(|character| character.is_alphanumeric() || character == '_')
}

pub(super) fn type_name(text: &str) -> bool {
    let plain = text.strip_prefix('_').unwrap_or(text);
    plain.starts_with(|character: char| character.is_ascii_uppercase())
        && plain
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn caps(text: &str) -> bool {
    text.as_bytes()
        .get(..2)
        .is_some_and(|start| start.iter().all(u8::is_ascii_uppercase))
        && text
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

pub(super) fn punctuation(text: &str) -> Scopes {
    match text {
        "," => scopes!("punctuation.comma.rust"),
        "{" | "}" => scopes!("punctuation.brackets.curly.rust"),
        "(" | ")" => scopes!("punctuation.brackets.round.rust"),
        ";" => scopes!("punctuation.semi.rust"),
        "[" | "]" => scopes!("punctuation.brackets.square.rust"),
        "<" | ">" => scopes!("punctuation.brackets.angle.rust"),
        _ => scopes!(),
    }
}

pub(super) fn keyword(text: &str) -> Scopes {
    match text {
        "await" | "break" | "continue" | "do" | "else" | "for" | "if" | "loop" | "match"
        | "return" | "try" | "while" | "yield" => scopes!("keyword.control.rust"),
        "extern" | "let" | "macro" | "mod" => scopes!("keyword.other.rust", "storage.type.rust"),
        "const" | "abstract" | "static" => scopes!("storage.modifier.rust"),
        "type" => scopes!("keyword.declaration.type.rust", "storage.type.rust"),
        "enum" => scopes!("keyword.declaration.enum.rust", "storage.type.rust"),
        "trait" => scopes!("keyword.declaration.trait.rust", "storage.type.rust"),
        "struct" => scopes!("keyword.declaration.struct.rust", "storage.type.rust"),
        "as" | "async" | "become" | "box" | "dyn" | "move" | "final" | "gen" | "impl" | "in"
        | "override" | "priv" | "ref" | "typeof" | "union" | "unsafe" | "unsized" | "use"
        | "virtual" | "where" => scopes!("keyword.other.rust"),
        "fn" => scopes!("keyword.other.fn.rust"),
        "crate" => scopes!("keyword.other.crate.rust"),
        "mut" => scopes!("storage.modifier.mut.rust"),
        _ => scopes!(),
    }
}

fn comparison(source: &str, tokens: &[Token<'_>], index: usize, closed_at: Option<u32>) -> bool {
    let Some(before) = index
        .checked_sub(2)
        .and_then(|index| tokens.get(index..index + 2))
    else {
        return false;
    };
    let Some(after) = tokens.get(index + 1..index + 3) else {
        return false;
    };
    // A closing context delimiter has already been consumed by its parent.
    // A comparison pattern can capture a plain grouping delimiter instead.
    if Some(before[0].end()) == closed_at {
        return false;
    }
    let spaces = |token: &Token<'_>| {
        !token.text.is_empty() && token.text.bytes().all(|byte| matches!(byte, b' ' | b'\t'))
    };
    spaces(&before[1])
        && spaces(&after[0])
        && source[..before[0].end() as usize].ends_with(|character: char| {
            character.is_alphanumeric() || matches!(character, '_' | ')' | ']' | '}')
        })
        && after[1].text.starts_with(|character: char| {
            character.is_alphanumeric() || matches!(character, '_' | '(' | '[' | '{')
        })
}

pub(super) fn mark_turbofish_calls(source: &str, tokens: &mut [Token<'_>]) {
    let mut closing = false;
    for token in tokens.iter_mut().rev() {
        if token.text.contains(['\n', '\r']) {
            closing = false;
        }
        let tail = &source[token.end() as usize..];
        if token.text == ">" && tail.starts_with('(') {
            closing = true;
        }
        if closing && tail.starts_with("::<") {
            token.role = Role::GenericCall;
        }
    }
}
