use super::*;

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    pub(super) fn directive(&mut self) {
        use Directive::*;
        self.first = false;
        let start = self.at;
        let at = self.spaces(start + 1);
        let end = self.word_end(at);
        let word = &self.source[at..end];
        let directive = match word {
            "include" | "include_next" | "embed" => Include,
            "import" => Import,
            "define" => Define,
            "undef" => Undef,
            "if" | "ifdef" | "ifndef" | "elif" | "elifdef" | "elifndef" | "else" | "endif" => {
                Conditional
            }
            "pragma" => Pragma,
            "error" => Error,
            "warning" => Warning,
            _ => Other,
        };
        self.open(Role::Directive(directive));
        self.take(Role::DirectiveWord(directive, word), end);
        if !self.lang.objc() {
            self.token(Role::DirectiveAlias, start, end);
        }
        self.token(Role::DirectiveMark, start, start + 1);
        if directive == Conditional {
            self.open(Role::Conditional);
        }
        self.at = self.spaces(end);
        match directive {
            Include | Import if matches!(self.byte(self.at), b'<' | b'"') => self.header(),
            Define => {
                self.define();
                self.directive_body(Line::Replacement);
            }
            Error | Warning | Other | Pragma => self.text_argument(directive),
            _ => self.directive_body(Line::Condition),
        }
        if directive == Conditional {
            self.close();
        }
        self.close();
    }

    fn directive_body(&mut self, line: Line) {
        let mut child = Scanner::new(self.lang, self.source, self.sink);
        child.line = line;
        child.at = self.at;
        child.run();
        self.at = child.at;
    }

    fn define(&mut self) {
        if !self.name_start(self.at) {
            return;
        }
        let end = self.word_end(self.at);
        // A space before '(' defines an object-like macro.
        let function = self.byte(end) == b'(';
        self.identifier(
            if function {
                Name::FunctionMacro
            } else {
                Name::Macro
            },
            end,
        );
        if !function {
            return;
        }
        self.take(Role::MacroParen(true), end + 1);
        self.open(Role::HeaderParameters);
        loop {
            self.at = self.spaces(self.at);
            let at = self.at;
            match self.byte(at) {
                b',' => self.take(Role::MacroComma, at + 1),
                b'.' if self.b[at..].starts_with(b"...") => {
                    self.take(Role::Name(Name::MacroParameter, "..."), at + 3)
                }
                b'\\' if matches!(self.byte(at + 1), b'\n' | b'\r') => {
                    self.token(Role::Continuation, at, at + 1);
                    self.at = self.line_break(at + 1);
                }
                b'/' if self.byte(at + 1) == b'*' => self.comment(false),
                _ if self.name_start(at) => {
                    self.identifier(Name::MacroParameter, self.word_end(at))
                }
                _ => break,
            }
        }
        self.close();
        if self.byte(self.at) == b')' {
            self.take(Role::MacroParen(false), self.at + 1);
        }
    }

    // Diagnostics are free text. Apostrophes, quotes or brackets in them
    // must not start ordinary literals or affect the following declaration.
    fn text_argument(&mut self, directive: Directive) {
        self.open(Role::Argument);
        if directive == Directive::Pragma {
            self.take(Role::PragmaName, self.word_end(self.at));
        }
        loop {
            let mut end = self.at + ascii::line_end(&self.b[self.at..]);
            let continuation = end < self.b.len() && end > self.at && self.b[end - 1] == b'\\';
            if continuation {
                end -= 1;
            }
            if matches!(directive, Directive::Error | Directive::Warning) {
                self.take(Role::Diagnostic, end);
            } else {
                self.at = end;
            }
            if !continuation {
                break;
            }
            self.token(Role::Continuation, end, end + 1);
            self.at = self.line_break(end + 1);
        }
        self.close();
    }
}
