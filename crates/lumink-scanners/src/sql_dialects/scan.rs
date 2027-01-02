use super::{Op, Part, Quote, SqlDialect, words};
use crate::projection::Sink;
use crate::{ascii, code};

/// Track the immediate position, not a schema or a whole SQL expression.
/// Quoted identifiers use the same expectation as ordinary names.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Next {
    #[default]
    Other,
    Statement,
    Value,
    AfterValue,
    Path,
    RegexCall,
    RegexPattern,
    Relation,
    Table,
    Alias,
    Identifier,
    Window,
    Conflict,
    Duplicate,
    DuplicateKey,
    Member,
    AfterRelation,
    RelationAlias,
    AfterAlias,
    AliasColumn,
    Using,
    Collection,
    Language,
    QualifiedTable,
    TypeDefinition,
    AfterTypeName,
    Type,
    Body,
}

impl Next {
    pub(super) fn after_name(self, dot: bool) -> Self {
        match self {
            Self::Table | Self::QualifiedTable | Self::Relation if dot => Self::QualifiedTable,
            Self::Relation | Self::QualifiedTable => Self::AfterRelation,
            Self::AfterRelation | Self::RelationAlias => Self::AfterAlias,
            Self::TypeDefinition => Self::AfterTypeName,
            Self::AliasColumn => Self::AliasColumn,
            _ => Self::AfterValue,
        }
    }
}

// Bare names in PL/SQL are local except within an embedded SQL statement.
// SELECT INTO switches back to local targets until FROM.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Oracle {
    #[default]
    Script,
    Block,
    Select,
    Dml,
}

pub(super) struct Scanner<'s, 'out, S> {
    pub(super) lang: SqlDialect,
    pub(super) source: &'s str,
    pub(super) bytes: &'s [u8],
    pub(super) at: usize,
    pub(super) sink: &'out mut S,
    pub(super) next: Next,
    pub(super) routine: bool,
    pub(super) oracle: Oracle,
    pub(super) delimiter: &'s str,
    pub(super) in_body: bool,
    pub(super) casts: usize,
    collections: usize,
    depth: usize,
    group: Option<(usize, Next)>,
    parents: Vec<(usize, Next)>,
}

pub(super) fn scan(lang: SqlDialect, source: &str, sink: &mut impl Sink<Part>) {
    Scanner::new(lang, source, sink).run();
}

impl<'s, 'out, S: Sink<Part>> Scanner<'s, 'out, S> {
    pub(super) fn new(lang: SqlDialect, source: &'s str, sink: &'out mut S) -> Self {
        Self {
            lang,
            source,
            bytes: source.as_bytes(),
            at: 0,
            sink,
            next: Next::Statement,
            routine: false,
            oracle: Oracle::Script,
            delimiter: "",
            in_body: false,
            casts: 0,
            collections: 0,
            depth: 0,
            group: None,
            parents: Vec::new(),
        }
    }
}

