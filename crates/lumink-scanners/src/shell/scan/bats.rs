//! Bats extends Bash in statement position. Quoting and expansion in a test
//! title use the same scanner as the test body. See nertzy/tree-sitter-bats
//! v0.2.0 and the Bats test marker syntax in bats-core/docs.

use super::{Part, Scanner, Sink, Word, ascii};

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn test_header(&mut self) {
        self.take(Part::TestKeyword, b"@test".len());
        loop {
            self.skip_spaces();
            if self.starts(b"{") {
                self.group(Part::Group, Part::GroupBrace, b'}');
                break;
            }
            let before = self.pos;
            self.word(Word::TestName, None);
            if self.pos == before {
                break;
            }
        }
    }

    // A marker is meaningful only directly after the function's opening
    // brace and when the rest of that line contains no other text.
    pub(super) fn test_marker(&mut self) {
        let bytes = self.rest();
        let hash = ascii::skip_spaces(bytes);
        if hash == 0 || bytes.get(hash) != Some(&b'#') {
            return;
        }
        let marker = hash + 1 + ascii::skip_spaces(&bytes[hash + 1..]);
        let Some(tail) = bytes[marker..].strip_prefix(b"@test") else {
            return;
        };
        if matches!(
            tail.get(ascii::skip_spaces(tail)),
            None | Some(b'\n' | b'\r')
        ) {
            let at = self.pos + marker;
            self.pos += hash;
            self.comment();
            self.sink.token(Part::TestMarker, at..at + b"@test".len());
        }
    }
}

pub(super) fn hook(word: &str) -> bool {
    matches!(
        word,
        "setup" | "teardown" | "setup_file" | "teardown_file" | "setup_suite" | "teardown_suite"
    )
}

pub(super) fn fixture(word: &str) -> bool {
    matches!(
        word,
        "status" | "output" | "lines" | "stderr" | "stderr_lines"
    ) || word.starts_with("BATS_")
}

// The assertion helpers are provided by add-on libraries. Keep their
// command names separate from Bats' own helpers for both projections.
pub(super) fn command(word: &str) -> Option<Part> {
    match word {
        "run"
        | "load"
        | "skip"
        | "bats_load_library"
        | "bats_require_minimum_version"
        | "bats_pipe" => Some(Part::Helper),
        "fail" | "assert" | "refute" | "assert_equal" | "assert_not_equal" | "assert_success"
        | "assert_failure" | "assert_output" | "assert_line" | "refute_output" | "refute_line"
        | "stub" | "unstub" => Some(Part::Assertion),
        _ => None,
    }
}
