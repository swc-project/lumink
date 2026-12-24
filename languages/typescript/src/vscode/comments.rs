use swc_next_ecma_ast::Span;

use super::{Plan, Scopes, scopes};

struct Comment<'a, 's> {
    plan: &'a mut Plan,
    text: &'s str,
    pos: u32,
}

fn horizontal(c: char) -> bool {
    c.is_whitespace() && !matches!(c, '\r' | '\n' | '\u{2028}' | '\u{2029}')
}

impl Comment<'_, '_> {
    fn skip(&mut self, count: usize) {
        self.pos += count as u32;
        self.text = &self.text[count..];
    }

    fn space(&mut self) {
        self.skip(self.text.len() - self.text.trim_start_matches(horizontal).len());
    }

    fn layer(&mut self, count: usize, scope: Scopes) {
        if count > 0 {
            self.plan
                .token(Span::new(self.pos, self.pos + count as u32), scope);
        }
    }

    fn take(&mut self, count: usize, scope: Scopes) {
        self.layer(count, scope);
        self.skip(count);
    }

    fn tag(&mut self, inline: bool) {
        let len = self.text[1..]
            .bytes()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$'))
            .count();
        let name = &self.text[1..1 + len];
        if name.is_empty() || !self.text[1 + len..].starts_with(char::is_whitespace) {
            self.skip(1);
            return;
        }
        self.layer(len + 1, scopes!("storage.type.class.jsdoc"));
        self.take(
            1,
            if inline {
                scopes!("punctuation.definition.inline.tag.jsdoc")
            } else {
                scopes!("punctuation.definition.block.tag.jsdoc")
            },
        );
        self.skip(len);
        self.space();
        if inline {
            let len = self
                .text
                .find(['}', '|', ' ', '\n'])
                .unwrap_or(self.text.len());
            self.take(len, scopes!("variable.other.description.jsdoc"));
            return;
        }
        let binding = matches!(
            name,
            "arg"
                | "argument"
                | "const"
                | "constant"
                | "member"
                | "namespace"
                | "param"
                | "prop"
                | "property"
                | "var"
                | "template"
        );
        let typed = binding
            || matches!(
                name,
                "typedef"
                    | "define"
                    | "enum"
                    | "exception"
                    | "export"
                    | "extends"
                    | "lends"
                    | "implements"
                    | "modifies"
                    | "private"
                    | "protected"
                    | "return"
                    | "returns"
                    | "satisfies"
                    | "suppress"
                    | "this"
                    | "throws"
                    | "type"
                    | "yield"
                    | "yields"
            );
        if typed && self.text.starts_with('{') {
            self.braced(false);
            self.space();
        }
        if binding && self.text.starts_with('[') {
            self.optional_name();
        } else if binding || name == "typedef" {
            let len = self
                .text
                .find(|c: char| !c.is_alphanumeric() && !matches!(c, '_' | '$' | '.' | '[' | ']'))
                .unwrap_or(self.text.len());
            self.take(
                len,
                if name == "typedef" {
                    scopes!("entity.name.type.instance.jsdoc")
                } else {
                    scopes!("variable.other.jsdoc")
                },
            );
        } else if matches!(
            name,
            "default" | "defaultvalue" | "license" | "tutorial" | "variation" | "version"
        ) {
            self.value();
        }
    }

    fn braced(&mut self, inline: bool) {
        let mut depth = 0;
        let scope = scopes!("entity.name.type.instance.jsdoc");
        while !self.text.is_empty() {
            let first = depth == 0;
            let end = self.text.bytes().position(|c| {
                match c {
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    b'\n' => return true,
                    _ => {}
                }
                depth == 0
            });
            let line = &self.text[..end.map_or(self.text.len(), |index| index + 1)];
            let line = if first {
                line
            } else {
                let content = line
                    .trim_start_matches([' ', '\t'])
                    .strip_prefix('*')
                    .unwrap_or(line);
                self.skip(line.len() - content.len());
                content
            };
            let limit = self.pos + line.len() as u32;
            self.layer(line.len(), scope);
            if first {
                self.take(
                    1,
                    scopes!("punctuation.definition.bracket.curly.begin.jsdoc"),
                );
                if inline {
                    self.tag(true);
                }
            }
            let closed = line.ends_with('}');
            self.skip((limit - self.pos) as usize - usize::from(closed));
            if closed {
                self.take(1, scopes!("punctuation.definition.bracket.curly.end.jsdoc"));
            }
            if depth == 0 {
                break;
            }
        }
    }

    fn optional_name(&mut self) {
        let Some(end) = self
            .text
            .find([']', '@', '\n', '\r'])
            .filter(|&i| self.text.as_bytes()[i] == b']')
        else {
            return;
        };
        self.layer(end + 1, scopes!("variable.other.jsdoc"));
        let assignment = self.text[..end].find('=');
        self.take(
            1,
            scopes!("punctuation.definition.optional-value.begin.bracket.square.jsdoc"),
        );
        if let Some(eq) = assignment {
            self.skip(eq - 1);
            self.take(1, scopes!("keyword.operator.assignment.jsdoc"));
            // Embedded defaults use TypeScript even in JavaScript comments.
            self.plan
                .embedded(Span::new(self.pos, self.pos + (end - eq - 1) as u32));
            self.skip(end - eq - 1);
        } else {
            self.skip(end - 1);
        }
        self.take(
            1,
            scopes!("punctuation.definition.optional-value.end.bracket.square.jsdoc"),
        );
    }

