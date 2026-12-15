//! Context-sensitive token leaves and punctuation.

use super::{Projection, Region, Scopes, Token};

impl Projection<'_> {
    pub(super) fn word(&mut self, index: usize, region: Region) -> bool {
        let token = self.tokens[index];
        let text = token.text;
        self.covered_until = token.end();
        if !text
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
            || !text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'#'))
        {
            return false;
        }
        let next = &self.source[token.end() as usize..];
        let local = match text {
            "Self" | "self" if region != Region::Import => &["variable.language.self.rust"][..],
            "super" if region != Region::Import => &["variable.language.super.rust"][..],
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
                &["entity.name.type.option.rust"][..]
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
                &["entity.name.type.result.rust"][..]
            }
            _ => &[],
        };
        if !local.is_empty() {
            self.leaf(index, local);
            return true;
        }
        if region.constants() && caps(text) {
            self.leaf(index, &["constant.other.caps.rust"]);
            return true;
        }
        if region == Region::Root
            && text == "const"
            && let Some(name) = self.after_space(index)
            && type_name(self.tokens[name].text)
            && !self.tokens[name].text.starts_with('_')
        {
            self.leaf(index, &["storage.type.rust"]);
            // A later word visit keeps the default constant classification.
            let name_token = self.tokens[name];
            self.add(
                (name_token.start..name_token.end()).into(),
                &["constant.other.caps.rust"],
            );
            self.covered_until = name_token.end();
            return true;
        }
        if region.functions() && text == "pub" {
            self.leaf(index, &["storage.modifier.visibility.rust"]);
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
            && function_name(text)
            && (next.starts_with('(') || token.turbofish_call)
        {
            self.enter(token.start, Region::Call, &["meta.function.call.rust"]);
            self.leaf(index, &["entity.name.function.rust"]);
            return true;
        }
        if region.types() && type_name(text) && next.starts_with('<') {
            self.enter(token.start, Region::Type, &[]);
            self.leaf(index, &["entity.name.type.rust"]);
            return true;
        }
        if region.keywords() {
            if region.constants() && matches!(text, "true" | "false") {
                self.leaf(index, &["constant.language.bool.rust"]);
                return true;
            }
            let scopes = keyword(text);
            if !scopes.is_empty() {
                self.leaf(index, scopes);
                return true;
            }
        }
        if matches!(region, Region::Use | Region::Function | Region::Call)
            && namespace_name(text)
            && next.starts_with("::")
        {
            self.leaf(index, &["entity.name.namespace.rust"]);
            return true;
        }
        if region.types() {
            let scopes = match text {
                "f32" | "f64" | "i128" | "i16" | "i32" | "i64" | "i8" | "isize" | "u128"
                | "u16" | "u32" | "u64" | "u8" | "usize" => &["entity.name.type.numeric.rust"][..],
                "bool" | "char" | "str" => &["entity.name.type.primitive.rust"][..],
                _ if type_name(text) && !next.starts_with('!') => &["entity.name.type.rust"][..],
                _ => &[],
            };
            if !scopes.is_empty() {
                self.leaf(index, scopes);
                return true;
            }
        }
        if region.functions() && namespace_name(text) && next.starts_with('!') {
            self.add((token.start..token.end() + 1).into(), &["meta.macro.rust"]);
            self.add(
                (token.start..token.end() + 1).into(),
                if text.starts_with(|character: char| character.is_ascii_uppercase()) {
                    &["entity.name.type.macro.rust"]
                } else {
                    &["entity.name.function.macro.rust"]
                },
            );
            self.covered_until = token.end() + 1;
            return true;
        }
        if region.functions() && namespace_name(text) && next.starts_with("::") {
            self.leaf(index, &["entity.name.namespace.rust"]);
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
            && plain
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            && (previous != Some(&b'.') || before_previous == Some(&b'.'))
        {
            self.leaf(index, &["variable.other.rust"]);
        }
        true
    }

    pub(super) fn operator(&self, index: usize, region: Region) -> (u32, Scopes) {
        let token = self.tokens[index];
        let tail = &self.source[token.start as usize..];
        if region.keywords() {
            for operator in ["<<=", ">>=", "+=", "-=", "*=", "/=", "%=", "^=", "&=", "|="] {
                if tail.starts_with(operator) {
                    return (operator.len() as u32, &["keyword.operator.assignment.rust"]);
                }
            }
            for operator in ["||", "&&", "<<", ">>", "^", "|", "!"] {
                if tail.starts_with(operator) && tail.as_bytes().get(operator.len()) != Some(&b'=')
                {
                    return (operator.len() as u32, &["keyword.operator.logical.rust"]);
                }
            }
            for operator in ["==", "!=", "<=", ">="] {
                if tail.starts_with(operator) {
                    return (2, &["keyword.operator.comparison.rust"]);
                }
            }
            for (operator, scopes) in [
                ("::", &["keyword.operator.namespace.rust"][..]),
                ("->", &["keyword.operator.arrow.skinny.rust"]),
                ("<-", &["keyword.operator.arrow.skinny.rust"]),
                ("=>", &["keyword.operator.arrow.fat.rust"]),
                ("..=", &["keyword.operator.range.rust"]),
                ("...", &["keyword.operator.range.rust"]),
                ("..", &["keyword.operator.range.rust"]),
            ] {
                if tail.starts_with(operator) {
                    return (operator.len() as u32, scopes);
                }
            }
            let scopes = match token.text {
                "&" => &["keyword.operator.borrow.and.rust"][..],
                "=" => &["keyword.operator.assignment.equal.rust"][..],
                "+" | "%" | "-" | "/" => &["keyword.operator.math.rust"][..],
                "*" if tail[1..].starts_with(|character: char| {
                    character.is_alphanumeric() || character == '_'
                }) =>
                {
                    &["keyword.operator.dereference.rust"][..]
                }
                "*" => &["keyword.operator.math.rust"][..],
                "@" => &["keyword.operator.subpattern.rust"][..],
                "." => &["keyword.operator.access.dot.rust"][..],
                ":" => &["keyword.operator.key-value.rust"][..],
                "$" => &["keyword.operator.macro.dollar.rust"][..],
                "?" => &["keyword.operator.question.rust"][..],
                "<" | ">" if comparison(self.source, &self.tokens, index, self.closed_at) => {
                    &["keyword.operator.comparison.rust"][..]
                }
                _ => &[],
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
        "," => &["punctuation.comma.rust"],
        "{" | "}" => &["punctuation.brackets.curly.rust"],
        "(" | ")" => &["punctuation.brackets.round.rust"],
        ";" => &["punctuation.semi.rust"],
        "[" | "]" => &["punctuation.brackets.square.rust"],
        "<" | ">" => &["punctuation.brackets.angle.rust"],
        _ => &[],
    }
}

pub(super) fn keyword(text: &str) -> Scopes {
    match text {
        "await" | "break" | "continue" | "do" | "else" | "for" | "if" | "loop" | "match"
        | "return" | "try" | "while" | "yield" => &["keyword.control.rust"],
        "extern" | "let" | "macro" | "mod" => &["keyword.other.rust", "storage.type.rust"],
        "const" | "abstract" | "static" => &["storage.modifier.rust"],
        "type" => &["keyword.declaration.type.rust", "storage.type.rust"],
        "enum" => &["keyword.declaration.enum.rust", "storage.type.rust"],
        "trait" => &["keyword.declaration.trait.rust", "storage.type.rust"],
        "struct" => &["keyword.declaration.struct.rust", "storage.type.rust"],
        "as" | "async" | "become" | "box" | "dyn" | "move" | "final" | "gen" | "impl" | "in"
        | "override" | "priv" | "ref" | "typeof" | "union" | "unsafe" | "unsized" | "use"
        | "virtual" | "where" => &["keyword.other.rust"],
        "fn" => &["keyword.other.fn.rust"],
        "crate" => &["keyword.other.crate.rust"],
        "mut" => &["storage.modifier.mut.rust"],
        _ => &[],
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
        token.turbofish_call = closing && tail.starts_with("::<");
    }
}
