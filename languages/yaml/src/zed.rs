//! Ordered captures for the Zed YAML highlight query.
use crate::{
    parser::{self, Event, EventKind},
    token::{Kind, classify, quote_escapes, skip_trivia},
};
use lumink_core::{Capture, CaptureId};

pub(super) const CAPTURE_NAMES: &[&str] = &[
    "property",
    "string",
    "number",
    "boolean",
    "constant.builtin",
    "comment",
    "type",
    "punctuation.bracket",
    "punctuation.delimiter",
    "punctuation.special",
    "string.escape",
];

const PROPERTY: CaptureId = CaptureId(0);
const STRING: CaptureId = CaptureId(1);
const NUMBER: CaptureId = CaptureId(2);
const BOOLEAN: CaptureId = CaptureId(3);
const BUILTIN: CaptureId = CaptureId(4);
const COMMENT: CaptureId = CaptureId(5);
const TYPE: CaptureId = CaptureId(6);
const BRACKET: CaptureId = CaptureId(7);
const DELIMITER: CaptureId = CaptureId(8);
const SPECIAL: CaptureId = CaptureId(9);
const ESCAPE: CaptureId = CaptureId(10);

fn capture_id(kind: Kind, token: &str) -> Option<CaptureId> {
    Some(match kind {
        Kind::Key => PROPERTY,
        Kind::String | Kind::BlockString => STRING,
        Kind::Number => NUMBER,
        Kind::Boolean => BOOLEAN,
        Kind::Null => BUILTIN,
        Kind::Comment => COMMENT,
        Kind::Anchor | Kind::Alias | Kind::Tag => TYPE,
        Kind::Punctuation if matches!(token, "[" | "]" | "{" | "}") => BRACKET,
        Kind::Punctuation | Kind::BlockHeader => DELIMITER,
        Kind::DocumentMarker => SPECIAL,
        Kind::Directive => return None,
    })
}

// Standalone nodes in a flow mapping have no pair in the Zed grammar.
// An explicit block key can still have a property without a colon.
fn ends_flow_entry(source: &[u8], end: usize) -> bool {
    // An adjacent colon already establishes a pair. Only look through
    // whitespace and comments when the key might be a standalone node.
    source.get(end) != Some(&b':')
        && matches!(source.get(skip_trivia(source, end)), Some(b',' | b'}'))
}

pub(super) fn project(source: &str) -> Vec<Capture> {
    let mut captures: Vec<Capture> = Vec::new();
    // The block node includes trailing whitespace only at the end of the
    // stream. Adjust the raw body range even for an empty block.
    let block_end = |end: usize| {
        let whitespace = [' ', '\t', '\r', '\n'];
        let (before, after) = source.split_at(end);
        if after.trim_start_matches(whitespace).is_empty() {
            source.len() as u32
        } else {
            before.trim_end_matches(whitespace).len() as u32
        }
    };
    let mut block: Option<usize> = None;
    parser::parse(source, &mut |event: Event| {
        let Some(kind) = classify(source, &event) else {
            return;
        };
        let token = event.text(source);
        let range = event.range;
        let end = range.end as usize;
        let kind = if kind == Kind::Key && ends_flow_entry(source.as_bytes(), end) {
            Kind::String
        } else {
            kind
        };
        let Some(id) = capture_id(kind, token) else {
            return;
        };
        if let Some(index) = block.take() {
            let capture = &mut captures[index];
            if kind == Kind::BlockString {
                capture.range.end = block_end(end);
                return;
            }
            // An inline header comment belongs to the block even when empty.
            if kind == Kind::Comment
                && source
                    .get(capture.range.end as usize..range.start as usize)
                    .is_some_and(|gap| gap.bytes().all(|b| matches!(b, b' ' | b'\t')))
            {
                capture.range.end = block_end(end);
                block = Some(index);
            }
        }
        let mut push = |kind, range| captures.push(Capture { range, kind });
        match kind {
            Kind::Key => push(STRING, range),
            Kind::Anchor | Kind::Alias => {
                push(SPECIAL, (range.start..range.start + 1).into());
                if range.end > range.start + 1 {
                    push(id, (range.start + 1..range.end).into());
                }
                return;
            }
            Kind::BlockHeader => {
                push(STRING, (range.start..block_end(end)).into());
                push(id, range);
                block = Some(captures.len() - 2);
                return;
            }
            _ => {}
        }
        let base = range.start;
        push(id, range);
        if let EventKind::Scalar(scalar) = event.kind
            && scalar.has_escapes
        {
            quote_escapes(token, |start, end, _| {
                push(ESCAPE, (base + start as u32..base + end as u32).into())
            });
        }
    });
    captures
}
