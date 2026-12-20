//! The first name on a logical line can be either a recipe, a binding,
//! or a directive. Resolve it before assigning roles to the rest of the line.

mod expression;
mod recipe;
mod words;

use super::{Interpreter, Just, Part, Quote};
use crate::{ascii, projection::Sink, shell::ShellDialect::Sh};
use expression::End;

#[derive(Clone, Copy)]
enum Mode {
    Lines,
    Script(Interpreter),
}

struct Scanner<'src, 'out, S> {
    source: &'src str,
    pos: usize,
    sink: &'out mut S,
    shell: Interpreter,
    script: Interpreter,
    default_script: bool,
    ignore_comments: bool,
    recipe_mode: Option<Mode>,
}

pub(super) fn scan(_: Just, source: &str, sink: &mut impl Sink<Part>) {
    let mut scanner = Scanner::new(source, sink);
    if source.starts_with('\u{feff}') {
        scanner.pos = '\u{feff}'.len_utf8();
    }
    while scanner.pos < source.len() {
        let before = scanner.pos;
        scanner.item();
        debug_assert!(scanner.pos > before);
    }
}

fn starts_name(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn name(source: &str) -> &str {
    let bytes = source.as_bytes();
    let mut n = ascii::word_len(bytes);
    while bytes.get(n) == Some(&b'-') {
        n += 1;
        n += ascii::word_len(&bytes[n..]);
    }
    &source[..n]
}

// Directives are contextual. For example, both "set name:" and "set:"
// declare recipes, while "set name := ..." changes a setting.
fn is_directive(first: &str, tail: &str) -> bool {
    let after_name = || tail[name(tail).len()..].trim_start_matches([' ', '\t']);
    let at_end = |s: &str| s.is_empty() || s.starts_with(['\r', '\n', '#']);
    let path = |s: &str| s.strip_prefix('x').unwrap_or(s).starts_with(['\'', '"']);
    match first {
        "alias" | "export" | "eager" => after_name().starts_with(":="),
        "set" => {
            let rest = after_name();
            at_end(rest) || rest.starts_with(":=")
        }
        "unexport" => at_end(after_name()),
        "mod" => {
            let rest = after_name();
            tail.starts_with('?') || at_end(rest) || path(rest)
        }
        "import" => tail.starts_with('?') || path(tail) || path(after_name()),
        _ => false,
    }
}

impl<'src, 'out, S: Sink<Part>> Scanner<'src, 'out, S> {
    fn new(source: &'src str, sink: &'out mut S) -> Self {
        Self {
            source,
            pos: 0,
            sink,
            shell: Interpreter::Shell(Sh),
            script: Interpreter::Shell(Sh),
            default_script: false,
            ignore_comments: false,
            recipe_mode: None,
        }
    }

    #[inline]
    fn rest(&self) -> &'src str {
        &self.source[self.pos..]
    }

    #[inline]
    fn byte(&self) -> u8 {
        self.source
            .as_bytes()
            .get(self.pos)
            .copied()
            .unwrap_or_default()
    }

    #[inline]
    fn take(&mut self, part: Part, len: usize) {
        self.sink.token(part, self.pos..self.pos + len);
        self.pos += len;
    }

    fn skip(&mut self) {
        self.pos += ascii::skip_spaces(self.rest().as_bytes());
    }

    fn newline(&mut self) -> bool {
        if self.byte() == b'\r' {
            self.pos += 1;
            self.pos += usize::from(self.byte() == b'\n');
            true
        } else if self.byte() == b'\n' {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn line(&mut self, part: Part) {
        self.take(part, ascii::line_end(self.rest().as_bytes()));
    }

    fn identifier(&mut self, part: Part) -> &'src str {
        if !starts_name(self.byte()) {
            return "";
        }
        let text = name(self.rest());
        self.take(part, text.len());
        text
    }

    fn item(&mut self) {
        self.skip();
        if self.newline() || self.pos == self.source.len() {
            return;
        }
        if self.byte() == b'#' {
            self.line(if self.rest().starts_with("#!") {
                Part::Shebang
            } else {
                Part::Comment
            });
            return;
        }
        if self.byte() == b'[' {
            self.attributes();
            return;
        }
        let mode = self.recipe_mode.take().unwrap_or(if self.default_script {
            Mode::Script(self.script)
        } else {
            Mode::Lines
        });
        if self.byte() == b'@' {
            self.take(Part::RecipePrefix, 1);
            self.recipe(mode);
            return;
        }
        if !starts_name(self.byte()) {
            self.expression(End::Line, 0);
            return;
        }
        let first = name(self.rest());
        let tail = self.rest()[first.len()..].trim_start_matches([' ', '\t']);
        if tail.starts_with(":=") {
            self.take(Part::Binding, first.len());
        } else if tail.starts_with('(') {
            self.take(Part::RecipeName, first.len());
            self.function_params();
        } else if !is_directive(first, tail) {
            self.recipe(mode);
            return;
        } else if matches!(first, "mod" | "import") {
            self.take(
                if first == "mod" {
                    Part::Module
                } else {
                    Part::Import
                },
                first.len(),
            );
            self.skip();
            if self.byte() == b'?' {
                self.take(Part::Optional, 1);
                self.skip();
            }
            if first == "mod" {
                self.identifier(Part::ModuleName);
            } else if name(self.rest()) == "glob" {
                self.take(Part::Reserved, 4);
            }
        } else {
            self.directive(first);
        }
        self.expression(End::Line, 0);
    }

    fn function_params(&mut self) {
        self.skip();
        self.take(Part::Bracket, 1);
        loop {
            self.skip();
            match self.byte() {
                b')' => {
                    self.take(Part::Bracket, 1);
                    break;
                }
                b',' => self.take(Part::Comma, 1),
                byte if starts_name(byte) => {
                    self.identifier(Part::Parameter);
                }
                _ => break,
            }
        }
    }

    fn directive(&mut self, word: &str) {
        self.take(
            if word == "export" {
                Part::Import
            } else {
                Part::Reserved
            },
            word.len(),
        );
        self.skip();
        let key = name(self.rest());
        let role = match word {
            "alias" => Part::Alias,
            "set" => Part::Setting(words::setting(key)),
            _ => Part::Binding,
        };
        if !key.is_empty() {
            self.take(role, key.len());
        }
        self.skip();
        if self.rest().starts_with(":=") {
            self.take(Part::Assign, 2);
            self.skip();
        }
        if word == "alias" {
            self.target(Part::AliasTarget);
        }
        if word == "set" {
            let enabled = name(self.rest()) != "false";
            match key {
                "shell" | "script-interpreter" => {
                    let lang = Interpreter::literal(self.rest()).unwrap_or(Interpreter::Unknown);
                    if key == "shell" {
                        self.shell = lang;
                    } else {
                        self.script = lang;
                    }
                }
                "ignore-comments" => self.ignore_comments = enabled,
                "default-script" => self.default_script = enabled,
                _ => (),
            }
        }
    }

    fn attributes(&mut self) {
        self.take(Part::Bracket, 1);
        while self.pos < self.source.len() {
            self.skip();
            match self.byte() {
                b']' => {
                    self.take(Part::Bracket, 1);
                    return;
                }
                b',' => self.take(Part::Comma, 1),
                b'#' => self.line(Part::Comment),
                b'\n' | b'\r' => {
                    self.newline();
                }
                b if starts_name(b) => {
                    let attr = name(self.rest());
                    self.take(Part::Attribute(words::attribute(attr)), attr.len());
                    self.skip();
                    if attr == "script" {
                        let lang = Interpreter::literal(self.rest()).unwrap_or(self.script);
                        self.recipe_mode = Some(Mode::Script(lang));
                    } else if attr == "shell" {
                        self.recipe_mode = Some(Mode::Lines);
                    }
                    if self.byte() == b':' {
                        self.take(Part::AttributeColon, 1);
                        self.skip();
                        self.expression(End::Value, 0);
                    } else if self.byte() == b'(' {
                        self.take(Part::Bracket, 1);
                        self.expression(End::Paren, 0);
                    }
                }
                _ => return,
            }
        }
    }

    fn target(&mut self, part: Part) {
        while !self.identifier(part).is_empty() && self.rest().starts_with("::") {
            self.take(Part::Operator, 2);
        }
    }

    fn recipe(&mut self, mode: Mode) {
        if matches!(
            self.rest().as_bytes(),
            [b'_', b'a'..=b'z' | b'A'..=b'Z', ..]
        ) {
            let len = name(self.rest()).len();
            self.sink
                .token(Part::PrivateRecipe, self.pos..self.pos + len);
            self.take(Part::PrivateMarker, 1);
            self.take(Part::PrivateLabel, len - 1);
        } else {
            self.identifier(Part::RecipeName);
        }
        loop {
            self.skip();
            match self.byte() {
                b':' => {
                    self.take(Part::RecipeColon, 1);
                    break;
                }
                b'*' | b'+' | b'$' => self.take(Part::Variadic, 1),
                b if starts_name(b) => {
                    self.identifier(Part::Parameter);
                }
                b'=' => {
                    self.take(Part::Default, 1);
                    self.skip();
                    self.expression(End::Value, 0);
                }
                _ => return,
            }
        }
        loop {
            self.skip();
            match self.byte() {
                b'#' => self.line(Part::Comment),
                b'(' => {
                    self.take(Part::Bracket, 1);
                    self.skip();
                    self.target(Part::Dependency);
                    self.expression(End::Paren, 0);
                }
                b'*' => self.take(Part::Variadic, 1),
                b'&' if self.rest().starts_with("&&") => self.take(Part::And, 2),
                b if starts_name(b) => self.target(Part::Dependency),
                b'\\' => {
                    self.pos += 1;
                    self.newline();
                }
                _ => break,
            }
        }
        if self.newline() {
            self.body(mode);
        }
    }
}
