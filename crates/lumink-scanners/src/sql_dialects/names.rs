//! Distinguish names from keywords before dispatching to the word table.
//! Lookahead is limited to the next delimiter or a fixed SQL phrase.

use super::scan::{Next, Oracle, Scanner, name_start};
use super::words::{self, Word};
use super::{Ddl, Keyword, Part, SqlDialect};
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
        if self.next == Next::Path {
            self.name_token(end, false, false);
            return;
        }
        let word = &self.source[start..end];
        let after = end + ascii::skip_spaces(&self.bytes[end..]);
        if matches!(self.lang, SqlDialect::Snowflake | SqlDialect::PlSql)
            && self.next == Next::Value
            && self.bytes[after..].starts_with(b"=>")
        {
            self.take(Part::Identifier, end);
            self.next = Next::Other;
            return;
        }
        let dot = self.bytes.get(after) == Some(&b'.');
        let call = self.bytes.get(after) == Some(&b'(');
        let table = matches!(
            self.next,
            Next::Table | Next::QualifiedTable | Next::Relation
        );

        // A qualified path can legally contain a keyword. Preserve the
        // position through a qualifier in INSERT INTO schema.table (...).
        let package = dot && self.lang == SqlDialect::PlSql && !table;
        let identifier = matches!(
            self.next,
            Next::Member
                | Next::TypeDefinition
                | Next::Identifier
                | Next::Window
                | Next::RelationAlias
                | Next::AliasColumn
        );
        if !package && self.next != Next::Language && (dot || identifier) {
            self.name_token(end, dot, call);
            return;
        }
        let mut buf = [0; words::MAX_WORD];
        let key = words::fold(word, &mut buf);
        if package && words::oracle_package(key) && self.package_member(end, after) {
            return;
        }
        if self.next == Next::Language {
            self.routine = matches!(key, "sql" | "plpgsql");
            let part = if key == "sql" {
                Part::Variable
            } else {
                Part::Identifier
            };
            self.take(part, end);
            self.next = if self.routine {
                Next::Body
            } else {
                Next::Other
            };
            return;
        }
        if dot
            || self.next == Next::Alias && !matches!(key, "select" | "with" | "materialized")
            || table
                && !(self.lang == SqlDialect::Sqlite && matches!(key, "or" | "into"))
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

        if self.lang == SqlDialect::PlSql {
            self.oracle = match key {
                "declare" | "begin" | "function" | "procedure" => Oracle::Block,
                "create" | "alter" | "drop" => Oracle::Script,
                _ if self.oracle == Oracle::Script => Oracle::Script,
                "select" => Oracle::Select,
                "into" if self.oracle == Oracle::Select => Oracle::Block,
                "from" | "with" | "insert" | "update" | "delete" | "merge" => Oracle::Dml,
                _ => self.oracle,
            };
        }
        if self.command_or_phrase(key, end) {
            return;
        }
        let class = match (self.lang, self.next, key) {
            (SqlDialect::Sqlite, Next::Table, "or") => Some(Word::Keyword),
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
        if call && !matches!(self.next, Next::Type | Next::AfterRelation) {
            // Zed only needs the function table to disambiguate words
            // such as LEFT that also introduce a clause.
            let function = if S::SCOPES || class.is_some() {
                words::function(self.lang, key)
            } else {
                None
            };
            if function.is_some() || class.is_none() || matches!(key, "cast" | "array") {
                if matches!(key, "cast" | "try_cast" | "safe_cast") {
                    self.casts += 1;
                }
                self.call(end, Part::Call(function));
                if S::SCOPES
                    && self.lang == SqlDialect::BigQuery
                    && key.starts_with("regexp_")
                    && function.is_some()
                {
                    self.next = Next::RegexCall;
                }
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
            None => {
                self.name_token(end, dot, call);
                return;
            }
        }
        self.next = Next::AfterValue;
    }

    fn keyword(&mut self, key: &str, end: usize, kind: Word, table: bool) {
        let part = if S::SCOPES {
            let category = match (self.lang, key) {
                (SqlDialect::BigQuery, "from") if self.bigquery_source(end) => return,
                (
                    SqlDialect::BigQuery,
                    "with" | "is" | "group" | "order" | "by" | "all" | "distinct" | "between"
                    | "in" | "rollup" | "window" | "except" | "replace",
                ) => Keyword::Dml,
                (SqlDialect::BigQuery, "offset" | "ordinal" | "safe_offset" | "safe_ordinal")
                    if self.bytes.get(end + ascii::skip_spaces(&self.bytes[end..]))
                        == Some(&b'(') =>
                {
                    Keyword::ArrayIndex
                }
                (SqlDialect::PlSql, "end" | "then") => Keyword::Other,
                _ => category(key, kind),
            };
            Part::Keyword(category)
        } else if kind == Word::Operator {
            Part::WordOperator
        } else {
            Part::Word
        };
        self.take(part, end);
        self.next = match key {
            "function" | "procedure" => {
                self.routine = true;
                Next::Table
            }
            "from" | "join" | "lateral" | "only" => Next::Relation,
            "with" if self.lang == SqlDialect::Cql => Next::Other,
            "over" => Next::Window,
            "collate" => Next::Identifier,
            "engine" if self.lang == SqlDialect::MySql => Next::Identifier,
            "in" | "out" | "inout" if self.lang == SqlDialect::MySql && self.routine => {
                Next::Identifier
            }
            "duplicate" if self.lang == SqlDialect::MySql => Next::Duplicate,
            "key" if self.next == Next::Duplicate => Next::DuplicateKey,
            "update" if self.next == Next::DuplicateKey => Next::Value,
            "update" if self.next == Next::Body => Next::Other,
            "insert" if self.lang == SqlDialect::Sqlite => Next::Table,
            "or" if self.lang == SqlDialect::Sqlite && table => Next::Conflict,
            "rollback" | "abort" | "replace" | "fail" | "ignore" if self.next == Next::Conflict => {
                Next::Table
            }
            "table" if self.lang == SqlDialect::Snowflake && self.next == Next::Relation => {
                Next::Relation
            }
            "end" if self.oracle == Oracle::Block => Next::Type,
            "into" if self.oracle == Oracle::Block => Next::Value,
            "into" | "table" | "references" | "update" | "view" | "schema" | "database"
            | "keyspace" | "use" | "index" | "with" | "recursive" => Next::Table,
            "if" | "not" | "exists" if table => Next::Table,
            "using" => Next::Using,
            "language" if self.routine || self.next == Next::Body => Next::Language,
            "as" if self.next == Next::AfterRelation => Next::RelationAlias,
            "as" if self.next == Next::AfterTypeName => Next::Type,
            "as" if self.casts != 0 => {
                self.casts -= 1;
                Next::Type
            }
            "as" if self.routine => Next::Body,
            "as" => Next::Alias,
            "set" if self.lang == SqlDialect::Snowflake && self.next == Next::Statement => {
                Next::Table
            }
            "do" => Next::Body,
            "returns" => Next::Type,
            "select" | "set" | "where" | "having" | "on" | "and" | "or" | "by" | "when"
            | "then" | "else" | "return" | "distinct" | "values" | "in" => Next::Value,
            _ => Next::Other,
        };
    }

    // The TextMate FROM group ends at the source name, including the name
    // of a table function. Zed handles the call and its arguments normally.
    fn bigquery_source(&mut self, end: usize) -> bool {
        let start = end + ascii::skip_spaces(&self.bytes[end..]);
        let (path, stop) = if self.bytes.get(start) == Some(&b'`') {
            let name = start + 1;
            let Some(len) = memchr::memchr2(b'`', b'\\', &self.bytes[name..]) else {
                return false;
            };
            let close = name + len;
            if self.bytes[close] != b'`' {
                return false;
            }
            (name..close, close + 1)
        } else if name_start(self.source, start) {
            let stop = code::ident_end(self.source, start, b".");
            (start..stop, stop)
        } else {
            return false;
        };
        self.sink.token(Part::From, self.at..stop);
        self.sink.token(Part::Keyword(Keyword::Dml), self.at..end);
        self.sink.token(Part::TablePath, path);
        self.at = stop;
        self.next = Next::AfterRelation;
        true
    }

    fn package_member(&mut self, end: usize, dot: usize) -> bool {
        let member = dot + 1 + ascii::skip_spaces(&self.bytes[dot + 1..]);
        if !name_start(self.source, member) {
            return false;
        }
        let stop = code::ident_end(self.source, member, b"$#");
        let after = stop + ascii::skip_spaces(&self.bytes[stop..]);
        if self.bytes.get(after) == Some(&b'.') {
            return false;
        }
        self.sink.token(Part::Package, self.at..stop);
        self.name_token(end, true, false);
        self.sink.token(Part::Delimiter(b'.'), dot..dot + 1);
        self.at = member;
        if self.bytes.get(after) == Some(&b'(') {
            self.call(stop, Part::PackageCall);
        } else {
            self.sink.token(Part::Identifier, member..stop);
            self.take(Part::PackageField, stop);
        }
        true
    }

    fn call(&mut self, end: usize, part: Part) {
        let range = self.at..end;
        if self.lang != SqlDialect::Cql {
            self.sink.token(Part::Identifier, range.clone());
            self.sink.token(Part::Object, range);
        }
        self.take(part, end);
        if self.next != Next::Relation {
            self.next = Next::Other;
        }
    }

    pub(super) fn name_role(&self, dot: bool, call: bool) -> Option<Part> {
        if dot {
            return Some(Part::Object);
        }
        match self.next {
            Next::Alias | Next::Identifier | Next::Window | Next::AliasColumn => None,
            Next::Table
            | Next::QualifiedTable
            | Next::TypeDefinition
            | Next::Type
            | Next::AfterRelation
            | Next::RelationAlias => Some(Part::Object),
            _ if call => Some(Part::Call(None)),
            Next::Relation => Some(Part::Object),
            _ if self.oracle == Oracle::Block && self.next != Next::Member => None,
            _ => Some(Part::Field),
        }
    }

    fn name_token(&mut self, end: usize, dot: bool, call: bool) {
        let role = self.name_role(dot, call);
        if matches!(role, Some(Part::Call(_))) {
            self.call(end, Part::Call(None));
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
        self.next = self.next.after_name(dot);
    }

    fn directive(&mut self, key: &str, end: usize) -> bool {
        use SqlDialect::*;
        // A client directive must be the first word on the line. Check
        // before looking ahead so repeated names do not rescan the line.
        if self.line_indent().is_none() {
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
    fn following(&self, mut at: usize, words: &[&str]) -> Option<usize> {
        for word in words {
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

    fn command_or_phrase(&mut self, key: &str, end: usize) -> bool {
        use Keyword::*;
        let (tail, role, next): (&[&str], _, _) = match key {
            "go" | "rem" | "prompt" | "delimiter" => return self.directive(key, end),
            "procedure" | "function" if self.lang == SqlDialect::PlSql => {
                return self.local_routine(end);
            }
            "create" => return self.definition(Ddl::Create, end),
            "alter" => return self.definition(Ddl::Alter, end),
            "drop" => return self.definition(Ddl::Drop, end),
            "group" | "order" | "select" | "is" | "not" if self.lang == SqlDialect::BigQuery => {
                return false;
            }
            "group" | "order" => (&["by"], Dml, Next::Value),
            "select" if self.following(end, &["all"]).is_some() => (&["all"], Dml, Next::Value),
            "select" => (&["distinct"], Dml, Next::Value),
            "insert"
                if self.lang == SqlDialect::MySql && self.following(end, &["ignore"]).is_some() =>
            {
                (&["ignore", "into"], Dml, Next::Table)
            }
            "insert" => (&["into"], Dml, Next::Table),
            "union" => (&["all"], Dml, Next::Other),
            "left" | "right" | "full" if self.following(end, &["outer"]).is_some() => {
                (&["outer", "join"], Join, Next::Relation)
            }
            "inner" | "left" | "right" | "cross" | "full" | "natural" => {
                (&["join"], Join, Next::Relation)
            }
            "primary" | "foreign" => (&["key"], Modifier, Next::Other),
            "not" => (&["null"], Nullability, Next::Other),
            "is" => (&["not", "null"], Nullability, Next::Other),
            "start" => (&["transaction"], Transaction, Next::Other),
            "end" if self.lang == SqlDialect::PlSql => {
                let Some(suffix) = ["if", "loop", "case"]
                    .into_iter()
                    .find(|word| self.following(end, &[word]).is_some())
                else {
                    return false;
                };
                (&[suffix], Control, Next::Other)
            }
            "begin" | "commit" | "rollback" => (&["work"], Transaction, Next::Other),
            _ => return false,
        };
        let Some(stop) = self.following(end, tail) else {
            return false;
        };
        if S::SCOPES {
            self.take(Part::Keyword(role), stop);
        } else {
            self.take(phrase_word(key), end);
            for &word in tail {
                self.at += ascii::skip_spaces(&self.bytes[self.at..stop]);
                self.take(phrase_word(word), self.at + word.len());
            }
        }
        self.next = next;
        true
    }

    // A phrase has separate Zed captures for its words. The enclosing
    // TextMate scope already covers the whole phrase.
    fn words(&mut self, stop: usize) {
        if S::SCOPES {
            self.at = stop;
            return;
        }
        while self.at < stop {
            self.at += ascii::skip_spaces(&self.bytes[self.at..stop]);
            let end = self.at + ascii::word_len(&self.bytes[self.at..stop]);
            let mut buf = [0; words::MAX_WORD];
            let key = words::fold(&self.source[self.at..end], &mut buf);
            self.take(phrase_word(key), end);
        }
    }

    fn definition(&mut self, ddl: Ddl, end: usize) -> bool {
        let command = if ddl == Ddl::Create {
            self.following(end, &["or", "replace"]).unwrap_or(end)
        } else {
            end
        };
        let start = command + ascii::skip_spaces(&self.bytes[command..]);
        let mut item = start;
        for modifier in ["temporary", "temp", "unique", "materialized", "unlogged"] {
            if let Some(stop) = self.following(command, &[modifier]) {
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
        if self.lang == SqlDialect::PlSql && kind == "package" && ddl == Ddl::Create {
            self.package_header(command, start, kind_end);
            return true;
        }
        let name = kind_end + ascii::skip_spaces(&self.bytes[kind_end..]);
        self.routine = matches!(kind, "function" | "procedure");
        if self.lang == SqlDialect::PlSql && self.routine && ddl == Ddl::Create {
            self.oracle = Oracle::Block;
        }
        self.sink.open_scope(Part::Statement(ddl), self.at);
        self.sink.token(Part::Command, self.at..command);
        self.words(command);
        self.at = start;
        self.sink
            .token(Part::Keyword(Keyword::Other), start..kind_end);
        self.words(kind_end);
        self.next = if ddl == Ddl::Create && kind == "type" {
            Next::TypeDefinition
        } else {
            Next::Table
        };
        if ddl == Ddl::Create
            && name_start(self.source, name)
            && self.following(kind_end, &["if"]).is_none()
        {
            self.at = name;
            let end = code::ident_end(self.source, name, b"$");
            self.sink.token(Part::Definition, name..end);
            self.name_token(end, false, false);
        }
        self.sink.close_scope(self.at);
        true
    }

    fn package_header(&mut self, command: usize, start: usize, kind_end: usize) {
        let stop = self.following(kind_end, &["body"]).unwrap_or(kind_end);
        self.sink
            .token(Part::Statement(Ddl::Create), self.at..start);
        self.sink.token(Part::Command, self.at..command);
        self.words(command);
        self.sink.open_scope(Part::PackageHeader, start);
        self.sink.token(Part::Keyword(Keyword::Other), start..stop);
        self.at = start;
        self.words(stop);
        self.next = Next::Table;
        let at = stop + ascii::skip_spaces(&self.bytes[stop..]);
        if name_start(self.source, at) {
            self.at = at;
            let first = code::ident_end(self.source, at, b"$#");
            let qualified =
                self.bytes.get(first) == Some(&b'.') && name_start(self.source, first + 1);
            let end = if qualified {
                code::ident_end(self.source, first + 1, b"$#")
            } else {
                first
            };
            self.sink.token(Part::PackageName, at..end);
            if qualified {
                self.name_token(first, true, false);
                self.take(Part::Delimiter(b'.'), first + 1);
            }
            self.name_token(end, false, false);
        }
        self.sink.close_scope(self.at);
        self.next = Next::AfterValue;
        self.oracle = Oracle::Block;
        self.routine = true;
    }

    fn local_routine(&mut self, end: usize) -> bool {
        let Some(indent) = self.line_indent() else {
            return false;
        };
        let start = end + ascii::skip_spaces(&self.bytes[end..]);
        let quoted = usize::from(self.bytes.get(start) == Some(&b'"'));
        let name = start + quoted;
        if start == end || quoted == 0 && !name_start(self.source, name) {
            return false;
        }
        let extra = if quoted == 0 {
            b"$#".as_slice()
        } else {
            b"$#-"
        };
        let stop = code::ident_end(self.source, name, extra);
        if quoted != 0 && (name == stop || self.bytes.get(stop) != Some(&b'"')) {
            return false;
        }
        self.sink.token(Part::LocalRoutine, indent..stop + quoted);
        self.sink.token(Part::Keyword(Keyword::Other), self.at..end);
        self.take(Part::Word, end);
        self.sink.token(Part::Definition, name..stop);
        self.routine = true;
        self.at = start;
        self.next = Next::Table;
        self.name_token(stop + quoted, false, false);
        true
    }
}

fn phrase_word(key: &str) -> Part {
    match key {
        "null" => Part::NullWord,
        _ if words::is_operator(key) => Part::WordOperator,
        _ => Part::Word,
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
