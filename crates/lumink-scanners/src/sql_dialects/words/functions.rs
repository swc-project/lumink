//! VS Code's SQL grammar groups built-ins by family (vscode-mssql 684648ee).
//! Apply those roles in call position, including names that also introduce
//! clauses. Additional spellings follow the PL/SQL, BigQuery and Snowflake
//! TextMate vocabularies (Shiki plsql.json, vscode-language-sql-bigquery and
//! sneachta-syntax). User-defined calls remain distinguishable.

use super::SqlDialect;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::sql_dialects) enum Function {
    Aggregate,
    Analytic,
    Bit,
    Cast,
    Collation,
    Cryptographic,
    Cursor,
    DateTime,
    DataType,
    Expression,
    GlobalVar,
    Json,
    Logical,
    Math,
    Metadata,
    Ranking,
    Rowset,
    Security,
    String,
    System,
    TextImage,
    Vector,
    Other,
}

/// Check a folded key in call position. LEFT and CHAR, for example, are
/// ordinarily classified as a keyword and a type.
pub(in crate::sql_dialects) fn function(dialect: SqlDialect, key: &str) -> Option<Function> {
    use Function::*;
    use SqlDialect::*;

    if dialect == Cql {
        return Some(match key {
            "count" | "min" | "max" | "avg" | "sum" => Aggregate,
            "cast" | "todate" | "tounixtimestamp" | "totimestamp" => Cast,
            "now" | "mintimeuuid" | "maxtimeuuid" | "dateof" | "unixtimestampof"
            | "currenttimestamp" | "currentdate" | "currenttime" | "currenttimeuuid" => DateTime,
            "token" | "ttl" | "writetime" | "uuid" | "blobasint" | "intasblob" | "textasblob"
            | "blobastext" => Other,
            "tojson" | "fromjson" => Json,
            _ => return None,
        });
    }

    Some(match key {
        "avg" | "count" | "max" | "min" | "sum" | "grouping" | "grouping_id" | "stddev"
        | "stddev_pop" | "stddev_samp" | "variance" | "var_pop" | "var_samp" => Aggregate,
        "cume_dist" | "first_value" | "lag" | "last_value" | "lead" | "nth_value"
        | "percent_rank" | "percentile_cont" | "percentile_disc" => Analytic,
        "dense_rank" | "ntile" | "rank" | "row_number" => Ranking,
        "cast" | "convert" => Cast,
        "coalesce" | "nullif" => Expression,
        "greatest" | "least" => Logical,
        "current_date" | "current_time" | "current_timestamp" | "extract" | "day" | "month"
        | "year" => DateTime,
        "abs" | "acos" | "asin" | "atan" | "atan2" | "ceil" | "ceiling" | "cos" | "cot"
        | "degrees" | "exp" | "floor" | "ln" | "log" | "log10" | "mod" | "pi" | "pow" | "power"
        | "radians" | "round" | "sign" | "sin" | "sqrt" | "tan" => Math,
        "ascii" | "char" | "char_length" | "character_length" | "concat" | "concat_ws"
        | "format" | "left" | "length" | "lower" | "ltrim" | "octet_length" | "position"
        | "replace" | "reverse" | "right" | "rtrim" | "substring" | "substr" | "translate"
        | "trim" | "upper" => String,
        "json_array" | "json_object" | "json_query" | "json_value" | "json_exists"
        | "json_arrayagg" | "json_objectagg" => Json,
        _ => return extension(dialect, key),
    })
}

