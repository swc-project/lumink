//! Distinguish names from keywords before dispatching to the word table.
//! Lookahead is limited to the next delimiter or a fixed SQL phrase.

use super::scan::{Next, Scanner, name_start};
use super::words::{self, Word};
use super::{Ddl, Function, Keyword, Part, SqlDialect};
use crate::projection::Sink;
use crate::{ascii, code};

impl<S: Sink<Part>> Scanner<'_, '_, S> {
    pub(super) fn name(&mut self) {
        let start = self.at;
        let extra = match self.lang {
            SqlDialect::PlSql => b"$#".as_slice(),
            SqlDialect::TSql => b"$#@",
            SqlDialect::BigQuery | SqlDialect::Cql => b"",
            SqlDialect::MySql if !self.delimiter.is_empty() => b"",
            _ => b"$",
        };
        let end = code::ident_end(self.source, start, extra);
        if matches!(self.bytes.get(end), Some(b'\'' | b'"' | b'&')) && self.prefixed(end) {
            return;
        }
        let word = &self.source[start..end];
        let after = end + ascii::skip_spaces(&self.bytes[end..]);
        let dot = self.bytes.get(after) == Some(&b'.');
        let call = self.bytes.get(after) == Some(&b'(');
        let table = matches!(
            self.next,
            Next::Table | Next::QualifiedTable | Next::Relation
        );

        // A qualified path can legally contain a keyword. Preserve the
        // position through a qualifier in INSERT INTO schema.table (...).
        let mut buf = [0; words::MAX_WORD];
        let key = words::fold(word, &mut buf);
        if self.next == Next::Language {
            self.routine = matches!(key, "sql" | "plpgsql");
            self.take(Part::Word, end);
            self.next = if self.routine {
                Next::Body
            } else {
                Next::Other
            };
            return;
        }
        if dot
            || self.next == Next::Member
            || self.next == Next::Alias && !matches!(key, "select" | "with" | "materialized")
            || table
                && !(call && self.next == Next::Relation)
                && !matches!(
                    key,
                    "lateral" | "only" | "if" | "not" | "exists" | "recursive"
                )
            || self.next == Next::Value
                && !call
                && words::is_soft(key)
                && !matches!(self.bytes.get(after), Some(b'\''))
        {
            self.name_token(end, dot, call);
            return;
        }

        if self.directive(key, end) || self.definition(key, end) || self.phrase(key, end) {
            return;
        }
        let class = match (self.lang, self.next, key) {
            (SqlDialect::Cql, _, "set") if self.bytes.get(after) == Some(&b'<') => Some(Word::Type),
            (SqlDialect::Cql, Next::Using, "timestamp") => Some(Word::Keyword),
            (
                SqlDialect::Sql | SqlDialect::PostgreSql,
                Next::Using,
                "gist" | "btree" | "hash" | "spgist" | "gin" | "brin",
            ) => {
                self.take(Part::Call(None), end);
                self.next = Next::Other;
                return;
            }
            _ => words::classify(self.lang, key),
        };
        if call && self.next != Next::Type {
            let function = match class {
                Some(Word::Function(f)) => Some(f),
                Some(_) => words::function(self.lang, key),
                None => None,
            };
            if function.is_some() || class.is_none() || matches!(key, "cast" | "array") {
                if matches!(key, "cast" | "try_cast" | "safe_cast") {
                    self.casts += 1;
                }
                self.call(end, function);
                return;
            }
        }
        match class {
            Some(Word::Constant) => {
                self.take(
                    if key == "null" {
                        Part::Null
                    } else {
                        Part::Boolean
                    },
                    end,
                );
            }
            Some(Word::Variable) => self.take(Part::Variable, end),
            Some(Word::Type)
                if matches!(self.lang, SqlDialect::Cql | SqlDialect::BigQuery)
                    && matches!(
                        key,
                        "list" | "array" | "struct" | "map" | "frozen" | "tuple" | "set" | "vector"
                    ) =>
            {
                self.take(Part::Builtin, end);
                self.next = Next::Collection;
                return;
            }
            Some(Word::Type) => self.take(Part::Builtin, end),
            Some(kind @ (Word::Keyword | Word::Operator | Word::Control)) => {
                self.keyword(key, end, kind, table);
                return;
            }
            _ => {
                self.name_token(end, dot, call);
                return;
            }
        }
        self.next = Next::Other;
    }

