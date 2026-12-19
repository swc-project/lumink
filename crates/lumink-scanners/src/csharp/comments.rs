//! Documentation comments keep a single comment capture. TextMate adds
//! the XML tag and attribute scopes within it.

use super::{Part, Sink, scan::Scanner};
use crate::{ascii, code};

pub(super) fn documentation_line(bytes: &[u8]) -> bool {
    bytes.starts_with(b"///") && !bytes.starts_with(b"////")
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn comment(&mut self, start: usize) -> usize {
        let line = self.bytes[start + 1] == b'/';
        let end = if line {
            start + ascii::line_end(&self.bytes[start..])
        } else {
            code::block_comment_end(self.bytes, start, false)
        };
        let text = &self.bytes[start..end];
        let closed = !line && text[2..].ends_with(b"*/");
        let doc = documentation_line(text)
            || !line && text.starts_with(b"/**") && !text.starts_with(b"/***") && text != b"/**/";
        let kind = if doc {
            Part::Documentation
        } else if line {
            Part::LineComment
        } else {
            Part::BlockComment
        };
        self.out.token(kind, start..end);
        let body = start + 2 + usize::from(doc);
        self.out.token(Part::CommentMarker, start..body);
        if doc {
            self.documentation(body, end - 2 * usize::from(closed));
        }
        if closed {
            self.out.token(Part::CommentMarker, end - 2..end);
        }
        end
    }

    fn documentation(&mut self, mut at: usize, end: usize) {
        let bytes = &self.bytes[..end];
        let text = &self.text[..end];
        while let Some(offset) = memchr::memchr(b'<', &bytes[at..]) {
            let open = at + offset;
            at = open + 1;
            at += usize::from(bytes.get(at) == Some(&b'/'));
            let name_end = code::ident_end(text, at, b"-:");
            if name_end == at {
                continue;
            }
            self.out.open(Part::XmlTag, open);
            self.out.token(Part::XmlTagMarker, open..at);
            self.out.token(Part::XmlName, at..name_end);
            at = name_end;
            while at < end {
                let start = at;
                match bytes[at] {
                    b'<' => break,
                    b'>' => {
                        at += 1;
                        self.out.token(Part::XmlTagMarker, start..at);
                        break;
                    }
                    b'/' if bytes.get(at + 1) == Some(&b'>') => {
                        at += 2;
                        self.out.token(Part::XmlTagMarker, start..at);
                        break;
                    }
                    b'=' => {
                        at += 1;
                        self.out.token(Part::XmlEquals, start..at);
                    }
                    b'"' | b'\'' => {
                        at = code::quoted_end(text, at);
                        self.out.token(Part::XmlValue, start..at);
                        self.out.token(Part::OpenString, start..start + 1);
                        if at > start + 1 && bytes[at - 1] == bytes[start] {
                            self.out.token(Part::CloseString, at - 1..at);
                        }
                    }
                    _ => {
                        at = code::ident_end(text, at, b"-:");
                        if at == start {
                            at = ascii::next_char(text, at);
                        } else {
                            self.out.token(Part::XmlAttribute, start..at);
                        }
                    }
                }
            }
            self.out.close(at);
        }
    }
}
