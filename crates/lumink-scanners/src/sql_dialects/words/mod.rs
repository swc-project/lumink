//! Classify unquoted words only. A name in a qualified path, an alias and a
//! function call can all have the same spelling as a keyword.
//!
//! The common roles follow zed-extensions/sql 1.1.8 and Akzestia/zed-cql 3.0.0
//! (languages/{sql,cql}/highlights.scm). The generic SQL adapter accepts the
//! mixed vocabulary of the editors. For named dialects, keep vendor additions
//! separate. Cross-checks include CodeMirror's lang-sql (src/sql.ts, e51d07a1),
//! Microsoft's VS Code SQL grammar and sql-formatter's duckdb.keywords.ts.

mod functions;

use super::SqlDialect;
use crate::ascii;
pub(super) use functions::{Function, function};

// Bound the fold before looking inside arbitrary-length identifiers.
pub(super) const MAX_WORD: usize = "get_filestream_transaction_context".len();

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Word {
    Keyword,
    Control,
    Operator,
    Type,
    Constant,
    Variable,
}

/// Fold once for the scanner's phrase, contextual name and function checks.
/// An identifier too long to occur in these tables shares the empty miss key.
pub(super) fn fold<'a>(word: &'a str, scratch: &'a mut [u8; MAX_WORD]) -> &'a str {
    ascii::lowercase(word, scratch).unwrap_or("")
}

pub(super) fn oracle_package(key: &str) -> bool {
    matches!(key, "htp" | "htf")
        || matches!(key.split_once('_'), Some(("dbms" | "utl" | "owa" | "apex", suffix)) if !suffix.is_empty())
}

pub(super) fn is_operator(key: &str) -> bool {
    matches!(
        key,
        "and" | "or" | "not" | "in" | "by" | "on" | "do" | "union" | "except" | "intersect"
    )
}

/// Classify the key returned by [`fold`] outside of a known call position.
pub(super) fn classify(dialect: SqlDialect, key: &str) -> Option<Word> {
    use Word::*;

    if dialect == SqlDialect::Cql {
        return cassandra(key);
    }
    Some(match key {
        "null" | "false" | "true" => Constant,
        "current_timestamp" => Keyword,
        "current_date" | "current_time" | "localtime" | "localtimestamp" | "current_user"
        | "session_user" | "system_user" | "current_role" | "current_schema" => Variable,
        _ if is_operator(key) => Operator,
        "if" | "then" | "else" | "when" | "case" | "end" | "begin" | "return" => Control,

        // Prefer whole names to prefixes: INT64 and INT8 are dialect-specific.
        "smallint" | "int" | "integer" | "bigint" | "real" | "float" | "double" | "precision"
        | "decimal" | "dec" | "numeric" | "boolean" | "bit" | "char" | "character" | "varying"
        | "varchar" | "date" | "time" | "timestamp" | "interval" => Type,

        "select" | "all" | "distinct" | "as" | "from" | "where" | "join" | "inner" | "outer"
        | "left" | "right" | "full" | "cross" | "natural" | "lateral" | "using" | "group"
        | "having" | "order" | "asc" | "desc" | "between" | "is" | "like" | "exists" | "any"
        | "some" | "unknown" | "escape" | "both" | "leading" | "trailing" | "for" | "of"
        | "only" | "with" | "without" | "recursive" | "at" | "zone" | "offset" | "next"
        | "first" | "last" | "nulls" | "rollup" | "cube" | "sets" | "window" | "over"
        | "filter" | "within" | "partition" | "unbounded" | "preceding" | "following"
        | "current" | "row" | "rows" | "range" | "groups" | "ties" | "exclude" | "others" => {
            Keyword
        }

        "insert" | "into" | "values" | "value" | "update" | "set" | "delete" | "merge"
        | "matched" | "truncate" | "default" | "call" | "start" | "transaction" | "commit"
        | "rollback" | "work" | "savepoint" | "release" | "isolation" | "level"
        | "serializable" | "repeatable" | "read" | "write" | "committed" | "uncommitted" => Keyword,

        "create" | "alter" | "drop" | "replace" | "add" | "rename" | "to" | "cascade"
        | "restrict" | "database" | "schema" | "catalog" | "view" | "table" | "temporary"
        | "column" | "index" | "unique" | "primary" | "key" | "foreign" | "references"
        | "constraint" | "constraints" | "check" | "no" | "action" | "deferrable" | "deferred"
        | "immediate" | "initially" | "collate" | "collation" | "generated" | "always"
        | "sequence" | "increment" | "cycle" | "minvalue" | "maxvalue" | "restart" | "type"
        | "domain" | "data" | "name" | "attribute" | "local" | "global" => Keyword,

        "function" | "procedure" | "returns" | "out" | "inout" | "language" | "external"
        | "trigger" | "before" | "after" | "instead" | "each" | "referencing" | "old" | "new"
        | "statement" | "declare" | "cursor" | "open" | "close" | "fetch" | "prepare"
        | "execute" | "deallocate" | "grant" | "revoke" | "privileges" | "role" | "user"
        | "authorization" | "security" | "admin" | "session" | "option" | "comment" => Keyword,

        _ => return extension(dialect, key),
    })
}