    fn keyword(&mut self, key: &str, end: usize, kind: Word, table: bool) {
        if self.lang == SqlDialect::BigQuery && key == "from" && self.backtick_source(end) {
            return;
        }
        let category = category(key, kind);
        self.sink.token(Part::Keyword(category), self.at..end);
        self.take(
            if kind == Word::Operator {
                Part::WordOperator
            } else {
                Part::Word
            },
            end,
        );
        self.next = match key {
            "function" | "procedure" => {
                self.routine = true;
                Next::Table
            }
            "from" | "join" | "lateral" | "only" => Next::Relation,
            "into" | "table" | "references" | "update" | "view" | "schema" | "database"
            | "keyspace" | "use" | "index" | "with" | "recursive" => Next::Table,
            "if" | "not" | "exists" if table => Next::Table,
            "using" => Next::Using,
            "language" if self.routine || self.next == Next::Body => Next::Language,
            "as" if self.casts != 0 => {
                self.casts -= 1;
                Next::Type
            }
            "as" if self.routine => Next::Body,
            "as" => Next::Alias,
            "do" => Next::Body,
            "returns" => Next::Type,
            "select" | "set" | "where" | "having" | "on" | "and" | "or" | "by" | "when"
            | "then" | "else" | "return" | "distinct" | "values" | "in" => Next::Value,
            _ => Next::Other,
        };
    }

    // The BigQuery grammar groups FROM and the whole backtick path.
    // The Zed identifier keeps both delimiters; the inner TextMate name
    // excludes them. Escaped paths fall back to the regular quote scanner.
    fn backtick_source(&mut self, end: usize) -> bool {
        let open = end + ascii::skip_spaces(&self.bytes[end..]);
        if self.bytes.get(open) != Some(&b'`') {
            return false;
        }
        let name = open + 1;
        let Some(len) = memchr::memchr2(b'`', b'\\', &self.bytes[name..]) else {
            return false;
        };
        let close = name + len;
        if self.bytes[close] != b'`' {
            return false;
        }
        self.sink.token(Part::From, self.at..close + 1);
        self.sink.token(Part::Keyword(Keyword::Dml), self.at..end);
        self.take(Part::Word, end);
        self.sink.token(Part::Identifier, open..close + 1);
        self.sink.token(Part::Object, open..close + 1);
        self.sink.token(Part::TablePath, name..close);
        self.at = close + 1;
        self.next = Next::AfterRelation;
        true
    }

    fn call(&mut self, end: usize, function: Option<Function>) {
        let range = self.at..end;
        if self.lang != SqlDialect::Cql {
            self.sink.token(Part::Identifier, range.clone());
            self.sink.token(Part::Object, range);
        }
        self.take(Part::Call(function), end);
        self.next = Next::Other;
    }

    pub(super) fn name_role(&self, dot: bool, call: bool) -> Option<Part> {
        if dot {
            return Some(Part::Object);
        }
        match self.next {
            Next::Alias => None,
            Next::Table | Next::QualifiedTable | Next::Type => Some(Part::Object),
            _ if call => Some(Part::Call(None)),
            Next::Relation | Next::AfterRelation => Some(Part::Object),
            _ => Some(Part::Field),
        }
    }

