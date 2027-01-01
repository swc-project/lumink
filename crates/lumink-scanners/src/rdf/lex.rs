//! Token boundaries from the RDF grammar (Turtle §6.5 and SPARQL §19).
//! All lengths here are byte lengths relative to the supplied suffix.

use crate::ascii;

use super::{Part, Rdf};

#[derive(Clone, Copy)]
pub(super) enum Token {
    Name { colon: usize, len: usize },
    Iri(usize),
    String(u8),
    Leaf(Part, usize),
    Group(Group),
    Unknown(usize),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Group {
    Document,
    Properties,
    Collection,
    Expression,
    Graph,
    Triple,
    Annotation,
}

pub(super) fn next(rdf: Rdf, text: &str, after_value: bool) -> Token {
    use Token::{Group as Begin, Leaf, Unknown};
    let bytes = text.as_bytes();
    let first = bytes[0];
    let query = rdf == Rdf::Sparql;
    match first {
        b'<' if bytes.starts_with(b"<<") => Begin(Group::Triple),
        b'{' if bytes.starts_with(b"{|") => Begin(Group::Annotation),
        b'{' => Begin(Group::Graph),
        b'[' => {
            let end = whitespace(bytes, 1);
            if bytes.get(end) == Some(&b']') {
                Leaf(Part::Anonymous, end + 1)
            } else {
                Begin(Group::Properties)
            }
        }
        b'(' => Begin(Group::Collection),
        b')' | b']' | b'}' => Leaf(Part::Bracket(first), 1),
        b',' | b';' => Leaf(Part::Delimiter(first), 1),
        b'\'' | b'"' => Token::String(first),
        b'<' if !after_value && let Some(len) = iri_len(bytes, rdf) => Token::Iri(len),
        b'?' | b'$' if query && starts_name(&text[1..]) => {
            Leaf(Part::Variable, name_end(text, 1, Name::Variable))
        }
        b'_' if bytes.starts_with(b"_:") && starts_name(&text[2..]) => {
            Leaf(Part::BlankNode, name_end(text, 2, Name::Blank))
        }
        b'@' => {
            let end = lang_end(bytes);
            match &text[..end] {
                "@prefix" | "@base" if !query => Leaf(Part::Directive, end),
                _ => Unknown(end),
            }
        }
        b':' => Token::Name {
            colon: 0,
            len: name_end(text, 1, Name::Local),
        },
        b'0'..=b'9' => Leaf(Part::Number, number_end(bytes, 0)),
        b'.' if bytes.get(1).is_some_and(u8::is_ascii_digit) => {
            Leaf(Part::Number, number_end(bytes, 0))
        }
        b'.' => Leaf(Part::Delimiter(first), 1),
        b'+' | b'-' if !after_value && starts_number(&bytes[1..]) => {
            Leaf(Part::Number, number_end(bytes, 1))
        }
        b'^' if bytes.starts_with(b"^^") => Leaf(Part::DatatypeMarker, 2),
        b'!' | b'<' | b'>' | b'=' | b'&' | b'|' | b'*' | b'+' | b'-' | b'/' | b'^' | b'?'
        | b'~'
            if query =>
        {
            let pair = matches!(bytes.get(..2), Some(b"<=" | b">=" | b"!=" | b"&&" | b"||"));
            Leaf(Part::Operator, 1 + usize::from(pair))
        }
        _ if first.is_ascii_alphabetic() || !first.is_ascii() && text.starts_with(base) => {
            let end = name_end(text, 0, Name::Prefix);
            if bytes.get(end) == Some(&b':') {
                Token::Name {
                    colon: end,
                    len: name_end(text, end + 1, Name::Local),
                }
            } else if let Some(part) = word(rdf, &text[..end]) {
                Leaf(part, end)
            } else {
                Unknown(end)
            }
        }
        _ => Unknown(ascii::next_char(text, 0)),
    }
}

fn word(rdf: Rdf, text: &str) -> Option<Part> {
    // Test the case-sensitive RDF shorthand before folding query keywords.
    if text == "a" {
        return Some(Part::TypePredicate);
    }
    let mut buf = [0; 16];
    Some(match ascii::lowercase(text, &mut buf)? {
        "prefix" | "base" => Part::Directive,
        "true" | "false" if rdf == Rdf::Sparql || matches!(text, "true" | "false") => Part::Boolean,
        "graph" => Part::Keyword,
        _ if rdf == Rdf::Turtle => return None,
        "select" | "construct" | "ask" | "describe" | "where" | "from" | "named" | "optional"
        | "filter" | "union" | "minus" | "service" | "bind" | "values" | "order" | "by"
        | "limit" | "offset" | "group" | "having" | "distinct" | "reduced" | "as" | "add"
        | "all" | "asc" | "clear" | "copy" | "create" | "default" | "delete" | "data" | "desc"
        | "drop" | "in" | "insert" | "into" | "load" | "move" | "silent" | "to" | "undef"
        | "using" | "with" | "reifier" | "version" => Part::Keyword,
        "not" | "exists" => Part::Existence,
        "separator" => Part::Separator,
        "str" | "lang" | "datatype" | "bound" | "iri" | "uri" | "bnode" | "rand" | "abs"
        | "ceil" | "floor" | "round" | "concat" | "strlen" | "ucase" | "lcase"
        | "encode_for_uri" | "contains" | "strstarts" | "strends" | "strbefore" | "strafter"
        | "year" | "month" | "day" | "hours" | "minutes" | "seconds" | "timezone" | "tz"
        | "now" | "uuid" | "struuid" | "md5" | "sha1" | "sha256" | "sha384" | "sha512"
        | "coalesce" | "if" | "strlang" | "strdt" | "sameterm" | "isiri" | "isblank"
        | "isliteral" | "isnumeric" | "regex" | "count" | "sum" | "min" | "max" | "avg"
        | "sample" | "group_concat" | "langmatches" | "isuri" | "replace" | "substr" | "triple"
        | "istriple" | "subject" | "predicate" | "object" | "langdir" | "strlangdir"
        | "haslang" | "haslangdir" => Part::Function,
        _ => return None,
    })
}

// RDF's PN_CHARS_BASE permits e.g. supplementary symbols that XID does not.
fn base(ch: char) -> bool {
    matches!(ch,
        '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{2ff}'
        | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}' | '\u{200c}'..='\u{200d}'
        | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}' | '\u{3001}'..='\u{d7ff}'
        | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}' | '\u{10000}'..='\u{effff}')
}

