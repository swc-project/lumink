use memchr::{memchr, memchr2, memchr2_iter};
use swc_next_simd::memchr::AsciiByteSet;

use super::{
    MAX_DEPTH, Part, Quote, Scanner, ShellDialect, Sink, Substitution, Variable, ascii, bats, ksh,
    separator,
};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Word {
    Command,
    Argument,
    OptionTail,
    Unquoted,
    Unset,
    Declaration,
    DeclarationValue,
    Case,
    Test,
    TestName,
    Parameter,
    Pattern,
    ReplacementPattern,
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn continuation(&mut self) -> bool {
        if !matches!(self.rest(), [b'\\', b'\r' | b'\n', ..]) {
            return false;
        }
        self.take(
            Part::Continuation,
            if self.starts(b"\\\r\n") { 3 } else { 2 },
        );
        true
    }

    pub(super) fn option(&self) -> bool {
        matches!(
            self.rest(),
            [
                b'-',
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_',
                ..,
            ]
        )
    }

    pub(super) fn process_substitution(&self) -> bool {
        self.extended() && matches!(self.rest(), [b'<' | b'>', b'(', ..])
    }

    pub(super) fn word(&mut self, mut context: Word, stop: Option<u8>) {
        const SPECIAL: AsciiByteSet = AsciiByteSet::new(b" \t\n\r;()|&<>\\$'\"`");
        const PARAMETER: AsciiByteSet = AsciiByteSet::new(b"\\$'\"`}");
        const PATTERN: AsciiByteSet = PARAMETER.with_bytes(b"/");
        let begin = self.pos;
        let parameter = matches!(
            context,
            Word::Parameter | Word::Pattern | Word::ReplacementPattern
        );
        let stops = match context {
            Word::Parameter | Word::Pattern => &PARAMETER,
            Word::ReplacementPattern => &PATTERN,
            _ => &SPECIAL,
        };
        while let Some(c) = self.peek() {
            if (Some(c) == stop && (c == b'`' || parameter))
                || (context == Word::ReplacementPattern && c == b'/')
            {
                break;
            }
            if self.process_substitution() {
                self.substitution(Substitution::Process);
                continue;
            }
            if !parameter && separator(c) {
                break;
            }
            match c {
                b'\\' if self.continuation() => (),
                b'\\' if matches!(context, Word::Argument | Word::Unquoted) => {
                    self.escaped_word(context, 0, stops)
                }
                b'\\' => self.escape(),
                b'\'' => self.quote(Quote::Single),
                b'"' => self.quote(Quote::Double),
                b'`' => self.substitution(Substitution::Backtick),
                b'$' if self.extended() && self.starts(b"$'") => self.quote(Quote::Ansi),
                b'$' => self.dollar(),
                _ if parameter && S::SCOPES => self.parameter_fragment(),
                _ => {
                    let n = stops.find(self.rest()).unwrap_or(self.rest().len());
                    debug_assert_ne!(n, 0);
                    let first = begin == self.pos;
                    if self.shell == ShellDialect::Ksh
                        && !parameter
                        && self.rest().get(n) == Some(&b'(')
                        && matches!(self.rest()[n - 1], b'@' | b'+' | b'!' | b'?' | b'*')
                    {
                        if n > 1 {
                            self.literal(context, first, n - 1);
                        }
                        self.pattern();
                    } else if context == Word::Argument
                        && first
                        && self.option()
                        && self
                            .rest()
                            .get(n)
                            .is_some_and(|&b| !separator(b) && Some(b) != stop)
                    {
                        // --name="$value" is a single option. Its quoted
                        // value remains inside the option's TextMate scope.
                        self.open(Part::Option);
                        self.sink.token(Part::Word, self.pos..self.pos + n);
                        self.take(Part::OptionDash, 1);
                        self.open(Part::OptionName);
                        self.pos += n - 1;
                        context = Word::OptionTail;
                    } else if matches!(context, Word::Argument | Word::Unquoted)
                        && self.rest().get(n) == Some(&b'\\')
                        && !matches!(self.rest().get(n + 1), Some(b'\r' | b'\n'))
                    {
                        self.escaped_word(context, n, stops);
                    } else {
                        self.literal(context, first, n);
                    }
                }
            }
        }
        if context == Word::OptionTail {
            self.close();
            self.close();
        }
    }

    // Escapes split TextMate fragments but belong to one Zed word.
    fn escaped_word(&mut self, context: Word, mut n: usize, stops: &AsciiByteSet) {
        let fragment = if context == Word::Argument {
            Part::ArgumentFragment
        } else {
            Part::UnquotedFragment
        };
        self.open(Part::Word);
        loop {
            self.take(fragment, n);
            if !self.starts(b"\\") || matches!(self.rest().get(1), Some(b'\r' | b'\n')) {
                break;
            }
            self.escape();
            n = stops.find(self.rest()).unwrap_or(self.rest().len());
        }
        self.close();
    }

    fn literal(&mut self, context: Word, first: bool, n: usize) {
        let start = self.pos;
        let end = start + n;
        let text = &self.source[start..end];
        let digits =
            text.as_bytes()[0].is_ascii_digit() && text.bytes().all(|b| b.is_ascii_digit());
        match context {
            Word::Command => {
                if self.shell == ShellDialect::Bats
                    && let Some(part) = bats::command(text)
                {
                    self.take(part, n);
                    return;
                }
                let role = command(self.shell, text);
                if matches!(role, Some(Part::Unset)) {
                    self.sink.token(Part::UnsetName, start..end);
                } else if self.shell == ShellDialect::Bats && role.is_some() {
                    self.sink.token(Part::BuiltinName, start..end);
                } else {
                    self.sink.token(Part::Word, start..end);
                    self.sink.token(Part::CommandName, start..end);
                }
                if let Some(part) = role {
                    self.sink.token(part, start..end);
                }
            }
            Word::Argument if first && self.option() => {
                let kind = if text.as_bytes()[1..].iter().all(u8::is_ascii_digit) {
                    Part::NumericWord
                } else {
                    Part::Word
                };
                self.sink.token(kind, start..end);
                self.sink.token(Part::Option, start..end);
                self.sink.token(Part::OptionDash, start..start + 1);
                self.sink.token(Part::OptionName, start + 1..end);
            }
            Word::Argument if first && text == "-" => {
                self.sink.token(Part::Word, start..end);
                self.sink.token(Part::Option, start..end);
            }
            Word::OptionTail => self.sink.token(Part::Word, start..end),
            Word::Argument if digits => self.sink.token(Part::ArgumentNumber, start..end),
            Word::Argument => {
                self.sink.token(Part::BareArgument, start..end);
                for i in memchr2_iter(b'*', b'?', text.as_bytes()) {
                    self.sink.token(Part::Wildcard, start + i..start + i + 1);
                }
            }
            Word::Declaration if first && self.option() => {
                self.sink.token(Part::DeclarationFlag, start..end);
                self.sink.token(Part::OptionName, start..end);
            }
            Word::Unset => self.sink.token(Part::UnsetTarget, start..end),
            Word::Declaration => self.sink.token(self.assignment_part(n), start..end),
            Word::DeclarationValue if digits => self.sink.token(Part::Number, start..end),
            Word::DeclarationValue => self.sink.token(Part::DeclarationValue, start..end),
            Word::Unquoted if digits => self.sink.token(Part::UnquotedNumber, start..end),
            Word::Unquoted => self.sink.token(Part::Unquoted, start..end),
            Word::Case if S::SCOPES => return self.case_text(text),
            Word::Case => {
                self.sink.token(Part::Word, start..end);
                self.sink.token(Part::CaseWord, start..end);
            }
            Word::Test if digits => self.sink.token(Part::Number, start..end),
            Word::Test => self.sink.token(Part::Word, start..end),
            Word::TestName => self.sink.token(Part::TestName, start..end),
            Word::Parameter => self.sink.token(Part::ParameterWord, start..end),
            Word::Pattern | Word::ReplacementPattern => {
                self.sink.token(Part::ParameterPattern, start..end)
            }
        }
        self.pos = end;
    }

    fn case_text(&mut self, text: &str) {
        let start = self.pos;
        let mut class = false;
        for (i, byte) in text.bytes().enumerate() {
            let part = match byte {
                b'[' | b']' => {
                    class = byte == b'[';
                    continue;
                }
                b'*' if !class => Part::CaseStar,
                b'?' if !class => Part::CaseQuestion,
                _ => continue,
            };
            self.take(Part::CaseWord, start + i - self.pos);
            self.take(part, 1);
        }
        self.take(Part::CaseWord, start + text.len() - self.pos);
    }

    // TextMate scopes the individual words and operators inside a fallback
    // or removal pattern. Zed captures the entire literal in one range.
    fn parameter_fragment(&mut self) {
        match self.rest() {
            [b':', b'-' | b'=' | b'?', ..] => self.take(Part::ParameterOp, 2),
            [b'!' | b':' | b'*' | b'@' | b'#' | b'%' | b'/', ..] => self.take(Part::ParameterOp, 1),
            [b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-', ..] => {
                let n = self
                    .rest()
                    .iter()
                    .take_while(|&&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                    .count();
                self.take(Part::ParameterWord, n);
            }
            _ => self.bump(),
        }
    }

    fn escape(&mut self) {
        if !self.continuation() {
            let end = ascii::next_char(self.source, self.pos + 1);
            self.take(Part::Escape, end - self.pos);
        }
    }

    pub(super) fn quote(&mut self, kind: Quote) {
        self.open(Part::Quoted(kind));
        self.take(Part::OpenQuote, if kind == Quote::Ansi { 2 } else { 1 });
        match kind {
            Quote::Single => {
                self.pos += memchr(b'\'', self.rest()).unwrap_or(self.rest().len());
            }
            Quote::Double => self.interpolated(true),
            Quote::Ansi => {
                while let Some(at) = memchr2(b'\'', b'\\', self.rest()) {
                    self.pos += at;
                    if self.starts(b"'") {
                        break;
                    }
                    let end = match self.rest() {
                        [b'\\', b'c', next, ..] if !matches!(next, b'\'' | b'\n' | b'\r') => {
                            ascii::next_char(self.source, self.pos + 2)
                        }
                        _ if S::SCOPES => crate::escape::c_style(self.source, self.pos),
                        _ => ascii::next_char(self.source, self.pos + 1),
                    };
                    self.take(Part::AnsiEscape, end - self.pos);
                }
                if !self.starts(b"'") {
                    self.pos = self.source.len();
                }
            }
        }
        if self.peek().is_some() {
            self.take(Part::CloseQuote, 1);
        }
        self.close();
    }

    // Here-documents without a quoted delimiter use double-quoted expansion
    // rules, except that quote characters are part of the document text.
    pub(super) fn interpolated(&mut self, double: bool) {
        const DOC: AsciiByteSet = AsciiByteSet::new(b"\\$`");
        const STRING: AsciiByteSet = DOC.with_bytes(b"\"");
        let stops = if double { &STRING } else { &DOC };
        while let Some(i) = stops.find(self.rest()) {
            self.pos += i;
            match self.rest()[0] {
                b'"' => return,
                b'$' => self.dollar(),
                b'`' => self.substitution(Substitution::Backtick),
                _ if matches!(
                    self.rest().get(1),
                    Some(b'\\' | b'$' | b'`' | b'\r' | b'\n')
                ) || (double && self.starts(b"\\\"")) =>
                {
                    self.escape()
                }
                _ => self.pos += 1,
            }
        }
        self.pos = self.source.len();
    }

    fn substitution(&mut self, kind: Substitution) {
        let tick = kind == Substitution::Backtick;
        let stop = match kind {
            Substitution::Braced => b'}',
            Substitution::Backtick => b'`',
            _ => b')',
        };
        self.open(Part::Substitution(kind));
        self.take(
            Part::SubstitutionDelimiter(kind, true),
            if tick { 1 } else { 2 },
        );
        if self.depth < MAX_DEPTH {
            self.depth += 1;
            self.commands(Some(stop));
            self.depth -= 1;
        }
        if self.peek() == Some(stop) {
            if !tick {
                self.sink
                    .token(Part::ExpansionBracket, self.pos..self.pos + 1);
            }
            self.take(Part::SubstitutionDelimiter(kind, false), 1);
        }
        self.close();
    }

    pub(super) fn dollar(&mut self) {
        match self.rest().get(1) {
            Some(b'(') if self.starts(b"$((") => self.arithmetic(true),
            Some(b'(') => self.substitution(Substitution::Command),
            Some(b'{')
                if self.shell == ShellDialect::Ksh
                    && self.rest().get(2).is_some_and(u8::is_ascii_whitespace) =>
            {
                self.substitution(Substitution::Braced)
            }
            Some(b'{') => {
                if self.depth == MAX_DEPTH {
                    self.pos += 2;
                    return;
                }
                self.depth += 1;
                self.parameter();
                self.depth -= 1;
            }
            _ => {
                let tail = &self.source[self.pos + 1..];
                let length_target = if self.shell == ShellDialect::Zsh && tail.starts_with('#') {
                    variable(self.shell, &tail[1..], false)
                } else {
                    None
                };
                let Some((kind, n)) = length_target.or_else(|| variable(self.shell, tail, false))
                else {
                    self.take(Part::ExpansionOperator, 1);
                    return;
                };
                self.sink
                    .token(Part::ExpansionOperator, self.pos..self.pos + 1);
                self.take(Part::Dollar(kind), 1);
                if length_target.is_some() {
                    self.take(Part::ParameterOp, 1);
                }
                self.take(Part::Variable(kind), n);
            }
        }
    }

    pub(super) fn subscript(&mut self, assignment: bool) {
        let bracket = if assignment {
            Part::ArrayAccess
        } else {
            Part::ParameterIndex
        };
        let number = if assignment {
            Part::ArrayNumber
        } else {
            Part::NumericWord
        };
        let key = if assignment {
            Part::ArrayKey
        } else {
            Part::ParameterWord
        };
        self.take(bracket, 1);
        while !matches!(self.peek(), None | Some(b']' | b'}' | b'\r' | b'\n')) {
            match self.rest()[0] {
                b'$' => self.dollar(),
                b'\\' => self.escape(),
                b'0'..=b'9' => self.take(number, ascii::word_len(self.rest())),
                b'@' | b'*' => self.take(Part::ParameterAll, 1),
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.take(key, ascii::word_len(self.rest())),
                _ => self.bump(),
            }
        }
        if self.starts(b"]") {
            self.take(bracket, 1);
        }
    }

    fn parameter(&mut self) {
        let positional = self.rest().get(2).is_some_and(u8::is_ascii_digit);
        // The Bash query captures the full expansion a second time in
        // its delimiter rule. Bats uses only one expansion capture.
        self.open(Part::Parameter);
        if self.shell != ShellDialect::Bats {
            self.open(Part::Parameter);
        }
        self.sink.token(Part::ParameterOpen, self.pos..self.pos + 2);
        self.take(Part::ParameterDollar(positional), 1);
        self.take(Part::ParameterBrace(true, positional), 1);
        self.open(Part::ParameterBody);

        // The optional flag list is part of Zsh's parameter syntax.
        if self.shell == ShellDialect::Zsh && self.starts(b"(") {
            self.take(Part::ParameterOp, 1);
            while !matches!(self.peek(), None | Some(b')' | b'}' | b'\n' | b'\r')) {
                if self.starts(b"\\") {
                    self.escape();
                } else {
                    self.bump();
                }
            }
            if self.starts(b")") {
                self.take(Part::ParameterOp, 1);
            }
        }
        if matches!(self.peek(), Some(b'!' | b'#')) && !self.starts(b"#}") && !self.starts(b"!}") {
            self.take(Part::ParameterOp, 1);
        }
        if let Some((kind, n)) = variable(self.shell, &self.source[self.pos..], true) {
            self.take(Part::Variable(kind), n);
        }
        if self.extended() && self.starts(b"[") {
            self.subscript(false);
        }
        let op_len = match self.rest() {
            [b':', b'-' | b'=' | b'?' | b'+', ..] => 2,
            [op @ (b'%' | b'#' | b'/' | b'^' | b','), second, ..] if op == second => 2,
            [
                b':' | b'-' | b'+' | b'?' | b'=' | b'#' | b'%' | b'/' | b'^' | b',' | b'@',
                ..,
            ] => 1,
            _ => 0,
        };
        let op = self.peek();
        if op_len > 0 {
            let default = op == Some(b':') && op_len == 2;
            self.take(
                if default {
                    Part::ParameterDefault
                } else {
                    Part::ParameterOp
                },
                op_len,
            );
            match op {
                Some(b'#' | b'%') => self.word(Word::Pattern, Some(b'}')),
                Some(b'/') => {
                    self.word(Word::ReplacementPattern, Some(b'}'));
                    if self.starts(b"/") {
                        self.take(Part::ParameterOp, 1);
                    }
                }
                Some(b':') if !default => {
                    while let Some(c) = self.peek() {
                        match c {
                            b'0'..=b'9' => {
                                self.take(Part::NumericWord, ascii::word_len(self.rest()))
                            }
                            b':' | b'-' | b'+' => self.take(Part::ParameterOp, 1),
                            b'$' => self.dollar(),
                            _ => break,
                        }
                    }
                }
                _ => {}
            }
        }
        self.word(Word::Parameter, Some(b'}'));
        self.close();
        if self.starts(b"}") {
            self.sink
                .token(Part::ExpansionBracket, self.pos..self.pos + 1);
            self.take(Part::ParameterBrace(false, positional), 1);
        }
        self.close();
        if self.shell != ShellDialect::Bats {
            self.close();
        }
    }
}

fn variable(shell: ShellDialect, source: &str, braced: bool) -> Option<(Variable, usize)> {
    let bytes = source.as_bytes();
    if shell == ShellDialect::Ksh
        && braced
        && let Some(n) = ksh::name_len(bytes)
    {
        return Some((Variable::Name, n));
    }
    Some(match *bytes.first()? {
        b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
            let n = ascii::word_len(bytes);
            (Variable::named(shell, &source[..n]), n)
        }
        b'0'..=b'9' if braced => (
            Variable::Digit,
            bytes.iter().take_while(|b| b.is_ascii_digit()).count(),
        ),
        b'0'..=b'9' => (Variable::Digit, 1),
        b'@' => (Variable::At, 1),
        b'!' | b'?' | b'*' | b'$' | b'#' | b'-' => (Variable::Special, 1),
        _ => return None,
    })
}

