use super::SqlDialect::*;
use super::{Function, MAX_WORD, Word, classify, fold, function, is_soft};

#[test]
fn whole_words_are_folded_once_and_long_names_remain_identifiers() {
    let mut scratch = [0; MAX_WORD];
    assert_eq!(
        classify(Sql, fold("sElEcT", &mut scratch)),
        Some(Word::Keyword)
    );
    let longest = fold("GET_FILESTREAM_TRANSACTION_CONTEXT", &mut scratch);
    assert_eq!(longest.len(), MAX_WORD);
    assert_eq!(function(TSql, longest), Some(Function::System));
    for word in [
        "SELECTED",
        "sélect",
        "列INT",
        "tİme",
        "GET_FILESTREAM_TRANSACTION_CONTEXT_2",
    ] {
        let key = fold(word, &mut scratch);
        assert_eq!(classify(TSql, key), None, "{word}");
        assert_eq!(function(TSql, key), None, "{word}");
        assert!(!is_soft(key), "{word}");
    }
}

#[test]
fn operators_follow_the_query_vocabulary() {
    for key in [
        "and",
        "or",
        "not",
        "in",
        "by",
        "on",
        "do",
        "union",
        "except",
        "intersect",
    ] {
        assert_eq!(classify(Sql, key), Some(Word::Operator), "{key}");
    }
    for key in ["like", "between", "is", "exists", "current_timestamp"] {
        assert_eq!(classify(Sql, key), Some(Word::Keyword), "{key}");
    }
    for key in ["schema", "column", "language", "key", "type", "data"] {
        assert!(is_soft(key), "{key}");
        assert_eq!(classify(Sql, key), Some(Word::Keyword), "{key}");
    }
    for key in ["select", "from", "where", "case"] {
        assert!(!is_soft(key), "{key}");
    }
}

#[test]
fn the_generic_sql_editor_recognizes_types_from_multiple_dialects() {
    for key in [
        "bigserial",
        "geometry",
        "smallmoney",
        "bytea",
        "uuid",
        "datetime2",
        "jsonb",
        "varchar",
    ] {
        assert_eq!(classify(Sql, key), Some(Word::Type), "{key}");
    }
}

#[test]
fn vendor_words_do_not_leak_through_the_generic_vocabulary() {
    for (dialect, other, key, role) in [
        (PostgreSql, MySql, "timestamptz", Word::Type),
        (MySql, Sqlite, "auto_increment", Word::Keyword),
        (Sqlite, MySql, "autoincrement", Word::Keyword),
        (TSql, PostgreSql, "datetimeoffset", Word::Type),
        (PlSql, TSql, "pls_integer", Word::Type),
        (BigQuery, DuckDb, "bignumeric", Word::Type),
        (Snowflake, BigQuery, "warehouse", Word::Keyword),
        (DuckDb, Snowflake, "uhugeint", Word::Type),
        (Cql, Sql, "keyspace", Word::Keyword),
    ] {
        assert_eq!(classify(dialect, key), Some(role), "{dialect:?} {key}");
        assert_eq!(classify(other, key), None, "{other:?} {key}");
    }
    for dialect in [BigQuery, Snowflake, DuckDb] {
        assert_eq!(classify(dialect, "qualify"), Some(Word::Keyword));
    }
    assert_eq!(classify(PostgreSql, "qualify"), None);
}

#[test]
fn call_position_disambiguates_overloaded_names() {
    for (dialect, key, ordinary, call) in [
        (Sql, "left", Word::Keyword, Function::String),
        (TSql, "char", Word::Type, Function::String),
        (TSql, "identity", Word::Keyword, Function::DataType),
        (DuckDb, "range", Word::Keyword, Function::Rowset),
        (Cql, "ttl", Word::Keyword, Function::Other),
        (MySql, "if", Word::Control, Function::Logical),
        (BigQuery, "timestamp", Word::Type, Function::DateTime),
    ] {
        assert_eq!(classify(dialect, key), Some(ordinary), "{key}");
        assert_eq!(function(dialect, key), Some(call), "{key}");
    }
    assert_eq!(function(TSql, "@@error"), Some(Function::GlobalVar));
    assert_eq!(function(TSql, "error"), None);
    assert_eq!(function(MySql, "@@error"), None);

    // SQL Server's aggregate catalog lists GROUPING and GROUPING_ID.
    // Preserve the GROUP clause even when an editor suggests a function.
    assert_eq!(classify(TSql, "group"), Some(Word::Keyword));
    assert_eq!(function(TSql, "group"), None);
    assert_eq!(function(TSql, "grouping"), Some(Function::Aggregate));
}

#[test]
fn function_families_are_dialect_aware() {
    for (dialect, key, category) in [
        (Sql, "count", Function::Aggregate),
        (PostgreSql, "jsonb_build_object", Function::Json),
        (MySql, "date_format", Function::DateTime),
        (Sqlite, "last_insert_rowid", Function::System),
        (TSql, "try_convert", Function::Cast),
        (PlSql, "nvl2", Function::Logical),
        (BigQuery, "safe_divide", Function::Math),
        (Snowflake, "flatten", Function::Rowset),
        (DuckDb, "read_parquet", Function::Rowset),
        (Cql, "writetime", Function::Other),
    ] {
        assert_eq!(
            classify(dialect, key),
            Some(Word::Function(category)),
            "{key}"
        );
        assert_eq!(function(dialect, key), Some(category), "{key}");
    }
    assert_eq!(function(PostgreSql, "read_parquet"), None);
    assert_eq!(function(DuckDb, "jsonb_build_object"), None);
    assert_eq!(function(Sqlite, "try_convert"), None);
    assert_eq!(function(MySql, "date_diff"), None);
    assert_eq!(function(BigQuery, "datediff"), None);
    assert_eq!(function(MySql, "datediff"), Some(Function::DateTime));
    assert_eq!(function(BigQuery, "date_diff"), Some(Function::DateTime));
}

#[test]
fn cassandra_keeps_its_own_clauses_and_types() {
    for key in [
        "set",
        "using",
        "and",
        "by",
        "clustering",
        "allow",
        "filtering",
    ] {
        assert_eq!(classify(Cql, key), Some(Word::Keyword), "{key}");
    }
    for key in ["timeuuid", "frozen", "varint"] {
        assert_eq!(classify(Cql, key), Some(Word::Type), "{key}");
    }
    for key in ["join", "union", "returning", "lateral", "row_number"] {
        assert_eq!(classify(Cql, key), None, "{key}");
    }
}