/// Check a folded key for a possible identifier in field or alias position.
/// Do not relax structural words like SELECT or WHERE after a comma.
pub(super) fn is_soft(key: &str) -> bool {
    matches!(
        key,
        "action"
            | "attribute"
            | "catalog"
            | "column"
            | "columns"
            | "comment"
            | "connection"
            | "current"
            | "data"
            | "date"
            | "domain"
            | "encoding"
            | "engine"
            | "enum"
            | "extension"
            | "fields"
            | "filter"
            | "first"
            | "format"
            | "groups"
            | "id"
            | "index"
            | "input"
            | "key"
            | "language"
            | "last"
            | "level"
            | "location"
            | "match"
            | "name"
            | "new"
            | "next"
            | "old"
            | "owner"
            | "partition"
            | "path"
            | "range"
            | "replace"
            | "role"
            | "row"
            | "rows"
            | "schema"
            | "secret"
            | "sequence"
            | "session"
            | "temp"
            | "temporary"
            | "text"
            | "time"
            | "timestamp"
            | "trigger"
            | "type"
            | "user"
            | "value"
            | "version"
            | "view"
            | "window"
            | "year"
            | "zone"
    )
}

fn extension(dialect: SqlDialect, key: &str) -> Option<Word> {
    use SqlDialect::*;
    use Word::*;

    Some(match (key, dialect) {
        ("limit", Sql | PostgreSql | MySql | Sqlite | BigQuery | Snowflake | DuckDb) => Keyword,
        ("returning", Sql | PostgreSql | MySql | Sqlite | PlSql | DuckDb) => Keyword,
        ("temp", Sql | PostgreSql | Sqlite | BigQuery | Snowflake | DuckDb) => Keyword,
        ("materialized", Sql | PostgreSql | Sqlite | PlSql | BigQuery | Snowflake | DuckDb) => {
            Keyword
        }
        ("explain", Sql | PostgreSql | MySql | Sqlite | PlSql | Snowflake | DuckDb) => Keyword,
        ("analyze", Sql | PostgreSql | MySql | Sqlite | PlSql | DuckDb) => Keyword,
        ("show" | "columns" | "tables", Sql | PostgreSql | MySql | Snowflake | DuckDb) => Keyword,
        ("use", Sql | MySql | TSql | Snowflake | DuckDb) => Keyword,
        ("describe", Sql | MySql | PlSql | Snowflake | DuckDb) => Keyword,
        ("conflict" | "nothing" | "vacuum", Sql | PostgreSql | Sqlite | DuckDb) => Keyword,
        ("ignore", Sql | MySql | Sqlite | BigQuery | Snowflake | DuckDb) => Keyword,
        ("virtual", Sql | Sqlite | MySql | PlSql) => Keyword,
        ("attach" | "detach" | "pragma", Sql | Sqlite | DuckDb) => Keyword,
        ("copy", Sql | PostgreSql | DuckDb | Snowflake) => Keyword,
        ("ilike", Sql | PostgreSql | Snowflake | DuckDb) => Keyword,
        ("similar", Sql | PostgreSql | DuckDb) => Keyword,
        ("qualify", BigQuery | Snowflake | DuckDb) => Keyword,
        ("pivot" | "unpivot", Sql | TSql | PlSql | BigQuery | Snowflake | DuckDb) => Keyword,
        ("top", Sql | TSql | Snowflake) => Keyword,
        ("nowait" | "wait", Sql | TSql | MySql | PostgreSql | PlSql) => Keyword,
        ("owner" | "tablespace", Sql | PostgreSql | PlSql | MySql) => Keyword,
        ("identity", Sql | PostgreSql | TSql | PlSql | Snowflake) => Keyword,
        ("ordinality" | "variadic", Sql | PostgreSql | DuckDb) => Keyword,
        ("unsigned", Sql | MySql) => Keyword,
        ("delimiter", Sql | MySql | PostgreSql | DuckDb) => Keyword,
        ("auto_increment" | "engine" | "duplicate", Sql | MySql) => Keyword,
        (
            "loop" | "exit" | "exception" | "raise",
            Sql | PostgreSql | PlSql | BigQuery | Snowflake,
        ) => Control,
        ("while" | "continue", Sql | PostgreSql | PlSql | TSql | MySql | BigQuery | Snowflake) => {
            Control
        }
        ("break", Sql | BigQuery | TSql | Snowflake) => Control,
        ("elseif" | "iterate" | "leave" | "repeat" | "until", MySql | BigQuery | Snowflake) => {
            Control
        }
        ("elsif", PostgreSql | PlSql | Snowflake) => Control,
        ("goto", Sql | PlSql | TSql) => Control,

        ("bool", Sql | PostgreSql | MySql | Sqlite | BigQuery | DuckDb) => Type,
        ("text", Sql | PostgreSql | MySql | Sqlite | TSql | Snowflake | DuckDb) => Type,
        ("string", Sql | BigQuery | Snowflake | DuckDb) => Type,
        ("binary" | "varbinary", Sql | MySql | Sqlite | TSql | Snowflake | DuckDb) => Type,
        ("tinyint", Sql | MySql | Sqlite | TSql | Snowflake | DuckDb) => Type,
        ("datetime", Sql | MySql | Sqlite | TSql | BigQuery | DuckDb | Snowflake) => Type,
        ("nchar" | "nvarchar", Sql | MySql | TSql | PlSql | DuckDb) => Type,
        ("json", Sql | PostgreSql | MySql | TSql | BigQuery | Sqlite | DuckDb) => Type,
        ("jsonb", Sql | PostgreSql | Sqlite) => Type,
        ("xml", Sql | PostgreSql | TSql) => Type,
        ("bytea" | "inet" | "timestamptz" | "timetz" | "uuid", Sql | PostgreSql | DuckDb) => Type,
        ("geometry", Sql | PostgreSql | MySql | TSql | DuckDb | Snowflake) => Type,
        ("geography", Sql | PostgreSql | TSql | BigQuery | Snowflake) => Type,
        ("array", Sql | PostgreSql | BigQuery | Snowflake | DuckDb) => Type,
        ("struct", BigQuery | DuckDb) => Type,
        ("enum", Sql | PostgreSql | MySql | DuckDb) => Type,
        ("clob" | "blob", Sql | MySql | Sqlite | PlSql | DuckDb) => Type,
        ("number", Sql | PlSql | Snowflake) => Type,
        ("money", Sql | TSql | PostgreSql) => Type,
        ("int2" | "int4" | "int8" | "float4" | "float8", Sql | MySql | PostgreSql | DuckDb) => Type,
        (
            "serial" | "bigserial" | "smallserial" | "cidr" | "macaddr" | "void" | "oid" | "box"
            | "box2d" | "box3d" | "lseg" | "polygon" | "circle" | "point",
            Sql | PostgreSql,
        ) => Type,
        (
            "datetime2" | "datetimeoffset" | "smalldatetime" | "smallmoney" | "image" | "ntext"
            | "uniqueidentifier" | "rowversion" | "sql_variant",
            Sql | TSql,
        ) => Type,
        (
            "mediumint" | "tinytext" | "mediumtext" | "longtext" | "tinyblob" | "mediumblob"
            | "longblob",
            Sql | MySql | Sqlite,
        ) => Type,
        _ => return vendor(dialect, key),
    })
}

