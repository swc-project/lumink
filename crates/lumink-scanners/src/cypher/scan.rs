use memchr::{memchr, memchr2};

use super::{Cypher, Part, words};
use crate::{ascii, code, projection::Sink};

pub(super) fn scan(_: Cypher, source: &str, sink: &mut impl Sink<Part>) {
    Scanner {
        source,
        sink,
        at: 0,
    }
    .sequence(Group::Query, 0);
}

struct Scanner<'src, 'out, S> {
    source: &'src str,
    sink: &'out mut S,
    at: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Query,
    Subquery,
    Map,
    Node,
    Relationship,
    Parens,
    Labels,
    List,
}

impl Group {
    fn close(self) -> Option<u8> {
        match self {
            Self::Query => None,
            Self::Map | Self::Subquery => Some(b'}'),
            Self::Node | Self::Labels | Self::Parens => Some(b')'),
            Self::Relationship | Self::List => Some(b']'),
        }
    }
}

// Only the current group can decide whether ':' introduces a label or
// separates a key from its value. Closing a map restores its surrounding
// expression, including any graph pattern that contains the map.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    Clause,
    Operand,
    Name,
    Property,
    Key,
    MapColon,
    Label,
    AfterLabel,
    Is,
    Pattern,
    PathName,
    AfterNode,
    Procedure,
    Subquery,
}