pub(super) fn name_start(source: &str, at: usize) -> bool {
    match source.as_bytes().get(at) {
        Some(b'a'..=b'z' | b'A'..=b'Z' | b'_') => true,
        Some(b) if !b.is_ascii() => source[at..].starts_with(unicode_ident::is_xid_start),
        _ => false,
    }
}

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    #[inline]
    pub(super) fn take(&mut self, part: Part, end: usize) {
        self.sink.token(part, self.at..end);
        self.at = end;
    }

    pub(super) fn run(&mut self) {
        while self.at < self.bytes.len() {
            let before = self.at;
            self.step();
            debug_assert!(self.at > before);
        }
    }

    fn step(&mut self) {
        use SqlDialect::*;
        let at = self.at;
        let tail = &self.bytes[at..];
        let lang = self.lang;
        if !self.delimiter.is_empty() && tail.starts_with(self.delimiter.as_bytes()) {
            self.take(Part::Delimiter(b';'), at + self.delimiter.len());
            self.reset();
            return;
        }
        match tail {
            [b' ' | b'\t', ..] => {
                let end = at + ascii::skip_spaces(tail);
                if S::SCOPES && self.line_start() && self.bytes[end..].starts_with(b"--") {
                    self.sink.token(Part::LeadingSpace, at..end);
                }
                self.at = end;
            }
            [b'\r' | b'\n' | 0x0c, ..] => self.at += 1,
            [b'-', b'-', ..] if lang != MySql || tail.get(2).is_none_or(|b| *b <= b' ') => {
                self.line_comment(2);
            }
            [b'#', ..] if matches!(lang, MySql | BigQuery) => self.line_comment(1),
            [b'/', b'/', ..] if matches!(lang, Cql | Snowflake) => self.line_comment(2),
            [b'/', b'*', ..] => self.block_comment(),
            [b'/', rest @ ..]
                if lang == PlSql
                    && self.line_indent().is_some()
                    && matches!(
                        rest.get(ascii::skip_spaces(rest)),
                        None | Some(b'\r' | b'\n')
                    ) =>
            {
                self.take(Part::Execute, at + 1);
                self.oracle = Oracle::Script;
                self.reset();
            }
            [b'\'', ..] => self.quote(at, Quote::Single, false),
            [b'"', ..] => self.quote(at, Quote::Double, false),
            [b'`', ..] if matches!(lang, Sql | MySql | BigQuery | Sqlite) => {
                self.quote(at, Quote::Backtick, false);
            }
            [b'[', ..] if matches!(lang, Sql | TSql | Sqlite) => {
                self.quote(at, Quote::Bracket, false);
            }
            [b'$', ..] if self.dollar() => (),
            [b'@' | b'?' | b':' | b'&' | b'#', ..] if self.binding() => (),
            [b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F', ..] if lang == Cql && uuid(tail) => {
                self.take(Part::Number, at + 36);
                self.next = Next::Other;
            }
            [b'0'..=b'9', ..] | [b'.', b'0'..=b'9', ..] => {
                let end = code::number_end(self.bytes, at, false);
                self.sink.token(Part::NumericLiteral, at..end);
                self.take(Part::Number, end);
                self.next = Next::Other;
            }
            [b'(', b')', ..] => {
                self.sink.token(Part::EmptyParens, at..at + 2);
                self.take(Part::Paren(true), at + 1);
                self.take(Part::Paren(false), at + 2);
                self.next = if self.next == Next::Relation {
                    Next::AfterRelation
                } else {
                    Next::AfterValue
                };
            }
            [b'(' | b'[' | b'{' | b')' | b']' | b'}', ..] => {
                self.next = match tail[0] {
                    b'(' | b'[' | b'{' => self.open_paren(),
                    _ => self.close_paren(),
                };
                self.take(Part::Bracket(tail[0]), at + 1);
            }
            [b'<', ..] if self.next == Next::Collection => {
                self.take(Part::Bracket(b'<'), at + 1);
                self.collections += 1;
                self.next = Next::Type;
            }
            [b'>', ..] if self.collections > 0 => {
                self.take(Part::Bracket(b'>'), at + 1);
                self.collections -= 1;
                self.next = Next::Other;
            }
            [b';' | b'.' | b',', ..] => {
                match tail[0] {
                    b';' => self.reset(),
                    b',' if self.collections > 0 => self.next = Next::Type,
                    b',' if S::SCOPES && self.group == Some((self.depth, Next::RegexCall)) => {
                        self.group = self.parents.pop();
                        self.next = Next::RegexPattern;
                    }
                    b',' if self.next == Next::AliasColumn => (),
                    b',' => self.next = Next::Value,
                    b'.' if self.next == Next::AfterTypeName => self.next = Next::TypeDefinition,
                    _ if self.next != Next::QualifiedTable => self.next = Next::Member,
                    _ => (),
                }
                self.take(Part::Delimiter(tail[0]), at + 1);
            }
            [b'a'..=b'z' | b'A'..=b'Z' | b'_', ..] => self.name(),
            [0x80..=0xff, ..] if name_start(self.source, at) => self.name(),
            _ => self.operator(),
        }
    }

    // Track only groups whose closing delimiter or first comma affects a
    // later token. Ordinary parentheses and array literals only change depth.
    fn open_paren(&mut self) -> Next {
        self.depth += 1;
        if matches!(
            (S::SCOPES, self.next),
            (true, Next::RegexCall) | (false, Next::Relation)
        ) && let Some(parent) = self.group.replace((self.depth, self.next))
        {
            self.parents.push(parent);
        }
        match self.next {
            Next::AfterAlias => Next::AliasColumn,
            Next::Window => Next::Other,
            _ => Next::Value,
        }
    }

    fn close_paren(&mut self) -> Next {
        let mut next = Next::AfterValue;
        if let Some((depth, context)) = self.group
            && depth == self.depth
        {
            self.group = self.parents.pop();
            if context == Next::Relation {
                next = Next::AfterRelation;
            }
        }
        self.depth = self.depth.saturating_sub(1);
        next
    }

    pub(super) fn line_start(&self) -> bool {
        self.at == 0 || matches!(self.bytes[self.at - 1], b'\n' | b'\r')
    }

    pub(super) fn line_indent(&self) -> Option<usize> {
        let before = self.source[..self.at].trim_end_matches([' ', '\t']);
        matches!(before.as_bytes().last(), None | Some(b'\r' | b'\n')).then_some(before.len())
    }

    pub(super) fn reset(&mut self) {
        if matches!(self.oracle, Oracle::Select | Oracle::Dml) {
            self.oracle = Oracle::Block;
        }
        self.next = Next::Statement;
        self.depth = 0;
        self.group = None;
        self.parents.clear();
        self.routine = false;
        self.casts = 0;
        self.collections = 0;
    }

    fn line_comment(&mut self, len: usize) {
        let start = self.at;
        self.take(
            Part::LineComment(self.bytes[start]),
            start + ascii::line_end(&self.bytes[start..]),
        );
        self.sink.token(Part::CommentMark, start..start + len);
    }

    // Only the outer block is a Zed comment. Cap TextMate layers even
    // when adversarial input contains thousands of unmatched openers.
    fn block_comment(&mut self) {
        use SqlDialect::*;
        const LIMIT: usize = 32;
        let nested = matches!(self.lang, Sql | PostgreSql | TSql | DuckDb);
        let mut depth = 1;
        self.sink.open(Part::BlockComment, self.at);
        self.take(Part::CommentMark, self.at + 2);
        while let Some(offset) = memchr::memchr2(b'/', b'*', &self.bytes[self.at..]) {
            self.at += offset;
            match self.bytes.get(self.at..self.at + 2) {
                Some(b"/*") if nested => {
                    depth += 1;
                    if depth <= LIMIT {
                        self.sink.open(Part::NestedComment, self.at);
                        self.take(Part::CommentMark, self.at + 2);
                    } else {
                        self.at += 2;
                    }
                }
                Some(b"*/") => {
                    if depth <= LIMIT {
                        self.take(Part::CommentMark, self.at + 2);
                        self.sink.close(self.at);
                    } else {
                        self.at += 2;
                    }
                    depth -= 1;
                    if depth == 0 {
                        return;
                    }
                }
                _ => self.at += 1,
            }
        }
        self.at = self.bytes.len();
        for _ in 0..depth.min(LIMIT) {
            self.sink.close(self.at);
        }
    }

    fn binding(&mut self) -> bool {
        use SqlDialect::*;
        let start = self.at;
        let tail = &self.bytes[start..];
        let mut end = start + 1;
        let lang = self.lang;
        let mut part = Part::Parameter;
        match tail[0] {
            b'?' if matches!(
                lang,
                Sql | MySql | Sqlite | DuckDb | BigQuery | Cql | Snowflake
            ) =>
            {
                if matches!(lang, Sqlite | Sql) {
                    end = code::digits(self.bytes, end, 10);
                }
                self.take(part, end);
                self.next = Next::AfterValue;
                return true;
            }
            b':' if lang == Snowflake
                && self.next == Next::AfterValue
                && !matches!(tail.get(1), Some(b':' | b'=')) =>
            {
                self.take(Part::Delimiter(b':'), end);
                self.next = Next::Path;
                return true;
            }
            b':' if matches!(lang, Sql | Sqlite | PlSql | Snowflake | Cql) => {
                if tail.get(1) == Some(&b':') || (lang == Cql && self.next != Next::Value) {
                    return false;
                }
            }
            b'&' if lang == PlSql => end += usize::from(tail.get(1) == Some(&b'&')),
            b'#' if lang == TSql => {
                end += usize::from(tail.get(1) == Some(&b'#'));
                part = Part::Object;
            }
            b'@' if matches!(lang, Sql | Sqlite | TSql | MySql | BigQuery | Snowflake) => {
                let system = tail.get(1) == Some(&b'@') && lang != Sqlite;
                end += usize::from(system);
                if system || lang == MySql {
                    part = Part::SessionVariable;
                } else if lang == Snowflake {
                    part = Part::Object;
                }
            }
            _ => return false,
        }
        let last = code::ident_end(self.source, end, b"$");
        if last == end {
            return false;
        }
        if lang == PlSql || (matches!(part, Part::SessionVariable) && lang != MySql) {
            let mut buf = [0; words::MAX_WORD];
            let key = words::fold(&self.source[start..last], &mut buf);
            if matches!(key, ":new" | ":old") {
                part = Part::Trigger;
            } else if let Some(f) = words::function(lang, key) {
                part = Part::Global(f);
            }
        }
        self.take(part, last);
        self.next = Next::AfterValue;
        true
    }

    fn operator(&mut self) {
        let start = self.at;
        let tail = &self.bytes[start..];
        let (op, width) = match tail {
            [b'/', b'/', ..] if self.lang == SqlDialect::DuckDb => (Op::Math, 2),
            [b'<', b'=', b'>', ..] if self.lang == SqlDialect::MySql => (Op::Compare, 3),
            [b'#', b'>', b'>', ..] | [b'-', b'>', b'>', ..] | [b'!', b'~', b'*', ..] => {
                (Op::Other, 3)
            }
            [b'=' | b'!' | b'<' | b'>', b'=', ..] | [b'<', b'>', ..] => (Op::Compare, 2),
            [b'|', b'|', ..] => (Op::Concat, 2),
            // MySQL permits both ENGINE name and ENGINE = name.
            [b'=', ..] if self.lang == SqlDialect::MySql && self.next == Next::Identifier => {
                self.take(Part::Operator(Op::Compare), start + 1);
                return;
            }
            [b':', b':', ..] => {
                self.take(Part::Operator(Op::Other), start + 2);
                self.next = Next::Type;
                return;
            }
            [b'&', b'&', ..]
            | [b'#' | b'-' | b'@' | b'=', b'>', ..]
            | [b'<', b'@' | b'<', ..]
            | [b'>', b'>', ..]
            | [b'#', b'-', ..]
            | [b'?', b'|' | b'&', ..]
            | [b'@', b'?' | b'@', ..]
            | [b'/', b'/', ..]
            | [b'!', b'~', ..]
            | [b'~', b'*', ..]
            | [
                b':' | b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^',
                b'=',
                ..,
            ] => (Op::Other, 2),
            [b'*', ..] => (Op::Star, 1),
            [b'<' | b'>' | b'=', ..] => (Op::Compare, 1),
            [b'+' | b'-' | b'/' | b'%' | b'^', ..] => (Op::Math, 1),
            [b'~' | b'!' | b'@' | b'?' | b'&' | b'|' | b'#' | b':', ..] => (Op::Other, 1),
            _ => {
                self.at = ascii::next_char(self.source, start);
                return;
            }
        };
        self.take(Part::Operator(op), start + width);
        self.next = Next::Value;
    }
}

fn uuid(bytes: &[u8]) -> bool {
    bytes.get(8) == Some(&b'-')
        && bytes.get(..36).is_some_and(|id| {
            id.iter().enumerate().all(|(i, b)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    *b == b'-'
                } else {
                    b.is_ascii_hexdigit()
                }
            })
        })
        && !bytes.get(36).is_some_and(u8::is_ascii_hexdigit)
}