fn vendor(dialect: SqlDialect, key: &str) -> Option<Word> {
    use SqlDialect::*;
    use Word::*;

    Some(match dialect {
        Sql => match key {
            "concurrently" | "unlogged" | "unload" | "overwrite" | "partitioned" | "storage"
            | "location" | "format" | "stored" | "extension" | "immutable" | "volatile"
            | "strict" | "stable" | "setof" | "definer" | "invoker" | "cache" | "force"
            | "zerofill" | "high_priority" | "low_priority" | "delayed" | "straight_join"
            | "replication" | "fields" | "lines" | "terminated" | "change" | "modify" => Keyword,
            "atomic" | "cached" | "uncached" | "delimited" | "parquet" | "rcfile" | "textfile"
            | "orc" | "avro" | "jsonfile" | "sequencefile" | "sort" | "compute" | "rewrite"
            | "support" | "tblproperties" | "encrypted" | "logged" | "none" | "valid" | "names"
            | "characteristics" | "follows" | "precedes" | "force_not_null" | "force_null"
            | "force_quote" | "program" | "quote" | "extended" | "main" | "plain" | "cascaded"
            | "metadata" | "incremental" | "bin_pack" | "noscan" | "stats" | "statistics"
            | "parallel" | "leakproof" | "safe" | "cost" | "csv" | "verbose" | "optimize"
            | "called" | "input" | "oids" | "restricted" | "unsafe" | "connection" | "owned"
            | "password" | "reset" | "until" | "version" | "off" | "snapshot" | "encoding"
            | "freeze" | "header" | "match" | "stdin" | "compression" | "escaped" | "separator" => {
                Keyword
            }
            "line" | "path" | "varchar2" | "regclass" | "regproc" | "regtype" | "regnamespace" => {
                Type
            }
            _ => return None,
        },
        PostgreSql => match key {
            "analyse" | "concurrently" | "unlogged" | "extension" | "operator" | "inherits"
            | "aggregate" | "policy" | "enable" | "disable" | "freeze" | "reindex" | "verbose"
            | "force" | "stdin" | "stdout" | "encoding" | "header" | "format" | "csv" | "oids"
            | "refresh" | "owned" | "reset" | "notify" | "listen" | "unlisten" | "immutable"
            | "stable" | "volatile" | "strict" | "parallel" | "safe" | "restricted" | "unsafe"
            | "leakproof" | "cost" | "called" | "input" | "definer" | "invoker" | "setof"
            | "plpgsql" | "constant" | "alias" | "diagnostics" | "notice" | "warning" | "hint"
            | "detail" | "errcode" | "query" | "sqlstate" | "foreach" | "slice" | "reverse"
            | "skip" | "locked" | "share" | "publication" | "subscription" | "password"
            | "atomic" | "encrypted" | "logged" | "valid" | "names" | "characteristics"
            | "force_not_null" | "force_null" | "force_quote" | "program" | "quote"
            | "extended" | "storage" | "statistics" | "connection" | "until" | "snapshot"
            | "off" => Keyword,
            "perform" | "assert" => Control,
            "citext" | "hstore" | "tsvector" | "tsquery" | "jsonpath" | "macaddr8" | "record"
            | "varbit" | "bpchar" | "regclass" | "regtype" | "regproc" | "regnamespace"
            | "line" | "path" | "pg_lsn" | "int4range" | "int8range" | "numrange" | "tsrange"
            | "tstzrange" | "daterange" | "serial2" | "serial4" | "serial8" | "anyelement"
            | "anyarray" => Type,
            "found" | "sqlerrm" | "tg_op" | "tg_name" | "tg_argv" | "tg_table_name" => Variable,
            _ => return None,
        },
        MySql => match key {
            "signed"
            | "zerofill"
            | "character_set"
            | "charset"
            | "engines"
            | "optimize"
            | "repair"
            | "unlock"
            | "lock"
            | "force"
            | "fulltext"
            | "spatial"
            | "straight_join"
            | "low_priority"
            | "high_priority"
            | "delayed"
            | "sql_calc_found_rows"
            | "sql_no_cache"
            | "outfile"
            | "infile"
            | "load"
            | "lines"
            | "fields"
            | "enclosed"
            | "optionally"
            | "terminated"
            | "escaped"
            | "separator"
            | "change"
            | "modify"
            | "rlike"
            | "regexp"
            | "xor"
            | "div"
            | "mod"
            | "stored"
            | "keys"
            | "definer"
            | "invoker"
            | "deterministic"
            | "handler"
            | "condition"
            | "databases" => Keyword,
            "loop" | "exit" | "signal" | "resignal" => Control,
            "year" | "int1" | "int3" | "fixed" | "long" | "point" | "polygon" | "linestring" => {
                Type
            }
            _ => return None,
        },
        Sqlite => match key {
            "abort" | "autoincrement" | "exclusive" | "fail" | "glob" | "indexed" | "isnull"
            | "notnull" | "plan" | "query" | "regexp" | "reindex" | "rowid" | "stored"
            | "strict" | "match" => Keyword,
            _ => return None,
        },
        TSql => match key {
            "apply" | "backup" | "restore" | "clustered" | "nonclustered" | "include"
            | "filestream" | "output" | "exec" | "proc" | "go" | "print" | "nocount" | "nolock"
            | "nocheck" | "holdlock" | "updlock" | "off" | "percent" | "tran" | "recompile"
            | "statistics" | "identity_insert" | "ansi_nulls" | "quoted_identifier"
            | "xact_abort" | "try" | "catch" => Keyword,
            "throw" | "raiserror" | "waitfor" => Control,
            "hierarchyid" | "vector" | "sysname" => Type,
            _ => return None,
        },
        PlSql => match key {
            "package"
            | "body"
            | "constant"
            | "exception_init"
            | "pragma"
            | "bulk"
            | "collect"
            | "nocopy"
            | "authid"
            | "autonomous_transaction"
            | "deterministic"
            | "pipelined"
            | "connect"
            | "prior"
            | "nocycle"
            | "minus"
            | "reverse"
            | "modify"
            | "synonym"
            | "cluster"
            | "nologging"
            | "editionable"
            | "noneditionable"
            | "enable"
            | "disable"
            | "identified" => Keyword,
            "forall" | "raise_application_error" => Control,
            "varchar2" | "nvarchar2" | "raw" | "long" | "nclob" | "bfile" | "rowid" | "urowid"
            | "binary_float" | "binary_double" | "binary_integer" | "pls_integer"
            | "simple_integer" | "record" | "varray" | "xmltype" => Type,
            "sysdate" | "systimestamp" | "dbtimezone" | "sessiontimezone" | "rownum"
            | "sqlcode" | "sqlerrm" | "nextval" | "currval" => Variable,
            _ => return None,
        },
        BigQuery => match key {
            "options" | "cluster" | "model" | "policy" | "snapshot" | "clone" | "export"
            | "overwrite" | "system_time" | "tablesample" | "percent" | "include" | "respect"
            | "hash" | "error" | "unnest" | "safe_offset" | "safe_ordinal" | "ordinal" => Keyword,
            "assert" => Control,
            "bytes" | "int64" | "float64" | "bignumeric" | "bigdecimal" => Type,
            "_partitiontime" | "_partitiondate" | "_table_suffix" => Variable,
            _ => return None,
        },
        Snowflake => match key {
            "warehouse" | "warehouses" | "stage" | "pipe" | "stream" | "task" | "integration"
            | "file_format" | "pattern" | "on_error" | "purge" | "clone" | "transient"
            | "secure" | "masking" | "policy" | "unset" | "changes" | "sample" | "tablesample"
            | "connect" | "prior" | "minus" | "match_recognize" | "respect" | "overwrite"
            | "put" | "get" | "resultset" | "identifier" | "suspend" | "resume" => Keyword,
            "variant" | "object" | "timestamp_ntz" | "timestamp_ltz" | "timestamp_tz" => Type,
            "sqlcode" | "sqlerrm" | "sqlstate" | "sqlrowcount" | "sqlfound" => Variable,
            _ => return None,
        },
        DuckDb => match key {
            "analyse" | "anti" | "asof" | "semi" | "positional" | "summarize" | "install"
            | "load" | "extension" | "checkpoint" | "force" | "macro" | "sample"
            | "tablesample" | "pivot_longer" | "pivot_wider" | "default_order" | "format"
            | "compression" | "read_only" | "export" | "import" | "reset" | "secret" => Keyword,
            "list" | "map" | "hugeint" | "ubigint" | "uhugeint" | "uinteger" | "usmallint"
            | "utinyint" | "bitstring" | "timestamp_ms" | "timestamp_ns" | "timestamp_s"
            | "timestamp_us" | "long" | "signed" | "short" | "logical" | "guid" => Type,
            _ => return None,
        },
        Cql => return None,
    })
}

