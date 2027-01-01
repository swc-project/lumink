//! Keep the previous expression's role only as long as needed to tell
//! function applications from argument references, types and patterns.

use super::{Part, Position, Role, Scanner, Sink, State};

impl<S: Sink<Part>> Scanner<'_, S> {
    pub(super) fn word(&mut self, at: usize, mut end: usize, state: &mut State) -> usize {
        let word = &self.src[at..end];
        let bang = self.bytes.get(end) == Some(&b'!');
        let next = self.space(end);
        if matches!(word, "namespace" | "module" | "open") {
            if state.case_fields {
                self.out.close(at);
                state.case_fields = false;
            }
            state.position = Position::Expression;
            state.declaring_type = false;
            state.after_value = false;
            return self.section(at, end, word == "open");
        }
        if matches!(
            word,
            "let"
                | "use"
                | "and"
                | "type"
                | "fun"
                | "val"
                | "member"
                | "default"
                | "override"
                | "abstract"
                | "static"
        ) {
            state.after_value = false;
            state.declaring_type = word == "type";
            state.position = if state.declaring_type {
                Position::Case
            } else {
                Position::Expression
            };
            let suffix = usize::from(bang && matches!(word, "let" | "use" | "and"));
            return self.header(at, end + suffix);
        }
        let role = match word {
            "true" | "false" => Role::Boolean,
            "null" | "void" => Role::Null,
            "private" | "internal" | "public" => Role::Modifier,
            "of" => {
                if !state.case_fields {
                    self.open(Role::CaseFields, at);
                    state.case_fields = true;
                }
                state.position = Position::Type;
                state.labelled_field = false;
                Role::Keyword
            }
            "with" | "function" | "for" => {
                state.position = Position::Pattern;
                if word == "function" {
                    Role::Keyword
                } else {
                    Role::Control
                }
            }
            "when" | "in" | "if" | "then" | "else" | "elif" | "try" | "finally" | "while"
            | "match" | "yield" | "return" | "do" => {
                state.position = Position::Expression;
                if bang && matches!(word, "match" | "yield" | "return" | "do") {
                    self.token(Role::KeywordWord, at, end + 1);
                    self.token(Role::ControlWord, at, end);
                    self.token(Role::Symbol, end, end + 1);
                    state.after_value = false;
                    return end + 1;
                }
                if word == "when" {
                    Role::Keyword
                } else {
                    Role::Control
                }
            }
            "sizeof" | "typeof" | "typedefof" if self.bytes.get(end) == Some(&b'<') => {
                self.token(Role::KeywordWord, at, end + 1);
                self.token(Role::Symbol, end, end + 1);
                state.angles += 1;
                state.position = Position::Type;
                return end + 1;
            }
            "as" => {
                state.position = Position::Pattern;
                Role::Keyword
            }
            "new" => {
                let name = self.ident(next);
                self.token(Role::Keyword, at, end);
                if name > next {
                    state.after_value = true;
                    let last = self.type_words(next, false);
                    if self.bytes[last..].starts_with(b"()") {
                        self.token(Role::Fence, last, last + 1);
                        self.token(Role::Symbol, last, last + 2);
                        self.token(Role::Fence, last + 1, last + 2);
                        return last + 2;
                    }
                    return last;
                }
                return end;
            }
            "assert" | "base" | "begin" | "class" | "delegate" | "done" | "downcast" | "downto"
            | "end" | "exception" | "extern" | "fixed" | "get" | "global" | "inherit"
            | "inline" | "interface" | "lazy" | "mutable" | "nameof" | "not" | "or" | "rec"
            | "set" | "struct" | "to" | "upcast" => Role::Keyword,
            "async" | "task" | "seq" | "promise" | "maybe" | "asyncMaybe" | "controller"
            | "scope" | "application" | "pipeline"
                if self.bytes.get(next) == Some(&b'{') =>
            {
                Role::Computation
            }
            "_" if state.position != Position::Type => Role::Symbol,
            _ => {
                end = self.name(at, end, next, state);
                state.after_value = true;
                return end;
            }
        };
        self.token(role, at, end);
        state.after_value = matches!(role, Role::Boolean | Role::Null);
        end
    }

    fn name(&mut self, at: usize, end: usize, next: usize, state: &mut State) -> usize {
        let capital = self.bytes[at].is_ascii_uppercase();
        match state.position {
            Position::Type if state.case_fields && self.bytes.get(next) == Some(&b':') => {
                self.token(Role::Parameters, at, end);
                self.token(Role::Parameter, at, end);
                state.labelled_field = true;
            }
            Position::Type if state.case_fields => {
                let last = self.path_end(end);
                self.token(Role::TypeSpan, at, last);
                if state.labelled_field {
                    self.token(Role::Type, at, last);
                    return last;
                }
                return self.type_words(at, false);
            }
            Position::Type => return self.type_words(at, state.angles == 0),
            Position::Case if capital && !matches!(self.bytes.get(end), Some(b'.' | b'<')) => {
                self.token(Role::Constructor, at, end);
            }
            Position::Case => {
                state.position = Position::Type;
                self.open(Role::Type, at);
                let mut last = self.type_words(at, false);
                loop {
                    let pos = self.space(last);
                    let next = self.ident(pos);
                    if next == pos || &self.src[pos..next] == "of" {
                        break;
                    }
                    last = self.type_words(pos, false);
                }
                self.out.close(last);
                return last;
            }
            Position::Field if matches!(self.bytes.get(next), Some(b'=' | b':')) => {
                self.token(Role::Property, at, end);
                if self.bytes[next] == b'=' {
                    self.token(Role::Property, at, end);
                }
            }
            Position::Field if at != 0 && self.bytes[at - 1] == b'.' => {
                self.token(Role::Property, at, end)
            }
            Position::Pattern => self.token(
                if capital {
                    Role::Constructor
                } else {
                    Role::Variable
                },
                at,
                end,
            ),
            _ => {
                let path_end = self.path_end(end);
                if path_end > end {
                    self.member_path(at, path_end, capital);
                    return path_end;
                }
                let applied = !state.after_value && self.argument(next);
                if applied {
                    self.token(
                        if capital {
                            Role::Constructor
                        } else {
                            Role::Function
                        },
                        at,
                        end,
                    );
                }
                if builtin(&self.src[at..end], applied) {
                    self.token(Role::Builtin, at, end);
                }
            }
        }
        end
    }

    fn argument(&self, at: usize) -> bool {
        let next = self.ident(at);
        if next > at {
            return !matches!(
                &self.src[at..next],
                "with"
                    | "then"
                    | "else"
                    | "elif"
                    | "in"
                    | "when"
                    | "do"
                    | "to"
                    | "downto"
                    | "as"
                    | "end"
            );
        }
        matches!(
            self.bytes.get(at),
            Some(b'0'..=b'9' | b'"' | b'\'' | b'[' | b'{')
        ) || self.bytes.get(at) == Some(&b'(') && !self.bytes[at..].starts_with(b"(*")
            || self.quote(at).is_some()
    }

    fn member_path(&mut self, start: usize, end: usize, module: bool) {
        let mut at = start;
        while at < end {
            let next = self.ident(at);
            if next < end && self.bytes[at].is_ascii_uppercase() {
                self.token(Role::Type, at, next);
            }
            if at != start && !module {
                self.token(Role::Property, at, next);
            }
            if next == end {
                self.token(Role::Property, at, next);
                break;
            }
            self.token(Role::Dot, next, next + 1);
            at = next + 1;
        }
    }
}

fn builtin(word: &str, applied: bool) -> bool {
    match word {
        "raise" | "reraise" | "failwith" | "failwithf" | "invalidArg" | "invalidOp" | "nullArg" => {
            true
        }
        // Conversion functions have the same names as the primitive types.
        "byte" | "sbyte" | "int8" | "uint8" | "int16" | "uint16" | "int32" | "uint32" | "int64"
        | "uint64" | "int" | "uint" | "nativeint" | "unativeint" | "float" | "float32"
        | "double" | "single" | "decimal" | "char" | "string" | "bigint" | "enum" => applied,
        _ => false,
    }
}