fn extension(dialect: SqlDialect, key: &str) -> Option<Function> {
    use Function::*;
    use SqlDialect::*;

    Some(match (key, dialect) {
        ("array_agg", Sql | PostgreSql | BigQuery | Snowflake | DuckDb) => Aggregate,
        ("bool_and" | "bool_or", Sql | PostgreSql | DuckDb) => Aggregate,
        ("approx_count_distinct", Sql | TSql | BigQuery | Snowflake | DuckDb) => Aggregate,
        ("string_agg", Sql | PostgreSql | TSql | BigQuery | Sqlite | DuckDb) => String,
        ("group_concat", Sql | MySql | Sqlite | DuckDb) => Aggregate,
        ("listagg", PlSql | Snowflake | DuckDb) => Aggregate,
        ("date_trunc", Sql | PostgreSql | BigQuery | Snowflake | DuckDb) => DateTime,
        ("date_part", Sql | PostgreSql | Snowflake | DuckDb) => DateTime,
        ("now", Sql | PostgreSql | MySql | DuckDb) => DateTime,
        ("date" | "time", MySql | Sqlite | BigQuery | Snowflake | DuckDb) => DateTime,
        ("datetime", Sqlite | BigQuery) => DateTime,
        ("date_add" | "date_sub", MySql | BigQuery | DuckDb) => DateTime,
        ("date_diff", BigQuery | DuckDb) => DateTime,
        ("datediff", Sql | TSql | MySql | DuckDb | Snowflake) => DateTime,
        ("dateadd", Sql | TSql | Snowflake) => DateTime,
        ("last_day", MySql | PlSql | BigQuery | DuckDb | Snowflake) => DateTime,
        (
            "to_char" | "to_date" | "to_number" | "to_timestamp",
            Sql | PostgreSql | PlSql | Snowflake,
        ) => Cast,
        ("try_cast", Sql | TSql | DuckDb | Snowflake) => Cast,
        ("ifnull", MySql | Sqlite | BigQuery | Snowflake | DuckDb) => Logical,
        ("iif", Sql | TSql | Sqlite) => Logical,
        ("nvl" | "nvl2" | "decode", PlSql | Snowflake) => Logical,
        ("instr", MySql | Sqlite | PlSql | BigQuery | DuckDb) => String,
        ("regexp_replace", PostgreSql | MySql | PlSql | BigQuery | Snowflake | DuckDb) => String,
        ("printf" | "strftime", Sqlite | DuckDb) => String,
        ("json_extract", MySql | Sqlite | BigQuery | DuckDb) => Json,
        ("json", Sql | TSql | Sqlite | DuckDb) => Json,
        ("generate_series", Sql | TSql | PostgreSql | DuckDb) => Rowset,
        ("unnest", Sql | PostgreSql | BigQuery | DuckDb) => Rowset,
        ("rand", Sql | MySql | TSql | BigQuery) => Math,
        ("random", Sql | PostgreSql | Sqlite | DuckDb | Snowflake) => Math,
        ("bit_count", Sql | MySql | TSql | PostgreSql | BigQuery | DuckDb) => Bit,
        ("array_length", PostgreSql | BigQuery | DuckDb) => Other,
        ("array_append" | "array_position", PostgreSql | Snowflake | DuckDb) => Other,
        _ => return vendor(dialect, key),
    })
}

