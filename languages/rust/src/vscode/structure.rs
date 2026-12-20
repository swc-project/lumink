//! Item, import, and macro contexts retain native token boundaries.

use ra_ap_syntax::SyntaxKind;

use super::lexical::{keyword, metavariable_name, type_name};
use super::{Projection, Region, scopes};
use lumink_core::ByteRange;

impl Projection<'_> {
    pub(super) fn root_construct(&mut self, index: usize) -> Option<usize> {
        let token = self.tokens[index];
        if token.text == "$" {
            return self.metavariable(index);
        }
        if token.text == "<" && self.source[token.end() as usize..].starts_with('[') {
            self.enter(token.start, Region::Boxed, scopes!());
            self.leaf(index, scopes!("punctuation.brackets.angle.rust"));
            return Some(index + 1);
        }
        if token.text == "macro_rules" && self.source[token.end() as usize..].starts_with('!') {
            let bang = index + 1;
            let name = self.after_space(bang)?;
            let brace = self.after_space(name)?;
            let text = self.tokens[name].text;
            let first = *text.as_bytes().first()?;
            let valid = text.bytes().enumerate().all(|(index, byte)| {
                byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || byte == b'_'
                    || (index == 0 && byte.is_ascii_uppercase())
            });
            if valid && self.tokens[brace].text == "{" {
                self.add(
                    (token.start..self.tokens[brace].end()).into(),
                    scopes!("meta.macro.rules.rust"),
                );
                self.add(
                    (token.start..self.tokens[bang].end()).into(),
                    scopes!("entity.name.function.macro.rules.rust"),
                );
                self.leaf(
                    name,
                    if first.is_ascii_uppercase() {
                        scopes!("entity.name.type.macro.rust")
                    } else {
                        scopes!("entity.name.function.macro.rust")
                    },
                );
                self.leaf(brace, scopes!("punctuation.brackets.curly.rust"));
                return Some(brace + 1);
            }
        }
        if token.text == "mod" {
            let name = self.after_space(index)?;
            let text = self.tokens[name]
                .text
                .strip_prefix("r#")
                .unwrap_or(self.tokens[name].text);
            if text.starts_with(|character: char| character.is_ascii_lowercase())
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                self.leaf(index, scopes!("storage.type.rust"));
                self.leaf(name, scopes!("entity.name.module.rust"));
                return Some(name + 1);
            }
        }
        if token.text == "use" && self.after_space(index).is_some() {
            self.enter(token.start, Region::Use, scopes!("meta.use.rust"));
            self.leaf(index, scopes!("keyword.other.rust"));
            return Some(index + 1);
        }
        let declaration = match token.text {
            "trait" => scopes!("entity.name.type.trait.rust"),
            "struct" => scopes!("entity.name.type.struct.rust"),
            "enum" => scopes!("entity.name.type.enum.rust"),
            "type" => scopes!("entity.name.type.declaration.rust"),
            _ => scopes!(),
        };
        if !declaration.is_empty()
            && let Some(name) = self.after_space(index)
            && type_name(self.tokens[name].text)
        {
            self.leaf(index, keyword(token.text));
            self.leaf(name, declaration);
            return Some(name + 1);
        }
        if token.text == "extern" {
            let name = self.after_space(index)?;
            if self.tokens[name].text == "crate" {
                self.enter(token.start, Region::Import, scopes!("meta.import.rust"));
                self.leaf(index, scopes!("storage.type.rust"));
                self.leaf(name, scopes!("keyword.other.crate.rust"));
                return Some(name + 1);
            }
        }
        None
    }

    fn metavariable(&mut self, index: usize) -> Option<usize> {
        let dollar = self.tokens[index];
        let name = *self.tokens.get(index + 1)?;
        if name.start != dollar.end() || !metavariable_name(name.text) {
            return None;
        }
        let mut end = name.end();
        let mut colon = index + 2;
        if self
            .tokens
            .get(colon)
            .is_some_and(|token| token.kind == SyntaxKind::WHITESPACE)
        {
            colon += 1;
        }
        let mut specifier = colon + 1;
        if self
            .tokens
            .get(specifier)
            .is_some_and(|token| token.kind == SyntaxKind::WHITESPACE)
        {
            specifier += 1;
        }
        let fragment = self
            .tokens
            .get(colon)
            .is_some_and(|token| token.text == ":")
            && self.tokens.get(specifier).is_some_and(|token| {
                matches!(
                    token.text,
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
            });
        if fragment {
            end = self.tokens[specifier].end();
        }
        let uppercase = name
            .text
            .starts_with(|character: char| character.is_ascii_uppercase());
        let type_name = uppercase || name.text == "crate";
        self.add(
            ByteRange {
                start: dollar.start,
                end,
            },
            if type_name {
                scopes!("meta.macro.metavariable.type.rust")
            } else {
                scopes!("meta.macro.metavariable.rust")
            },
        );
        self.leaf(index, scopes!("keyword.operator.macro.dollar.rust"));
        self.leaf(
            index + 1,
            if name.text == "crate" {
                scopes!("keyword.other.crate.rust")
            } else if uppercase {
                scopes!("entity.name.type.metavariable.rust")
            } else {
                scopes!("variable.other.metavariable.name.rust")
            },
        );
        if fragment {
            self.leaf(colon, scopes!("keyword.operator.key-value.rust"));
            self.leaf(
                specifier,
                scopes!("variable.other.metavariable.specifier.rust"),
            );
        }
        Some(if fragment { specifier + 1 } else { index + 2 })
    }
}
