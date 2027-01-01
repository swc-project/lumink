use super::{MAX_DEPTH, Part, Quote, Scanner, ShellDialect, Sink, Variable, Word, ascii, ksh};

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    // Plain arithmetic parentheses only need a counter. A nested shell
    // expansion re-enters the scanner and shares its recursion budget.
    pub(super) fn arithmetic(&mut self, expansion: bool) {
        let delimiter = |open| {
            if expansion {
                Part::ArithmeticExpansion(open)
            } else {
                Part::ArithmeticDelimiter
            }
        };
        self.open(Part::Arithmetic);
        self.take(delimiter(true), if expansion { 3 } else { 2 });
        if self.depth < MAX_DEPTH {
            self.depth += 1;
            self.arithmetic_body();
            self.depth -= 1;
        }
        if self.starts(b"))") {
            self.take(delimiter(false), 2);
        }
        self.close();
    }

    fn arithmetic_body(&mut self) {
        let mut nesting = 0usize;
        while let Some(b) = self.peek() {
            match b {
                b')' if nesting == 0 && self.starts(b"))") => break,
                b'(' => {
                    nesting += 1;
                    self.take(Part::Paren, 1);
                }
                b')' => {
                    nesting = nesting.saturating_sub(1);
                    self.take(Part::Paren, 1);
                }
                b'[' | b']' => self.take(Part::ArrayBracket, 1),
                b';' => self.take(Part::ArithmeticSemicolon, 1),
                b'$' => self.dollar(),
                b'"' => self.quote(Quote::Double),
                b'\'' => self.quote(Quote::Single),
                b'\\' if self.continuation() => (),
                b'.' | b'a'..=b'z' | b'A'..=b'Z' | b'_'
                    if self.shell == ShellDialect::Ksh
                        && let Some(n) = ksh::name_len(self.rest()) =>
                {
                    self.take(Part::Variable(Variable::Name), n);
                }
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                    let n = ascii::word_len(self.rest());
                    let kind = Variable::named(self.shell, &self.source[self.pos..self.pos + n]);
                    self.take(Part::Variable(kind), n);
                }
                b'0'..=b'9' => self.arithmetic_number(),
                b'+' | b'-' | b'*' | b'/' | b'%' | b'^' | b'|' | b'&' | b'~' | b'<' | b'>'
                | b'=' | b'!' | b'?' | b':' | b',' => {
                    let n = match self.rest() {
                        [b'<', b'<', b'=', ..] | [b'>', b'>', b'=', ..] => 3,
                        [_, b'=', ..] => 2,
                        [b'+' | b'-' | b'|' | b'&' | b'<' | b'>' | b'*', next, ..]
                            if *next == b =>
                        {
                            2
                        }
                        _ => 1,
                    };
                    self.take(Part::ArithmeticOp, n);
                }
                b' ' | b'\t' => self.skip_spaces(),
                _ => self.bump(),
            }
        }
    }

    fn arithmetic_number(&mut self) {
        // Bases up to 64 also allow underscores and @ as digits.
        fn digits(bytes: &[u8]) -> usize {
            bytes
                .iter()
                .take_while(|&&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'@'))
                .count()
        }

        let prefix = ascii::word_len(self.rest());
        if self.rest().get(prefix) != Some(&b'#') {
            return self.take(Part::ArithmeticNumber, prefix);
        }
        let len = prefix + 1 + digits(&self.rest()[prefix + 1..]);
        if S::SCOPES || self.rest().get(len) != Some(&b'$') {
            return self.take(Part::ArithmeticNumber, len);
        }
        // Zed nests expansions supplying digits inside the numeric capture.
        self.open(Part::ArithmeticNumber);
        self.pos += len;
        while self.starts(b"$") {
            self.dollar();
            self.pos += digits(self.rest());
        }
        self.close();
    }

    pub(super) fn test(&mut self, width: usize) {
        self.open(Part::Test);
        self.take(Part::TestBracket, width);
        let end: &[u8] = if width == 2 { b"]]" } else { b"]" };
        loop {
            self.skip_spaces();
            if self.starts(end) && self.boundary(width) {
                self.take(Part::TestBracket, width);
                break;
            }
            let start = self.pos;
            match self.rest() {
                [] | [b'\r' | b'\n' | b';', ..] => break,
                [b'&' | b'|', ..] if width == 1 => break,
                [b'=', b'~', ..] if width == 2 => {
                    self.take(Part::Match, 2);
                    self.skip_spaces();
                    self.regex();
                }
                [b'!' | b'=', b'=', ..] | [b'&', b'&', ..] | [b'|', b'|', ..] => {
                    self.take(Part::Comparison, 2)
                }
                [b'!', b'(', ..] if self.shell == ShellDialect::Ksh => self.word(Word::Test, None),
                [b'=' | b'!' | b'<' | b'>', ..] => self.take(Part::Comparison, 1),
                [b'(' | b')', ..] => self.take(Part::Paren, 1),
                [b'-', b'a'..=b'z' | b'A'..=b'Z', ..] if self.boundary(2) => {
                    self.take(Part::TestOperator, 2)
                }
                [b'-', b'e', b'q' | b'f', ..]
                | [b'-', b'n', b'e' | b't', ..]
                | [b'-', b'o', b't', ..]
                | [b'-', b'l' | b'g', b't' | b'e', ..]
                    if self.boundary(3) =>
                {
                    self.take(Part::TestOperator, 3)
                }
                _ => self.word(Word::Test, None),
            }
            if self.pos == start {
                break;
            }
        }
        self.close();
    }

    fn regex(&mut self) {
        let start = self.pos;
        let mut bracket = false;
        while let Some(b) = self.peek() {
            match b {
                b'\r' | b'\n' => break,
                b' ' | b'\t' | b';' if !bracket => break,
                b'\\' => self.pos = ascii::next_char(self.source, self.pos + 1),
                _ => {
                    if b == b'[' {
                        bracket = true;
                    }
                    if b == b']' {
                        bracket = false;
                    }
                    self.bump();
                }
            }
        }
        self.sink.token(Part::Regex, start..self.pos);
    }
}
