use std::borrow::Cow;

use super::{Part, Scanner, ShellDialect, Sink, Word, ascii, separator};

pub(super) struct HereDoc<'src> {
    delimiter: Cow<'src, [u8]>,
    quoted: bool,
    strip: bool,
}

impl<'src, S: Sink<Part>> Scanner<'src, '_, S> {
    pub(super) fn redirect_at(&self) -> Option<usize> {
        if self.process_substitution() {
            return None;
        }
        if self.starts(b"&>") && self.extended() {
            return Some(0);
        }
        let digits = self
            .rest()
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        matches!(self.rest().get(digits), Some(b'<' | b'>')).then_some(digits)
    }

    pub(super) fn redirect(
        &mut self,
        digits: usize,
        docs: &mut Vec<HereDoc<'src>>,
        stop: Option<u8>,
    ) {
        if digits > 0 {
            let fd = if digits == 1 {
                self.rest()[0] - b'0'
            } else {
                u8::MAX
            };
            self.take(Part::Descriptor(fd), digits);
        }
        match self.rest() {
            [b'<' | b'>', b'&', b'p', ..]
                if self.shell == ShellDialect::Ksh && self.boundary(3) =>
            {
                self.take(Part::Redirect, 3);
                return;
            }
            [b'<' | b'>', b'#', ..] if self.shell == ShellDialect::Ksh => {
                self.take(Part::Redirect, if self.starts(b"<##") { 3 } else { 2 });
                self.skip_spaces();
                if self.starts(b"((") {
                    self.arithmetic(false);
                    return;
                }
            }
            [b'<', b'<', b'<', ..] if self.extended() => self.take(Part::HereString, 3),
            [b'<', b'<', ..] => {
                let strip = self.starts(b"<<-");
                self.take(Part::HereDoc(strip), if strip { 3 } else { 2 });
                self.skip_spaces();
                if let Some(doc) = self.delimiter(strip) {
                    docs.push(doc);
                }
                return;
            }
            [b'>' | b'<', b'&', ..] => {
                self.take(Part::Redirect, 2);
                let n = self
                    .rest()
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                if n > 0 && self.boundary(n) {
                    self.take(Part::DuplicatedDescriptor, n);
                    return;
                }
            }
            [b'&', b'>', b'>', ..] => self.take(Part::Redirect, 3),
            [b'>', b'>' | b'|', ..] | [b'<', b'>', ..] | [b'&', b'>', ..] => {
                self.take(Part::Redirect, 2)
            }
            _ => self.take(Part::Redirect, 1),
        }
        self.skip_spaces();
        if !self.starts(b"#") {
            self.word(Word::Argument, stop);
        }
    }

    fn delimiter(&mut self, strip: bool) -> Option<HereDoc<'src>> {
        if separator(self.peek()?) || self.starts(b"#") {
            return None;
        }
        self.open(Part::HereDocStart);
        let mut delimiter: Cow<'_, [u8]> = Cow::Borrowed(&[]);
        let mut quote = None;
        let mut quoted = false;
        let mut start = self.pos;
        while let Some(b) = self.peek() {
            let boundary = matches!(b, b'\r' | b'\n') || (quote.is_none() && separator(b));
            let marker = match quote {
                Some(q) => b == q || (q == b'"' && self.starts(b"\\\"")),
                None => matches!(b, b'\'' | b'"' | b'\\'),
            };
            if !boundary && !marker {
                self.bump();
                continue;
            }
            self.delimiter_chunk(&mut delimiter, start);
            if boundary {
                break;
            }
            quoted = true;
            self.take(Part::HereDocQuote, 1);
            start = self.pos;
            if b == b'\\' {
                if !matches!(self.peek(), None | Some(b'\r' | b'\n')) {
                    self.bump();
                }
            } else {
                quote = if quote.is_some() { None } else { Some(b) };
            }
        }
        if self.peek().is_none() {
            self.delimiter_chunk(&mut delimiter, start);
        }
        self.close();
        Some(HereDoc {
            delimiter,
            quoted,
            strip,
        })
    }

    // The common forms EOF, 'EOF' and "EOF" all borrow a single slice.
    // Mixed quoting only allocates when quote removal splits the delimiter.
    fn delimiter_chunk(&mut self, delimiter: &mut Cow<'src, [u8]>, start: usize) {
        if self.pos == start {
            return;
        }
        let chunk = &self.source.as_bytes()[start..self.pos];
        if delimiter.is_empty() {
            *delimiter = Cow::Borrowed(chunk);
        } else {
            delimiter.to_mut().extend_from_slice(chunk);
        }
        self.sink.token(Part::HereDocName, start..self.pos);
    }

    // The command line may contain several redirects. Their bodies start
    // on the next line in lexical order, even across a pipe or semicolon.
    pub(super) fn documents(&mut self, docs: &mut Vec<HereDoc<'src>>) {
        let count = docs.len();
        for (i, doc) in docs.drain(..).enumerate() {
            let mut line = self.pos;
            let bytes = self.source.as_bytes();
            let mut terminator = None;
            while line < bytes.len() {
                let end = line + ascii::line_end(&bytes[line..]);
                let mut text = &bytes[line..end];
                if doc.strip {
                    text = &text[text.iter().take_while(|&&b| b == b'\t').count()..];
                }
                if text == doc.delimiter.as_ref() {
                    terminator = Some(end);
                    break;
                }
                line = end;
                if line < bytes.len() {
                    line += if bytes[line..].starts_with(b"\r\n") {
                        2
                    } else {
                        1
                    };
                }
            }
            self.sink.token(
                Part::HereDocBody {
                    quoted: doc.quoted,
                    strip: doc.strip,
                },
                self.pos..line,
            );
            if !doc.quoted {
                // Limit nested expansions to this document. An unfinished
                // expression must not consume the delimiter or later commands.
                let source = self.source;
                self.source = &source[..line];
                self.interpolated(false);
                self.source = source;
            }
            self.pos = line;
            let Some(end) = terminator else { break };
            self.sink.token(Part::HereDocStart, self.pos..end);
            self.take(Part::HereDocName, end - self.pos);
            if i + 1 < count && self.peek().is_some() {
                self.skip_newline();
            }
        }
    }
}
