//! Literal delimiters stay local to the scanner. Dollar tags are borrowed
//! from the source, so their length is independent of keyword scratch space.

use super::scan::{Next, Scanner, name_start};
use super::{Part, Quote, SqlDialect};
use crate::projection::Sink;
use crate::{ascii, code, escape};
use memchr::{memchr, memchr2, memmem};

impl<'s, S: Sink<Part>> Scanner<'s, '_, S> {
    /// Word immediately before a quote. Do not interpret a suffix of an
    /// ordinary name as a string prefix.
    pub(super) fn prefixed(&mut self, end: usize) -> bool {
        use SqlDialect::*;
        let lang = self.lang;
        let word = &self.bytes[self.at..end];
        let mut start = end;
        if matches!(word, b"u" | b"U")
            && matches!(lang, Sql | PostgreSql)
            && self.bytes.get(end) == Some(&b'&')
        {
            start += 1;
        }
        let quote = match self.bytes.get(start) {
            Some(b'\'') => Quote::Single,
            Some(b'"') if lang == BigQuery || start != end => Quote::Double,
            _ => return false,
        };
        match word {
            b"q" | b"Q" | b"nq" | b"NQ" | b"Nq" | b"nQ" if lang == PlSql => {
                self.oracle_string(start)
            }
            b"n" | b"N" if matches!(lang, Sql | TSql | MySql | PlSql) => {
                self.quote(start, quote, false)
            }
            b"e" | b"E" if matches!(lang, Sql | PostgreSql | DuckDb) => {
                self.quote(start, quote, false)
            }
            b"x" | b"X" if matches!(lang, Sql | PostgreSql | Sqlite | MySql) => {
                self.quote(start, quote, false)
            }
            b"b" | b"B" if matches!(lang, Sql | PostgreSql | MySql | BigQuery) => {
                self.quote(start, quote, false)
            }
            b"u" | b"U" if start != end => self.quote(start, quote, false),
            _ if lang == BigQuery
                && [b"r".as_slice(), b"rb", b"br"]
                    .iter()
                    .any(|p| word.eq_ignore_ascii_case(p)) =>
            {
                self.quote(start, quote, true);
            }
            _ => return false,
        }
        true
    }

    pub(super) fn quote(&mut self, start: usize, quote: Quote, raw: bool) {
        use SqlDialect::*;
        let lang = self.lang;
        let byte = self.bytes[start];
        let closing = if quote == Quote::Bracket { b']' } else { byte };
        let string = matches!(quote, Quote::Single)
            || quote == Quote::Double && matches!(lang, MySql | BigQuery);
        let triple =
            lang == BigQuery && string && self.bytes.get(start..start + 3) == Some(&[byte; 3]);
        let len = if triple { 3 } else { 1 };
        let prefix = &self.bytes[self.at..start];
        let unicode = matches!(prefix, b"u&" | b"U&");
        let escaped = unicode
            || matches!(prefix, b"e" | b"E")
            || lang == BigQuery
            || string && matches!(lang, MySql | Snowflake);
        let doubled = lang != BigQuery && !(lang == Sqlite && quote == Quote::Bracket);

        let regex = S::SCOPES && raw && self.next == Next::RegexPattern;
        let quote = if regex { Quote::Regex } else { quote };
        self.sink.open(Part::Quoted(quote, !string), self.at);
        let role = if string {
            None
        } else {
            self.name_role(false, false)
        };
        if let Some(role) = role {
            self.sink.open(role, self.at);
        }
        if !regex {
            self.at = start;
        }
        self.take(Part::QuoteMark(quote, true), start + len);
        if regex {
            self.sink.open(Part::RegexBody, self.at);
        }
        while let Some(offset) = next_marker(&self.bytes[self.at..], closing, escaped) {
            self.at += offset;
            let at = self.at;
            if self.bytes[at] == b'\\' {
                let end = self.escape_end(unicode, raw);
                if !raw || regex {
                    self.sink.token(Part::Escape(quote), at..end);
                }
                self.at = end;
            } else if doubled && self.bytes.get(at + 1) == Some(&closing) {
                self.take(Part::Escape(quote), at + 2);
            } else if triple && self.bytes.get(at..at + 3) != Some(&[byte; 3]) {
                self.at += 1;
            } else {
                if regex {
                    self.sink.close(at);
                }
                self.take(Part::QuoteMark(quote, false), at + len);
                self.finish_quote(role.is_some());
                return;
            }
        }
        self.at = self.bytes.len();
        if regex {
            self.sink.close(self.at);
        }
        self.finish_quote(role.is_some());
    }

    fn escape_end(&self, unicode: bool, raw: bool) -> usize {
        let at = self.at;
        if unicode {
            return match self.bytes.get(at + 1) {
                Some(b'+') => escape::hex(self.bytes, at + 2, 6),
                Some(b'\\') => at + 2,
                _ => escape::hex(self.bytes, at + 1, 4),
            };
        }
        match self.lang {
            SqlDialect::MySql => ascii::next_char(self.source, at + 1),
            SqlDialect::BigQuery if raw => ascii::next_char(self.source, at + 1),
            SqlDialect::BigQuery if self.bytes.get(at + 1) == Some(&b'X') => {
                escape::hex(self.bytes, at + 2, 2)
            }
            _ => escape::c_style(self.source, at),
        }
    }

    fn finish_quote(&mut self, role: bool) {
        if role {
            self.sink.close(self.at);
        }
        self.sink.close(self.at);
        self.next = if role || self.next == Next::AliasColumn {
            self.next.after_name(self.bytes.get(self.at) == Some(&b'.'))
        } else {
            Next::AfterValue
        };
    }

    // Oracle allows a non-ASCII delimiter or a pair such as q'[ ... ]'.
    fn oracle_string(&mut self, start: usize) {
        let Some(delimiter) = self.source[start + 1..].chars().next() else {
            return self.quote(start, Quote::Single, false);
        };
        let end_char = match delimiter {
            '[' => ']',
            '(' => ')',
            '{' => '}',
            '<' => '>',
            other => other,
        };
        let mut closing = [0; 5];
        let len = end_char.encode_utf8(&mut closing).len();
        closing[len] = b'\'';
        let body = start + 1 + delimiter.len_utf8();
        let stop = memmem::find(&self.bytes[body..], &closing[..=len]);
        self.sink.open(Part::Quoted(Quote::Single, false), self.at);
        self.at = start;
        self.take(Part::QuoteMark(Quote::Single, true), body);
        if let Some(size) = stop {
            self.at += size;
            self.take(Part::QuoteMark(Quote::Single, false), self.at + len + 1);
        } else {
            self.at = self.bytes.len();
        }
        self.finish_quote(false);
    }

    pub(super) fn dollar(&mut self) -> bool {
        use SqlDialect::*;
        let lang = self.lang;
        let start = self.at + 1;
        let end = if matches!(lang, Sql | PostgreSql | DuckDb) && name_start(self.source, start) {
            code::ident_end(self.source, start, b"")
        } else {
            start
        };
        if matches!(lang, Sql | PostgreSql | DuckDb | Snowflake | Cql)
            && self.bytes.get(end) == Some(&b'$')
        {
            self.dollar_string(end + 1);
            return true;
        }
        let last = match lang {
            Sql | DuckDb | Snowflake | Sqlite => code::ident_end(self.source, start, b""),
            PostgreSql => code::digits(self.bytes, start, 10),
            _ => return false,
        };
        if last == start {
            return false;
        }
        self.take(Part::Parameter, last);
        self.next = Next::AfterValue;
        true
    }

    fn dollar_string(&mut self, start: usize) {
        let tag = &self.bytes[self.at..start];
        let stop = memmem::find(&self.bytes[start..], tag).map(|len| start + len);
        let end = stop.unwrap_or(self.bytes.len());
        let code = self.next == Next::Body
            && !self.in_body
            && matches!(self.lang, SqlDialect::PostgreSql | SqlDialect::Sql)
            && stop.is_none_or(|pos| self.is_sql_body(pos + tag.len()));
        let outer = if code {
            Part::Embedded
        } else {
            Part::Quoted(Quote::Dollar, false)
        };
        self.sink.open(outer, self.at);
        self.take(Part::QuoteMark(Quote::Dollar, true), start);
        if code {
            // Keep the original absolute offsets and stop the inner cursor at
            // the closing delimiter. Nested dollar strings stay ordinary data.
            self.sink.open(Part::EmbeddedSql, start);
            let mut child = Scanner::new(self.lang, &self.source[..end], &mut *self.sink);
            child.at = start;
            child.in_body = true;
            child.run();
            self.sink.close(end);
        }
        self.at = end;
        if stop.is_some() {
            self.take(Part::QuoteMark(Quote::Dollar, false), end + tag.len());
        }
        self.finish_quote(false);
    }

    fn is_sql_body(&self, end: usize) -> bool {
        let rest = self.source[end..].trim_start();
        if !rest
            .get(..8)
            .is_some_and(|s| s.eq_ignore_ascii_case("language"))
        {
            return true;
        }
        let language = rest[8..].trim_start();
        let name = &language[..ascii::word_len(language.as_bytes())];
        name.eq_ignore_ascii_case("plpgsql") || name.eq_ignore_ascii_case("sql")
    }
}

fn next_marker(bytes: &[u8], closing: u8, escaped: bool) -> Option<usize> {
    if escaped {
        memchr2(closing, b'\\', bytes)
    } else {
        memchr(closing, bytes)
    }
}