fn command(shell: ShellDialect, name: &str) -> Option<Part> {
    Some(match name {
        "unset" => Part::Unset,
        "break" => Part::Break,
        "return" => Part::Return,
        "continue" => Part::Continue,
        "." | ":" | "cd" | "command" | "echo" | "eval" | "exec" | "exit" | "false" | "getopts"
        | "hash" | "jobs" | "kill" | "printf" | "pwd" | "read" | "set" | "shift" | "test"
        | "trap" | "true" | "type" | "umask" | "unalias" | "wait" | "alias" | "bg" | "fg"
        | "times" | "ulimit" => Part::Builtin,
        "builtin" | "disown" | "history" | "let" if shell != ShellDialect::Sh => Part::Builtin,
        "source" | "dirs" | "popd" | "pushd" | "suspend" | "enable"
            if !matches!(shell, ShellDialect::Sh | ShellDialect::Ksh) =>
        {
            Part::Builtin
        }
        "bind" | "compgen" | "complete" | "compopt" | "caller" | "help" | "mapfile"
        | "readarray" | "shopt"
            if matches!(shell, ShellDialect::Bash | ShellDialect::Bats) =>
        {
            Part::Builtin
        }
        "autoload" | "emulate" | "print" | "setopt" | "unsetopt" | "whence" | "zmodload"
        | "zstyle" | "bindkey" | "compdef"
            if shell == ShellDialect::Zsh =>
        {
            Part::Builtin
        }
        "autoload" | "print" | "whence" | "hist" | "fc" | "redirect" | "universe"
            if shell == ShellDialect::Ksh =>
        {
            Part::Builtin
        }
        "fc" | "logout" if shell == ShellDialect::Bats => Part::Builtin,
        _ => return None,
    })
}