fn vendor(dialect: SqlDialect, key: &str) -> Option<Function> {
    use Function::*;
    use SqlDialect::*;

    Some(match dialect {
        Sql | TSql => return sql_server(key),
        PostgreSql => match key {
            "json_agg"
            | "jsonb_agg"
            | "json_object_agg"
            | "jsonb_object_agg"
            | "json_build_object"
            | "jsonb_build_object"
            | "json_build_array"
            | "jsonb_build_array"
            | "json_array_elements"
            | "jsonb_array_elements"
            | "json_each"
            | "jsonb_each"
            | "jsonb_set"
            | "to_json"
            | "to_jsonb"
            | "row_to_json" => Json,
            "current_database" | "current_setting" | "pg_typeof" | "version" => Metadata,
            "gen_random_uuid" | "uuid_generate_v4" | "nextval" | "setval" | "currval" => System,
            "clock_timestamp"
            | "statement_timestamp"
            | "transaction_timestamp"
            | "age"
            | "make_interval"
            | "timezone" => DateTime,
            "string_to_array" | "array_to_string" | "split_part" | "regexp_matches" | "btrim"
            | "initcap" | "quote_ident" | "quote_literal" | "to_tsvector" | "to_tsquery" => String,
            "get_bit" | "set_bit" => Bit,
            "array_cat" | "array_remove" | "array_dims" | "cardinality" | "array" => Other,
            _ => return None,
        },
        MySql => match key {
            "date_format" | "str_to_date" | "curdate" | "curtime" | "unix_timestamp"
            | "from_unixtime" | "timediff" | "timestampdiff" | "timestampadd" | "adddate"
            | "subdate" | "utc_timestamp" | "utc_date" | "dayofweek" | "week" => DateTime,
            "json_unquote" | "json_set" | "json_table" | "json_contains" | "json_length"
            | "json_valid" | "json_keys" => Json,
            "database" | "schema" | "version" | "user" => Metadata,
            "found_rows" | "row_count" | "last_insert_id" | "uuid" | "connection_id" => System,
            "field" | "find_in_set" | "locate" | "lpad" | "rpad" | "substring_index"
            | "regexp_like" | "hex" | "unhex" => String,
            "if" | "isnull" => Logical,
            "bit_and" | "bit_or" | "bit_xor" => Bit,
            _ => return None,
        },
        Sqlite => match key {
            "julianday" | "unixepoch" | "timediff" => DateTime,
            "json_each" | "json_tree" | "json_set" | "json_remove" | "json_valid" | "json_type"
            | "json_array_length" | "json_group_array" | "json_group_object" | "jsonb"
            | "jsonb_extract" => Json,
            "changes" | "last_insert_rowid" | "total_changes" | "sqlite_version"
            | "sqlite_source_id" | "typeof" | "randomblob" | "zeroblob" => System,
            "quote" | "hex" | "unhex" | "unicode" | "glob" | "like" => String,
            "total" => Aggregate,
            _ => return None,
        },
        PlSql => match key {
            "sys_context" | "sys_guid" | "sys_connect_by_path" | "empty_blob" | "empty_clob" => {
                System
            }
            "add_months" | "months_between" | "next_day" | "new_time" | "trunc" => DateTime,
            "chr" | "initcap" | "lengthb" | "regexp_substr" | "regexp_like" | "lpad" | "rpad" => {
                String
            }
            "to_clob" | "to_nchar" | "to_timestamp_tz" | "hextoraw" | "rawtohex"
            | "numtodsinterval" | "numtoyminterval" => Cast,
            "bitand" => Bit,
            "lnnvl" | "nanvl" => Logical,
            "xmlagg" | "median" => Aggregate,
            _ => return None,
        },
        BigQuery => match key {
            "safe_cast" | "parse_numeric" | "parse_bignumeric" => Cast,
            "timestamp"
            | "timestamp_trunc"
            | "timestamp_add"
            | "timestamp_sub"
            | "timestamp_diff"
            | "timestamp_seconds"
            | "timestamp_millis"
            | "timestamp_micros"
            | "date_from_unix_date"
            | "unix_seconds"
            | "unix_millis"
            | "unix_micros"
            | "unix_date"
            | "datetime_trunc"
            | "format_date"
            | "format_timestamp"
            | "parse_date"
            | "parse_timestamp" => DateTime,
            "array_concat_agg" | "countif" | "any_value" | "approx_quantiles"
            | "approx_top_count" | "approx_top_sum" | "logical_and" | "logical_or" => Aggregate,
            "if" => Logical,
            "safe_divide" | "safe_add" | "safe_subtract" | "safe_multiply" | "safe_negate" => Math,
            "regexp_extract"
            | "regexp_instr"
            | "regexp_substr"
            | "regexp_extract_all"
            | "regexp_contains"
            | "split"
            | "starts_with"
            | "ends_with"
            | "to_hex"
            | "from_hex"
            | "byte_length"
            | "safe_convert_bytes_to_string" => String,
            "json_value_array"
            | "json_query_array"
            | "json_extract_scalar"
            | "parse_json"
            | "to_json_string"
            | "to_json" => Json,
            "generate_array" | "generate_date_array" | "generate_timestamp_array" => Rowset,
            "array" | "array_concat" | "array_to_string" | "array_reverse" | "struct"
            | "farm_fingerprint" | "generate_uuid" | "range_bucket" => Other,
            _ => return None,
        },
        Snowflake => match key {
            "iff" | "nullifzero" | "zeroifnull" | "equal_null" => Logical,
            "booland_agg" | "boolor_agg" | "boolxor_agg" | "count_if" | "any_value" => Aggregate,
            "convert_timezone" | "time_slice" | "add_months" | "date_from_parts" => DateTime,
            "parse_json" | "try_parse_json" | "object_construct" | "to_json" => Json,
            "to_variant" | "to_object" | "to_array" | "to_varchar" | "to_binary" | "to_boolean"
            | "to_decimal" | "to_double" | "to_timestamp_ntz" | "to_timestamp_ltz"
            | "to_timestamp_tz" | "try_to_timestamp" | "try_to_date" | "try_to_number" => Cast,
            "flatten" | "generator" | "result_scan" | "split_to_table" => Rowset,
            "split" | "split_part" | "regexp_substr" | "regexp_like" | "charindex" => String,
            "current_warehouse" | "current_account" | "current_database" | "current_role"
            | "current_region" | "last_query_id" => Metadata,
            "array_construct" | "array_size" | "array_contains" | "array_cat" | "seq4" | "seq8" => {
                Other
            }
            _ => return None,
        },
        DuckDb => match key {
            "read_csv" | "read_csv_auto" | "read_parquet" | "parquet_scan" | "read_json"
            | "read_json_auto" | "read_text" | "read_blob" | "range" | "glob" | "query_table"
            | "read_ndjson" | "duckdb_tables" | "duckdb_columns" => Rowset,
            "list" | "arg_max" | "arg_min" | "median" | "mode" | "first" | "last" | "countif"
            | "any_value" | "quantile" | "quantile_cont" | "quantile_disc" => Aggregate,
            "json_extract_string" | "json_group_array" | "json_valid" | "to_json" => Json,
            "regexp_extract" | "regexp_matches" | "string_split" | "split_part" | "contains" => {
                String
            }
            "strptime" | "time_bucket" | "epoch" | "today" | "make_date" => DateTime,
            "list_transform" | "list_filter" | "list_reduce" | "list_aggregate"
            | "list_contains" | "map" | "struct_pack" | "struct_extract" | "typeof" => Other,
            _ => return None,
        },
        Cql => return None,
    })
}