    fn name_token(&mut self, end: usize, dot: bool, call: bool) {
        let role = self.name_role(dot, call);
        if matches!(role, Some(Part::Call(_))) {
            self.call(end, None);
            return;
        }
        let range = self.at..end;
        self.take(Part::Identifier, end);
        if let Some(part) = role {
            self.sink.token(part, range.clone());
        }
        if dot {
            self.sink.token(Part::Qualifier, range);
        } else if matches!(self.next, Next::Member | Next::QualifiedTable) {
            self.sink.token(Part::Qualified, range);
        }
        self.next = if dot
            && matches!(
                self.next,
                Next::Table | Next::QualifiedTable | Next::Relation
            ) {
            Next::QualifiedTable
        } else if self.next == Next::Relation {
            Next::AfterRelation
        } else {
            Next::Other
        };
    }

    fn directive(&mut self, key: &str, end: usize) -> bool {
        use SqlDialect::*;
        if !matches!(key, "go" | "rem" | "prompt" | "delimiter") {
            return false;
        }
        // A client directive must be the first word on the line. Check
        // before looking ahead so repeated names do not rescan the line.
        if !matches!(
            self.source[..self.at]
                .trim_end_matches([' ', '\t'])
                .as_bytes()
                .last(),
            None | Some(b'\r' | b'\n')
        ) {
            return false;
        }
        let line_end = end + ascii::line_end(&self.bytes[end..]);
        let value = self.source[end..line_end].trim();
        match (self.lang, key) {
            (TSql, "go")
                if value.is_empty() || value.starts_with("--") || value.parse::<u32>().is_ok() =>
            {
                self.sink
                    .token(Part::Keyword(Keyword::Control), self.at..end);
                self.take(Part::Word, end);
            }
            (PlSql, "rem" | "prompt") => {
                self.take(
                    Part::LineComment(if key == "rem" { b'r' } else { b'p' }),
                    line_end,
                );
            }
            (MySql, "delimiter") if !value.is_empty() => {
                // The mysql client limits delimiters to a short byte sequence.
                // Keep prefix checks bounded, including for malformed directives.
                if let Some(stop) = value
                    .split_ascii_whitespace()
                    .next()
                    .filter(|s| s.len() <= 15)
                {
                    self.delimiter = if stop == ";" { "" } else { stop };
                }
                self.sink
                    .token(Part::Keyword(Keyword::Control), self.at..end);
                self.take(Part::Word, end);
                self.at += ascii::skip_spaces(&self.bytes[end..]);
                self.take(Part::Delimiter(b';'), line_end);
            }
            _ => return false,
        }
        self.reset();
        true
    }

    // Match a short fixed phrase one word at a time. The returned end is
    // used by VS Code as a single scope including internal whitespace.
    fn following(&self, mut at: usize, words: &str) -> Option<usize> {
        for word in words.split_ascii_whitespace() {
            let spaces = ascii::skip_spaces(&self.bytes[at..]);
            if spaces == 0 {
                return None;
            }
            at += spaces;
            if !self
                .bytes
                .get(at..at + word.len())?
                .eq_ignore_ascii_case(word.as_bytes())
            {
                return None;
            }
            at += word.len();
        }
        let name_continues = self
            .bytes
            .get(at)
            .is_some_and(|b| b.is_ascii_digit() || *b == b'$')
            || name_start(self.source, at);
        (!name_continues).then_some(at)
    }

    fn phrase(&mut self, key: &str, end: usize) -> bool {
        use Keyword::*;
        let (tail, role, next) = match key {
            "group" | "order" => ("by", Dml, Next::Value),
            "select" if self.following(end, "all").is_some() => ("all", Dml, Next::Value),
            "select" => ("distinct", Dml, Next::Value),
            "insert"
                if self.lang == SqlDialect::MySql && self.following(end, "ignore").is_some() =>
            {
                ("ignore into", Dml, Next::Table)
            }
            "insert" => ("into", Dml, Next::Table),
            "union" => ("all", Dml, Next::Other),
            "left" | "right" | "full" if self.following(end, "outer").is_some() => {
                ("outer join", Join, Next::Relation)
            }
            "inner" | "left" | "right" | "cross" | "full" | "natural" => {
                ("join", Join, Next::Relation)
            }
            "primary" | "foreign" => ("key", Modifier, Next::Other),
            "not" => ("null", Nullability, Next::Other),
            "is" => ("not null", Nullability, Next::Other),
            "start" => ("transaction", Transaction, Next::Other),
            "begin" | "commit" | "rollback" => ("work", Transaction, Next::Other),
            _ => return false,
        };
        let Some(stop) = self.following(end, tail) else {
            return false;
        };
        self.sink.token(Part::Keyword(role), self.at..stop);
        self.words(stop);
        self.next = next;
        true
    }