fn starts_name(text: &str) -> bool {
    text.as_bytes().first().is_some_and(|&b| {
        b.is_ascii_alphanumeric() || b == b'_' || (!b.is_ascii() && text.starts_with(base))
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Name {
    Prefix,
    Local,
    Blank,
    Variable,
}

// The last legal end excludes trailing dots and includes escaped ones.
fn name_end(text: &str, start: usize, kind: Name) -> usize {
    let bytes = text.as_bytes();
    let mut at = start;
    let mut end = start;
    while let Some(&b) = bytes.get(at) {
        match b {
            b'.' if kind != Name::Variable && at > start => {
                at += 1;
                continue;
            }
            b'-' if kind != Name::Variable && at > start => at += 1,
            b':' if kind == Name::Local => at += 1,
            b'%' if kind == Name::Local && hex(bytes, at + 1, 2) => at += 3,
            b'\\'
                if kind == Name::Local
                    && bytes
                        .get(at + 1)
                        .is_some_and(|b| b"_~.-!$&'()*+,;=/?#@%".contains(b)) =>
            {
                at += 2;
            }
            _ if b.is_ascii_alphanumeric() || b == b'_' => at += ascii::word_len(&bytes[at..]),
            _ if !b.is_ascii() => {
                let ch = text[at..].chars().next().unwrap();
                if !base(ch)
                    && !(at > start
                        && matches!(ch, '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}'))
                {
                    break;
                }
                at += ch.len_utf8();
            }
            _ => break,
        }
        end = at;
    }
    end
}

fn hex(bytes: &[u8], at: usize, len: usize) -> bool {
    bytes
        .get(at..at + len)
        .is_some_and(|s| s.iter().all(u8::is_ascii_hexdigit))
}

pub(super) fn unicode_escape(bytes: &[u8]) -> Option<usize> {
    match bytes.get(1)? {
        b'u' if hex(bytes, 2, 4) => Some(6),
        b'U' if hex(bytes, 2, 8) => Some(10),
        _ => None,
    }
}

fn iri_len(bytes: &[u8], rdf: Rdf) -> Option<usize> {
    let mut at = 1;
    while let Some(&b) = bytes.get(at) {
        match b {
            b'>' => return Some(at + 1),
            b'\\' => at += unicode_escape(&bytes[at..])?,
            0..=32 | b'<' | b'"' | b'{' | b'}' | b'|' | b'^' | b'`' => break,
            _ => at += 1,
        }
    }
    // Keep a partial IRI intact while typing, especially one containing a
    // fragment. An ambiguous '<' in a query falls back to an operator.
    (at > 1 && (rdf == Rdf::Turtle || memchr::memchr2(b':', b'#', &bytes[1..at]).is_some()))
        .then_some(at)
}

pub(super) fn whitespace(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
        at += 1;
    }
    at
}

pub(super) fn lang_end(bytes: &[u8]) -> usize {
    let mut at = 1;
    while bytes.get(at).is_some_and(u8::is_ascii_alphabetic) {
        at += 1;
    }
    if at == 1 {
        return 1;
    }
    while bytes.get(at) == Some(&b'-') && bytes.get(at + 1).is_some_and(u8::is_ascii_alphanumeric) {
        at += 1;
        while bytes.get(at).is_some_and(u8::is_ascii_alphanumeric) {
            at += 1;
        }
    }
    if matches!(bytes.get(at..at + 5), Some(b"--ltr" | b"--rtl")) {
        at += 5;
    }
    at
}

fn starts_number(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(u8::is_ascii_digit)
        || bytes.first() == Some(&b'.') && bytes.get(1).is_some_and(u8::is_ascii_digit)
}

// RDF has decimal digits only. In '1.' the dot terminates the triple,
// while '1.e2' is a single double literal.
fn number_end(bytes: &[u8], mut at: usize) -> usize {
    fn digits(bytes: &[u8], mut i: usize) -> usize {
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    }
    at = digits(bytes, at);
    let dot = bytes.get(at) == Some(&b'.');
    let fraction = digits(bytes, at + usize::from(dot));
    if matches!(bytes.get(fraction), Some(b'e' | b'E')) {
        let first =
            fraction + 1 + usize::from(matches!(bytes.get(fraction + 1), Some(b'+' | b'-')));
        let end = digits(bytes, first);
        if end > first {
            return end;
        }
    }
    if dot && fraction == at + 1 {
        at
    } else {
        fraction
    }
}