// Keep system variables in their own namespace: @@ERROR and ERROR are
// different tokens, and global variables are not followed by parentheses.
fn sql_server(key: &str) -> Option<Function> {
    use Function::*;
    Some(match key {
        "approx_percentile_cont"
        | "approx_percentile_disc"
        | "checksum_agg"
        | "count_big"
        | "stdev"
        | "stdevp"
        | "var"
        | "varp" => Aggregate,
        "get_bit" | "left_shift" | "right_shift" | "set_bit" => Bit,
        "parse" | "try_convert" | "try_parse" => Cast,
        "collationproperty" | "tertiary_weights" => Collation,
        "asymkey_id"
        | "asymkeyproperty"
        | "certproperty"
        | "cert_id"
        | "crypt_gen_random"
        | "decryptbyasymkey"
        | "decryptbycert"
        | "decryptbykey"
        | "decryptbykeyautoasymkey"
        | "decryptbykeyautocert"
        | "decryptbypassphrase"
        | "encryptbyasymkey"
        | "encryptbycert"
        | "encryptbykey"
        | "encryptbypassphrase"
        | "hashbytes"
        | "is_objectsigned"
        | "key_guid"
        | "key_id"
        | "key_name"
        | "signbyasymkey"
        | "signbycert"
        | "symkeyproperty"
        | "verifysignedbycert"
        | "verifysignedbyasymkey" => Cryptographic,
        "cursor_status" => Cursor,
        "sysdatetime"
        | "sysdatetimeoffset"
        | "sysutcdatetime"
        | "getdate"
        | "getutcdate"
        | "datename"
        | "datepart"
        | "datefromparts"
        | "datetime2fromparts"
        | "datetimefromparts"
        | "datetimeoffsetfromparts"
        | "smalldatetimefromparts"
        | "timefromparts"
        | "datediff_big"
        | "datetrunc"
        | "eomonth"
        | "switchoffset"
        | "todatetimeoffset"
        | "isdate"
        | "date_bucket" => DateTime,
        "datalength"
        | "ident_current"
        | "ident_incr"
        | "ident_seed"
        | "identity"
        | "sql_variant_property" => DataType,
        "@@cursor_rows" | "@@connections" | "@@cpu_busy" | "@@datefirst" | "@@dbts" | "@@error"
        | "@@fetch_status" | "@@identity" | "@@idle" | "@@io_busy" | "@@langid" | "@@language"
        | "@@lock_timeout" | "@@max_connections" | "@@max_precision" | "@@nestlevel"
        | "@@options" | "@@packet_errors" | "@@pack_received" | "@@pack_sent" | "@@procid"
        | "@@remserver" | "@@rowcount" | "@@servername" | "@@servicename" | "@@spid"
        | "@@textsize" | "@@timeticks" | "@@total_errors" | "@@total_read" | "@@total_write"
        | "@@trancount" | "@@version" => GlobalVar,
        "isjson" | "json_modify" | "json_path_exists" => Json,
        "choose" => Logical,
        "atn2" | "square" => Math,
        "app_name"
        | "applock_mode"
        | "applock_test"
        | "assemblyproperty"
        | "col_length"
        | "col_name"
        | "columnproperty"
        | "database_principal_id"
        | "databasepropertyex"
        | "db_id"
        | "db_name"
        | "file_id"
        | "file_idex"
        | "file_name"
        | "filegroup_id"
        | "filegroup_name"
        | "filegroupproperty"
        | "fileproperty"
        | "fulltextcatalogproperty"
        | "fulltextserviceproperty"
        | "index_col"
        | "indexkey_property"
        | "indexproperty"
        | "object_definition"
        | "object_id"
        | "object_name"
        | "object_schema_name"
        | "objectproperty"
        | "objectpropertyex"
        | "original_db_name"
        | "parsename"
        | "schema_id"
        | "schema_name"
        | "scope_identity"
        | "serverproperty"
        | "stats_date"
        | "type_id"
        | "type_name"
        | "typeproperty" => Metadata,
        "opendatasource" | "openjson" | "openrowset" | "openquery" | "openxml" | "predict"
        | "string_split" => Rowset,
        "certencoded" | "certprivatekey" | "current_user" | "has_perms_by_name" | "is_member"
        | "is_rolemember" | "is_srvrolemember" | "original_login" | "permissions"
        | "pwdcompare" | "pwdencrypt" | "session_user" | "suser_id" | "suser_sid"
        | "suser_sname" | "system_user" | "suser_name" | "user_id" | "user_name" => Security,
        "charindex" | "difference" | "len" | "nchar" | "nodes" | "patindex" | "quotename"
        | "replicate" | "soundex" | "space" | "str" | "string_escape" | "stuff" | "unicode" => {
            String
        }
        "binary_checksum"
        | "checksum"
        | "compress"
        | "connectionproperty"
        | "context_info"
        | "current_request_id"
        | "current_transaction_id"
        | "decompress"
        | "error_line"
        | "error_message"
        | "error_number"
        | "error_procedure"
        | "error_severity"
        | "error_state"
        | "formatmessage"
        | "get_filestream_transaction_context"
        | "getansinull"
        | "host_id"
        | "host_name"
        | "isnull"
        | "isnumeric"
        | "min_active_rowversion"
        | "newid"
        | "newsequentialid"
        | "rowcount_big"
        | "session_context"
        | "session_id"
        | "xact_state" => System,
        "textptr" | "textvalid" => TextImage,
        "vector_distance" | "vector_norm" | "vector_normalize" => Vector,
        _ => return None,
    })
}
