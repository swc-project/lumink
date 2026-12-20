//! ksh93 sh(1), "Parameter Expansion" and "Compound variable assignment".
//! Restrict dotted names to assignments and braced parameters. For example,
//! the suffix of $file.txt is literal even when file has compound members.

use super::{MAX_DEPTH, Part, Quote, Scanner, Sink, ascii};

fn name_start(byte: Option<&u8>) -> bool {
    matches!(byte, Some(b'a'..=b'z' | b'A'..=b'Z' | b'_'))
}

pub(super) fn name_len(bytes: &[u8]) -> Option<usize> {
    let mut at = usize::from(bytes.first() == Some(&b'.'));
    if !name_start(bytes.get(at)) {
        return None;
    }
    at += ascii::word_len(&bytes[at..]);
    while bytes.get(at) == Some(&b'.') && name_start(bytes.get(at + 1)) {
        at += 1;
        at += ascii::word_len(&bytes[at..]);
    }
    Some(at)
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    // In KornShell a parenthesized alternative list stays in the current
    // word. Pipes and right parentheses inside it cannot end a case arm.
    pub(super) fn pattern(&mut self) {
        self.open(Part::CaseWord);
        self.pos += 2;
        if self.depth < MAX_DEPTH {
            self.depth += 1;
            let mut nesting = 1usize;
            let mut class = false;
            while let Some(b) = self.peek() {
                match b {
                    b'\n' | b'\r' => break,
                    b'\\' => self.pos = ascii::next_char(self.source, self.pos + 1),
                    b'[' | b']' => {
                        class = b == b'[';
                        self.pos += 1;
                    }
                    _ if class => self.bump(),
                    b'(' => {
                        nesting += 1;
                        self.pos += 1;
                    }
                    b')' => {
                        nesting -= 1;
                        self.pos += 1;
                        if nesting == 0 {
                            break;
                        }
                    }
                    b'$' => self.dollar(),
                    b'\'' => self.quote(Quote::Single),
                    b'"' => self.quote(Quote::Double),
                    _ => self.bump(),
                }
            }
            self.depth -= 1;
        }
        self.close();
    }

    pub(super) fn compound_assignment(&mut self) -> bool {
        // A parenthesized word list may also be an indexed array. Dispatch
        // using only the first item, without reparsing the full group.
        let saved = self.pos;
        self.pos += 1;
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
        let result = self.assignment_name().is_some() || self.modifier(self.head()).is_some();
        self.pos = saved;
        result
    }
}