    // A phrase has separate Zed captures for its words. The enclosing
    // TextMate scope already covers the whole phrase.
    fn words(&mut self, stop: usize) {
        while self.at < stop {
            self.at += ascii::skip_spaces(&self.bytes[self.at..stop]);
            let end = self.at + ascii::word_len(&self.bytes[self.at..stop]);
            let mut buf = [0; words::MAX_WORD];
            let key = words::fold(&self.source[self.at..end], &mut buf);
            let part = if key == "null" {
                Part::NullWord
            } else if words::classify(self.lang, key) == Some(Word::Operator) {
                Part::WordOperator
            } else {
                Part::Word
            };
            self.take(part, end);
        }
    }

    fn definition(&mut self, key: &str, end: usize) -> bool {
        let ddl = match key {
            "create" => Ddl::Create,
            "alter" => Ddl::Alter,
            "drop" => Ddl::Drop,
            _ => return false,
        };
        let command = if ddl == Ddl::Create {
            self.following(end, "or replace").unwrap_or(end)
        } else {
            end
        };
        let start = command + ascii::skip_spaces(&self.bytes[command..]);
        let mut item = start;
        for modifier in ["temporary", "temp", "unique", "materialized", "unlogged"] {
            if let Some(stop) = self.following(command, modifier) {
                item = stop + ascii::skip_spaces(&self.bytes[stop..]);
                break;
            }
        }
        let kind_end = item + ascii::word_len(&self.bytes[item..]);
        let mut buf = [0; 16];
        let kind = ascii::lowercase(&self.source[item..kind_end], &mut buf).unwrap_or("");
        if !matches!(
            kind,
            "table"
                | "function"
                | "procedure"
                | "index"
                | "view"
                | "trigger"
                | "schema"
                | "sequence"
                | "user"
                | "type"
                | "database"
                | "domain"
                | "extension"
                | "aggregate"
                | "package"
                | "keyspace"
                | "macro"
        ) {
            return false;
        }
        let name = kind_end + ascii::skip_spaces(&self.bytes[kind_end..]);
        self.routine = matches!(kind, "function" | "procedure");
        self.sink.open_scope(Part::Statement(ddl), self.at);
        self.sink.token(Part::Command, self.at..command);
        self.words(command);
        self.at = start;
        self.sink
            .token(Part::Keyword(Keyword::Other), start..kind_end);
        self.words(kind_end);
        self.next = Next::Table;
        if ddl == Ddl::Create
            && name_start(self.source, name)
            && self.following(kind_end, "if").is_none()
        {
            self.at = name;
            let end = code::ident_end(self.source, name, b"$");
            self.sink.token(Part::Definition, name..end);
            self.name_token(end, false, false);
        }
        self.sink.close_scope(self.at);
        true
    }
}

fn category(key: &str, kind: Word) -> Keyword {
    match key {
        "select" | "update" | "delete" | "from" | "set" | "where" | "or" | "like" | "and"
        | "union" | "having" | "limit" | "straight_join" => Keyword::Dml,
        "join" => Keyword::Join,
        "values" => Keyword::Values,
        "on" | "off" => Keyword::Nullability,
        "begin" | "commit" | "rollback" => Keyword::Transaction,
        "grant" | "revoke" => Keyword::Authorization,
        "in" => Keyword::Membership,
        "as" => Keyword::Alias,
        "asc" | "desc" => Keyword::Order,
        "references" | "nocheck" | "check" | "constraint" | "collate" | "default" => {
            Keyword::Modifier
        }
        _ if kind == Word::Control => Keyword::Control,
        _ => Keyword::Other,
    }
}