// Cassandra Query Language has SQL-like clauses but no SQL joins or unions.
// Keep its vocabulary independent, including AND, IN and BY as keywords.
fn cassandra(key: &str) -> Option<Word> {
    use Word::*;
    Some(match key {
        "true" | "false" | "null" => Constant,
        "ascii" | "bigint" | "blob" | "boolean" | "counter" | "date" | "decimal" | "double"
        | "duration" | "float" | "inet" | "int" | "smallint" | "text" | "time" | "timestamp"
        | "timeuuid" | "tinyint" | "uuid" | "varchar" | "varint" | "list" | "map" | "tuple"
        | "frozen" | "vector" => Type,
        "add" | "all" | "allow" | "alter" | "and" | "any" | "apply" | "as" | "asc"
        | "authorize" | "batch" | "begin" | "by" | "clustering" | "columnfamily" | "compact"
        | "consistency" | "contains" | "create" | "custom" | "delete" | "desc" | "describe"
        | "distinct" | "drop" | "durable_writes" | "entries" | "exists" | "filtering" | "from"
        | "full" | "grant" | "group" | "if" | "in" | "index" | "insert" | "into" | "is"
        | "json" | "key" | "keys" | "keyspace" | "keyspaces" | "language" | "level" | "like"
        | "limit" | "logged" | "login" | "materialized" | "modify" | "nosuperuser" | "not"
        | "of" | "on" | "options" | "or" | "order" | "partition" | "password" | "per"
        | "permissions" | "primary" | "rename" | "replace" | "replication" | "revoke" | "role"
        | "roles" | "select" | "static" | "storage" | "superuser" | "table" | "to" | "truncate"
        | "ttl" | "type" | "unlogged" | "update" | "use" | "user" | "users" | "using"
        | "values" | "view" | "where" | "with" | "function" | "returns" | "called" | "input"
        | "aggregate" | "sfunc" | "stype" | "initcond" | "finalfunc" | "ann" | "one" | "two"
        | "three" | "local_one" | "quorum" | "local_quorum" | "each_quorum" | "serial"
        | "local_serial" | "set" | "execute" | "commit" | "having" | "rows" | "columns"
        | "deterministic" | "monotonic" | "functions" | "norecursive" | "java" | "javascript"
        | "offset" | "hashed" | "search" | "proxy" | "profiles" | "pattern" | "datacenters"
        | "access" | "cidrs" | "config" | "mbean" | "mbeans" | "id" | "nan" | "infinity" => Keyword,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