    fn value(&mut self) {
        if let Some(quote @ ('\'' | '"')) = self.text.chars().next()
            && let Some(index) = self.text[1..].find([quote, '\r', '\n'])
            && self.text.as_bytes()[index + 1] == quote as u8
        {
            self.layer(index + 2, scopes!("variable.other.jsdoc"));
            self.take(1, scopes!("punctuation.definition.string.begin.jsdoc"));
            self.skip(index);
            self.take(1, scopes!("punctuation.definition.string.end.jsdoc"));
        } else {
            let len = self
                .text
                .find(|c: char| c.is_whitespace() || c == '*')
                .unwrap_or(self.text.len());
            self.take(len, scopes!("variable.other.jsdoc"));
        }
    }
}

impl Plan {
    pub(super) fn directive(&mut self, source: &str, span: Span) -> Option<()> {
        let text = &source[span.start as usize..span.end as usize];
        let tag = text.strip_prefix("///")?.trim_matches(horizontal);
        let mut rest = tag
            .strip_prefix('<')?
            .strip_suffix("/>")?
            .trim_end_matches(horizontal);
        let name = &rest[..rest.find(horizontal)?];
        if !matches!(name, "reference" | "amd-module" | "amd-dependency") {
            return None;
        }
        // Validate the entire directive before emitting anything. An invalid
        // attribute makes the whole line an ordinary comment.
        let mut attrs = Vec::new();
        rest = &rest[name.len()..];
        while !rest.is_empty() {
            if !rest.starts_with(horizontal) {
                return None;
            }
            rest = rest.trim_start_matches(horizontal);
            let key = &rest[..rest.find(|c: char| c == '=' || horizontal(c))?];
            if !matches!(
                key,
                "path" | "types" | "no-default-lib" | "lib" | "name" | "resolution-mode"
            ) {
                return None;
            }
            rest = rest[key.len()..]
                .trim_start_matches(horizontal)
                .strip_prefix('=')?
                .trim_start_matches(horizontal);
            let quote = rest
                .chars()
                .next()
                .filter(|c| matches!(c, '\'' | '"' | '`'))?;
            let mut escaped = false;
            let end = rest[1..].find(|c: char| {
                let close = !escaped && c == quote;
                escaped = !escaped && c == '\\';
                close
            })? + 2;
            let scope = match quote {
                '\'' => scopes!("string.quoted.single.ts"),
                '`' => scopes!("string.template.ts"),
                _ => scopes!("string.quoted.double.ts"),
            };
            attrs.push((key.len(), end, scope));
            rest = &rest[end..];
        }
        if attrs.is_empty() {
            return None;
        }
        self.token(span, scopes!("comment.line.triple-slash.directive.ts"));
        let mut cursor = Comment {
            plan: self,
            text,
            pos: span.start,
        };
        cursor.take(3, scopes!("punctuation.definition.comment.ts"));
        cursor.space();
        cursor.layer(tag.len(), scopes!("meta.tag.ts"));
        cursor.take(1, scopes!("punctuation.definition.tag.directive.ts"));
        cursor.take(name.len(), scopes!("entity.name.tag.directive.ts"));
        for (key, len, scope) in attrs {
            cursor.space();
            cursor.take(key, scopes!("entity.other.attribute-name.directive.ts"));
            cursor.space();
            cursor.take(1, scopes!("keyword.operator.assignment.ts"));
            cursor.space();
            let quoted = Span::new(cursor.pos, cursor.pos + len as u32);
            cursor.layer(len, scope);
            cursor.take(1, scopes!("punctuation.definition.string.begin.ts"));
            for escape in super::lexical::escapes(source, quoted) {
                cursor
                    .plan
                    .token(escape, scopes!("constant.character.escape.ts"));
            }
            cursor.skip(len - 2);
            cursor.take(1, scopes!("punctuation.definition.string.end.ts"));
        }
        cursor.space();
        cursor.take(2, scopes!("punctuation.definition.tag.directive.ts"));
        Some(())
    }

    pub(super) fn docblock(&mut self, text: &str, pos: u32) {
        let mut comment = Comment {
            plan: self,
            text,
            pos,
        };
        while let Some(index) = comment.text.find('@') {
            if index > 0 && comment.text.as_bytes()[index - 1] == b'{' {
                comment.skip(index - 1);
                comment.braced(true);
            } else {
                let boundary = index == 0 || comment.text[..index].ends_with(char::is_whitespace);
                comment.skip(index);
                if boundary {
                    comment.tag(false)
                } else {
                    comment.skip(1)
                }
            }
        }
    }
}
