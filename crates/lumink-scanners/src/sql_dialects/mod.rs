//! SQL dialects share a cursor and a small amount of statement context.
//! Dialect decisions happen before consuming an ambiguous prefix. For
//! example, '#' can start a comment, a table name or a JSON path operator.

mod literals;
mod names;
mod scan;
mod vscode;
mod words;
mod zed;

use scan::scan;
use vscode::{root, vscode};
use words::Function;
use zed::zed;

crate::languages! {
    /// Explicit SQL syntax choices. The scanners do not resolve database objects,
    /// execute client directives, or infer server versions and connection options.
    enum SqlDialect {
        /// SQL files without a selected database. Accept common quoting conventions.
        sql::Sql,
        /// PostgreSQL, including dollar-quoted SQL and PL/pgSQL bodies.
        postgresql::PostgreSql,
        /// MySQL and MariaDB with the default string escape rules.
        mysql::MySql,
        /// SQLite and its named or numbered statement parameters.
        sqlite::Sqlite,
        /// Transact-SQL scripts for SQL Server.
        tsql::TSql,
        /// Oracle SQL and PL/SQL blocks.
        plsql::PlSql,
        /// BigQuery GoogleSQL.
        bigquery::BigQuery,
        /// Snowflake SQL and scripting.
        snowflake::Snowflake,
        /// DuckDB SQL.
        duckdb::DuckDb,
        /// Apache Cassandra Query Language.
        cql::Cql,
    }
}

crate::captures! {
    Variable => "variable",
    Type => "type",
    Call => "function.call",
    Property => "property",
    String => "string",
    Comment => "comment",
    Number => "number",
    Parameter => "parameter",
    Boolean => "boolean",
    Null => "constant.builtin",
    Keyword => "keyword",
    Builtin => "type.builtin",
    KeywordOperator => "keyword.operator",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Special => "variable.special",
    Embedded => "embedded",
    Function => "function",
    SpecialString => "string.special",
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    Single,
    Double,
    Backtick,
    Bracket,
    Dollar,
    Regex,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Keyword {
    Dml,
    ArrayIndex,
    Values,
    Nullability,
    Transaction,
    Authorization,
    Membership,
    Alias,
    Order,
    Modifier,
    Control,
    Join,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ddl {
    Create,
    Alter,
    Drop,
}

#[derive(Clone, Copy)]
enum Op {
    Star,
    Math,
    Compare,
    Concat,
    Other,
}

#[derive(Clone, Copy)]
enum Part {
    LeadingSpace,
    LineComment(u8),
    BlockComment,
    NestedComment,
    CommentMark,
    Quoted(Quote, bool),
    QuoteMark(Quote, bool),
    Escape(Quote),
    RegexBody,
    Embedded,
    EmbeddedSql,
    Parameter,
    SessionVariable,
    Global(Function),
    Trigger,
    Number,
    NumericLiteral,
    Boolean,
    Null,
    NullWord,
    Identifier,
    Qualifier,
    Qualified,
    Package,
    PackageCall,
    PackageField,
    Execute,
    From,
    TablePath,
    Object,
    Field,
    Call(Option<Function>),
    Builtin,
    Variable,
    Statement(Ddl),
    LocalRoutine,
    PackageHeader,
    PackageName,
    Command,
    Definition,
    Keyword(Keyword),
    WordOperator,
    Word,
    Operator(Op),
    EmptyParens,
    Paren(bool),
    Bracket(u8),
    Delimiter(u8),
}
