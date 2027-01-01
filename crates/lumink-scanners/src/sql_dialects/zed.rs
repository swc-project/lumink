//! Zed SQL 1.1.8 (zed-extensions/sql, languages/sql/highlights.scm,
//! blob a77c6e33) and CQL 3.0.0 (Akzestia/zed-cql, blob c9130f46).
//! The SQL query first captures identifiers and literals, then gives
//! their syntactic roles more specific captures at the same offsets.

use super::{Kind, Part, Quote, SqlDialect};

pub(super) fn zed(lang: SqlDialect, part: Part) -> Option<Kind> {
    use Part::*;
    let cql = lang == SqlDialect::Cql;
    Some(match part {
        LineComment(_) | BlockComment => Kind::Comment,
        Quoted(Quote::Dollar, _) if cql => Kind::Embedded,
        QuoteMark(Quote::Dollar, _) if cql => Kind::SpecialString,
        Quoted(_, true) if !cql => Kind::Variable,
        Quoted(..) => Kind::String,
        Parameter => Kind::Parameter,
        SessionVariable | Global(_) | Trigger | Variable | Identifier => Kind::Variable,
        NumericLiteral if !cql => Kind::String,
        Number => Kind::Number,
        Boolean if cql => Kind::Special,
        Boolean => Kind::Boolean,
        Null | NullWord if cql => Kind::Keyword,
        Null | NullWord => Kind::Null,
        Object if !cql => Kind::Type,
        Field if !cql => Kind::Property,
        PackageField => Kind::Property,
        Call(_) if cql => Kind::Function,
        Call(_) | PackageCall => Kind::Call,
        Builtin if cql => Kind::Type,
        Builtin => Kind::Builtin,
        WordOperator if !cql => Kind::KeywordOperator,
        Word | WordOperator => Kind::Keyword,
        Operator(super::Op::Star) if cql => Kind::Special,
        Operator(_) | Execute => Kind::Operator,
        Paren(_) | Bracket(_) => Kind::Bracket,
        Delimiter(_) => Kind::Delimiter,
        From | TablePath | LeadingSpace | NestedComment | CommentMark | QuoteMark(..)
        | Escape(_) | RegexBody | Embedded | EmbeddedSql | NumericLiteral | Qualifier
        | Qualified | Object | Field | Package | Statement(_) | LocalRoutine | PackageHeader
        | PackageName | Command | Definition | Keyword(_) | EmptyParens => {
            return None;
        }
    })
}