const MAX_DEPTH: u8 = 48;

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    fn rest(&self) -> &[u8] {
        &self.source.as_bytes()[self.at..]
    }

    fn byte(&self, at: usize) -> Option<u8> {
        self.source.as_bytes().get(at).copied()
    }

    fn space(&self, mut at: usize) -> usize {
        while self.byte(at).is_some_and(|b| b.is_ascii_whitespace()) {
            at += 1;
        }
        at
    }

    fn emit(&mut self, part: Part, end: usize) {
        self.sink.token(part, self.at..end);
        self.at = end;
    }

    fn trivia(&mut self) {
        loop {
            self.at = self.space(self.at);
            match self.rest() {
                [b'/', b'/', ..] => {
                    self.emit(Part::LineComment, self.at + ascii::line_end(self.rest()));
                }
                [b'/', b'*', ..] => {
                    let end = code::block_comment_end(self.source.as_bytes(), self.at, false);
                    self.emit(Part::BlockComment, end);
                }
                [128..=255, ..] if self.source[self.at..].starts_with(char::is_whitespace) => {
                    self.at = ascii::next_char(self.source, self.at);
                }
                _ => return,
            }
        }
    }

    fn group(&mut self, group: Group, depth: u8) {
        self.emit(Part::Bracket, self.at + 1);
        if depth < MAX_DEPTH {
            self.sequence(group, depth + 1);
        }
    }

    fn sequence(&mut self, group: Group, depth: u8) {
        use Next::*;

        let mut next = match group {
            Group::Node | Group::Relationship => Name,
            Group::Map => Key,
            Group::Labels => Label,
            Group::Query | Group::Subquery => Clause,
            Group::Parens | Group::List => Operand,
        };
        loop {
            self.trivia();
            let Some(&b) = self.rest().first() else {
                return;
            };
            // Recover at a mismatched closer or statement boundary. Only the
            // matching group consumes its closer, unwinding patterns first.
            if matches!(b, b')' | b']' | b'}' | b';') && group != Group::Query {
                if group.close() == Some(b) {
                    self.emit(Part::Bracket, self.at + 1);
                }
                return;
            }

            next = match b {
                b'\'' | b'"' => {
                    self.string(b);
                    Clause
                }
                b'$' if self.name_start(self.at + 1)
                    || self.byte(self.at + 1).is_some_and(|c| c.is_ascii_digit()) =>
                {
                    self.emit(Part::ParameterMarker, self.at + 1);
                    self.emit(Part::Parameter, self.name_end(self.at));
                    Clause
                }
                b'0'..=b'9' | b'.'
                    if b != b'.' || self.byte(self.at + 1).is_some_and(|c| c.is_ascii_digit()) =>
                {
                    let end = code::number_end(self.source.as_bytes(), self.at, false);
                    self.emit(Part::Number, end);
                    Clause
                }
                b'.' if !self.rest().starts_with(b"..") => {
                    self.emit(Part::Dot, self.at + 1);
                    Property
                }
                b':' if !self.rest().starts_with(b"::") => {
                    self.emit(Part::Colon, self.at + 1);
                    if next == MapColon { Operand } else { Label }
                }
                b'|' | b'&' | b'!' if matches!(next, Label | AfterLabel) => {
                    self.emit(Part::Operator, self.at + 1);
                    Label
                }
                b'=' if next == PathName => {
                    self.emit(Part::Operator, self.at + 1);
                    Pattern
                }
                b',' | b';' => {
                    self.emit(Part::Delimiter, self.at + 1);
                    match (b, group, next) {
                        (b',', Group::Map, _) => Key,
                        (b',', _, AfterNode) => Pattern,
                        (b',', _, _) => Operand,
                        _ => Clause,
                    }
                }
                b'(' if next == Label => {
                    self.group(Group::Labels, depth);
                    AfterLabel
                }
                b'(' if self.node_start(next) => {
                    self.sink.open(Part::Pattern, self.at);
                    self.group(Group::Node, depth);
                    self.sink.close(self.at);
                    AfterNode
                }
                b'(' => {
                    self.group(Group::Parens, depth);
                    if next == Procedure { Subquery } else { Clause }
                }
                b'[' => {
                    self.group(Group::List, depth);
                    Clause
                }
                b'{' => {
                    let inner = if matches!(next, Procedure | Subquery) {
                        Group::Subquery
                    } else {
                        Group::Map
                    };
                    self.group(inner, depth);
                    Clause
                }
                b')' | b']' | b'}' => {
                    self.emit(Part::Bracket, self.at + 1);
                    Clause
                }
                _ if next == AfterNode && self.edge_start(self.at) => {
                    self.relationship(depth);
                    Pattern
                }
                _ if self.name_start(self.at) => self.word(next, depth),
                _ => {
                    self.operator();
                    if b == b':' { Clause } else { Operand }
                }
            };
        }
    }

    fn name_start(&self, at: usize) -> bool {
        self.byte(at).is_some_and(|b| {
            b.is_ascii_alphabetic()
                || matches!(b, b'_' | b'`')
                || !b.is_ascii() && self.source[at..].starts_with(unicode_ident::is_xid_start)
        })
    }

    fn name_end(&self, at: usize) -> usize {
        if self.byte(at) != Some(b'`') {
            return code::ident_end(self.source, at, b"");
        }
        let mut at = at + 1;
        while let Some(i) = memchr(b'`', &self.source.as_bytes()[at..]) {
            at += i + 1;
            if self.byte(at) != Some(b'`') {
                return at;
            }
            at += 1;
        }
        self.source.len()
    }

    fn word(&mut self, next: Next, depth: u8) -> Next {
        use Next::*;

        let end = self.name_end(self.at);
        let (part, after) = match next {
            Name => (Part::Variable, Clause),
            Property => (Part::Property, Clause),
            Key if self.byte(self.space(end)) == Some(b':') => (Part::Property, MapColon),
            Pattern if self.byte(self.space(end)) == Some(b'=') => (Part::Variable, PathName),
            Label => (Part::Label, AfterLabel),
            _ => return self.query_word(end, next, depth),
        };
        self.emit(part, end);
        after
    }

    fn query_word(&mut self, end: usize, next: Next, depth: u8) -> Next {
        use Next::*;

        let mut scratch = [0; 19];
        let word = ascii::lowercase(&self.source[self.at..end], &mut scratch).unwrap_or("");
        let (part, after) = match word {
            "null" => (Part::Null, Clause),
            "true" | "false" => (Part::Boolean, Clause),
            "or" | "xor" | "and" | "not" => (Part::Logic, Operand),
            _ if next == Is && !matches!(word, "typed" | "normalized") => (Part::Label, AfterLabel),
            "return" => (Part::Return, Operand),
            "match" | "create" | "merge" | "insert" | "for" => (Part::Keyword, Pattern),
            "as" | "yield" => (Part::Keyword, Name),
            "is" => (Part::Keyword, Is),
            "call" => (Part::Keyword, Procedure),
            "where" | "with" | "by" | "delete" | "set" | "remove" | "skip" | "limit" | "unwind"
            | "distinct" | "case" | "when" | "then" | "else" | "contains" | "in" | "from"
            | "foreach" => (Part::Keyword, Operand),
            "order" | "asc" | "ascending" | "desc" | "descending" | "on" | "detach" | "union"
            | "optional" | "end" | "starts" | "ends" | "show" | "load" | "using" | "use"
            | "drop" | "headers" => (Part::Keyword, Clause),
            _ if self.callable(word, end, next == Procedure, depth) => return Clause,
            "count" | "collect" | "exists" if self.byte(self.space(end)) == Some(b'{') => {
                (Part::Keyword, Subquery)
            }
            "all" => (Part::Keyword, Clause),
            _ if next != Operand && words::contextual(word) => (Part::Keyword, Clause),
            _ => (Part::Variable, Clause),
        };
        self.emit(part, end);
        after
    }

    // Only probe a qualified path at its first component. On a failed
    // probe, each following component is consumed as a property.
    fn callable(&mut self, word: &str, first_end: usize, procedure: bool, depth: u8) -> bool {
        let mut last = self.at;
        let mut end = first_end;
        let mut tail = self.space(end);
        while self.byte(tail) == Some(b'.') {
            let name = self.space(tail + 1);
            if !self.name_start(name) {
                break;
            }
            last = name;
            end = self.name_end(last);
            tail = self.space(end);
        }
        let arguments = self.byte(tail) == Some(b'(');
        if !arguments && !procedure {
            return false;
        }
        // The TextMate callable scope includes the opening parenthesis.
        // Zed highlights the bare list predicate and namespace components separately.
        let until = if arguments { tail + 1 } else { end };
        self.sink.token(Part::Callable, self.at..until);
        if !procedure && self.at == last && word == "all" {
            self.sink.token(Part::Predicate, self.at..end);
        }
        while self.at < last {
            self.emit(Part::Namespace, self.name_end(self.at));
            self.at = self.space(self.at);
            self.emit(Part::NamespaceDot, self.at + 1);
            self.at = self.space(self.at);
        }
        self.at = end;
        if arguments {
            self.at = tail;
            self.group(Group::Parens, depth);
        }
        true
    }

    // Clauses introduce nodes directly. In predicates and comprehensions
    // an isolated '(x)' could be arithmetic, so require a following edge.
    fn node_start(&self, next: Next) -> bool {
        let name = self.space(self.at + 1);
        if next == Next::Pattern && self.byte(name) != Some(b'(') {
            return true;
        }
        let at = if self.name_start(name) {
            self.space(self.name_end(name))
        } else {
            name
        };
        match self.byte(at) {
            Some(b':') => self.byte(at + 1) != Some(b':'),
            Some(b'{' | b'$') => at != name,
            Some(b')') => self.edge_start(self.space(at + 1)),
            _ => false,
        }
    }

    // Cypher permits several Unicode shapes of the three ASCII arrow
    // components. Keep the original bytes for both editor projections.
    fn arrow(&self, at: usize, ascii: u8) -> Option<usize> {
        let b = self.byte(at)?;
        if b.is_ascii() {
            return (b == ascii).then_some(at + 1);
        }
        let ch = self.source[at..].chars().next()?;
        let shape = match ch {
            '\u{27e8}' | '\u{3008}' | '\u{fe64}' | '\u{ff1c}' => b'<',
            '\u{27e9}' | '\u{3009}' | '\u{fe65}' | '\u{ff1e}' => b'>',
            '\u{00ad}'
            | '\u{2010}'..='\u{2015}'
            | '\u{2212}'
            | '\u{fe58}'
            | '\u{fe63}'
            | '\u{ff0d}' => b'-',
            _ => return None,
        };
        (shape == ascii).then_some(at + ch.len_utf8())
    }

    fn edge_start(&self, at: usize) -> bool {
        let dash = self.arrow(at, b'<').map_or(at, |end| self.space(end));
        self.arrow(dash, b'-').is_some_and(|end| {
            let next = self.space(end);
            self.byte(next) == Some(b'[') || self.arrow(next, b'-').is_some()
        })
    }

    fn relationship(&mut self, depth: u8) {
        self.sink.open(Part::Pattern, self.at);
        if let Some(end) = self.arrow(self.at, b'<') {
            self.emit(Part::Operator, end);
            self.at = self.space(self.at);
        }
        self.emit(
            Part::Operator,
            self.arrow(self.at, b'-').expect("checked by edge_start"),
        );
        self.at = self.space(self.at);
        if self.byte(self.at) == Some(b'[') {
            self.group(Group::Relationship, depth);
        }
        let tail = self.space(self.at);
        if let Some(end) = self.arrow(tail, b'-') {
            self.at = tail;
            self.emit(Part::Operator, end);
            let head = self.space(self.at);
            if let Some(end) = self.arrow(head, b'>') {
                self.at = head;
                self.emit(Part::Operator, end);
            }
        }
        self.sink.close(self.at);
    }

    fn string(&mut self, quote: u8) {
        self.sink.open(Part::String(quote), self.at);
        self.at += 1;
        while let Some(i) = memchr2(quote, b'\\', self.rest()) {
            self.at += i;
            if self.rest()[0] == quote {
                self.at += 1;
                self.sink.close(self.at);
                return;
            }
            let end = if self.rest().starts_with(b"\\U") {
                let len = self.rest()[2..]
                    .iter()
                    .take(8)
                    .take_while(|b| b.is_ascii_hexdigit())
                    .count();
                self.at + 2 + len
            } else {
                code::escaped_end(self.source, self.at)
            };
            self.emit(Part::Escape, end);
        }
        self.at = self.source.len();
        self.sink.close(self.at);
    }

    fn operator(&mut self) {
        let len = match self.rest().get(..2) {
            Some(b".." | b"::" | b"<>" | b"<=" | b">=" | b"!=" | b"=~" | b"+=" | b"||") => 2,
            _ if b"=&|:/$!<>-%+^?*~@".contains(&self.rest()[0]) => 1,
            _ => {
                self.at = ascii::next_char(self.source, self.at);
                return;
            }
        };
        self.emit(Part::Operator, self.at + len);
    }
}
