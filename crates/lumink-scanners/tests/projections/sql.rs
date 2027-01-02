use super::{captures, stacks};
use lumink_core::{InvalidOutput, Language};
use lumink_scanners::{
    bigquery::BigQuery, cql::Cql, duckdb::DuckDb, mysql::MySql, plsql::PlSql,
    postgresql::PostgreSql, snowflake::Snowflake, sql::Sql, sqlite::Sqlite, tsql::TSql,
};

const ROOT: &str = "source.sql";

#[test]
fn escape_boundaries_follow_the_literal_prefix_and_dialect() {
    fn escapes(lang: impl Language<Error = InvalidOutput> + Copy, source: &str) -> Vec<&str> {
        super::check_prefixes(lang, source);
        stacks(lang, source)
            .into_iter()
            .filter_map(|(text, names)| {
                (names.last() == Some(&"constant.character.escape.sql")).then_some(text)
            })
            .collect()
    }
    let pg = r#"SELECT U&'soft\00ADhyphen \+01F600f \\', U&"d\0061t", E'\x41b \1234 \u0042 \U0001F600', '\x41';"#;
    assert_eq!(
        escapes(PostgreSql, pg),
        [
            r"\00AD",
            r"\+01F600",
            r"\\",
            r"\0061",
            r"\x41",
            r"\123",
            r"\u0042",
            r"\U0001F600"
        ]
    );
    assert_eq!(selected(PostgreSql, pg, "string").len(), 3);
    let bq = r#"SELECT "\x41 \u00AD \U0001F600 \123", r'\x41', br"\123";"#;
    assert_eq!(
        escapes(BigQuery, bq),
        [r"\x41", r"\u00AD", r"\U0001F600", r"\123"]
    );
}

fn selected<'s>(
    lang: impl Language<Error = InvalidOutput>,
    source: &'s str,
    kind: &str,
) -> Vec<&'s str> {
    captures(lang, source)
        .into_iter()
        .filter_map(|(token, name)| (name == kind).then_some(token))
        .collect()
}

#[test]
fn duckdb_distinguishes_secret_declarations_from_excluded_columns() {
    let sql = "CREATE SECRET demo (TYPE s3); SELECT * EXCLUDE (secret) FROM items;";
    assert!(selected(DuckDb, sql, "keyword").contains(&"SECRET"));
    assert!(selected(DuckDb, sql, "property").contains(&"secret"));
}

#[test]
fn partition_columns_and_window_clauses_keep_their_roles() {
    let src = "SELECT partition, sum(n // 2) OVER (PARTITION /* key */ BY partition) FROM events";
    assert_eq!(
        selected(DuckDb, src, "property"),
        ["partition", "n", "partition"]
    );
    assert!(selected(DuckDb, src, "keyword").contains(&"PARTITION"));
    assert!(stacks(DuckDb, src).contains(&("//", vec![ROOT, "keyword.operator.math.sql"])));
    assert_eq!(selected(Cql, "// 2", "comment"), ["// 2"]);
}

#[test]
fn with_introduces_cql_options_and_sql_relations() {
    let cql = "CREATE TABLE t (k int PRIMARY KEY) WITH /* option */ COMPACT STORAGE";
    assert!(selected(Cql, cql, "keyword").contains(&"COMPACT"));
    let sql = "WITH compact AS (SELECT 1) SELECT * FROM compact";
    assert_eq!(selected(Sql, sql, "type"), ["compact", "compact"]);
}

#[test]
fn zed_keeps_identifier_and_literal_layers_in_query_order() {
    assert_eq!(
        captures(Sql, "SELECT COUNT(t.key) AS n FROM data t WHERE t.id>=23;"),
        [
            ("SELECT", "keyword"),
            ("COUNT", "variable"),
            ("COUNT", "type"),
            ("COUNT", "function.call"),
            ("(", "punctuation.bracket"),
            ("t", "variable"),
            ("t", "type"),
            (".", "punctuation.delimiter"),
            ("key", "variable"),
            ("key", "property"),
            (")", "punctuation.bracket"),
            ("AS", "keyword"),
            ("n", "variable"),
            ("FROM", "keyword"),
            ("data", "variable"),
            ("data", "type"),
            ("t", "variable"),
            ("t", "type"),
            ("WHERE", "keyword"),
            ("t", "variable"),
            ("t", "type"),
            (".", "punctuation.delimiter"),
            ("id", "variable"),
            ("id", "property"),
            (">=", "operator"),
            ("23", "string"),
            ("23", "number"),
            (";", "punctuation.delimiter"),
        ]
    );
}

#[test]
fn vscode_uses_distinct_scopes_for_ddl_phrases_and_scalar_expressions() {
    let create = "meta.create.sql";
    let dml = "keyword.other.DML.sql";
    assert_eq!(
        stacks(Sql, "CREATE TABLE t (id INT PRIMARY KEY);"),
        [
            ("CREATE", vec![ROOT, create, "keyword.other.create.sql"]),
            (" ", vec![ROOT, create]),
            ("TABLE", vec![ROOT, create, "keyword.other.sql"]),
            (" ", vec![ROOT, create]),
            ("t", vec![ROOT, create, "entity.name.function.sql"]),
            (" (id ", vec![ROOT]),
            ("INT", vec![ROOT, "storage.type.sql"]),
            (" ", vec![ROOT]),
            ("PRIMARY KEY", vec![ROOT, "storage.modifier.sql"]),
            (");", vec![ROOT]),
        ]
    );
    assert_eq!(
        stacks(Sql, "SELECT COUNT(*) FROM t ORDER BY t.id;"),
        [
            ("SELECT", vec![ROOT, dml]),
            (" ", vec![ROOT]),
            ("COUNT", vec![ROOT, "support.function.aggregate.sql"]),
            ("(", vec![ROOT]),
            ("*", vec![ROOT, "keyword.operator.star.sql"]),
            (") ", vec![ROOT]),
            ("FROM", vec![ROOT, dml]),
            (" t ", vec![ROOT]),
            ("ORDER BY", vec![ROOT, dml]),
            (" ", vec![ROOT]),
            ("t", vec![ROOT, "constant.other.database-name.sql"]),
            (".", vec![ROOT]),
            ("id", vec![ROOT, "constant.other.table-name.sql"]),
            (";", vec![ROOT]),
        ]
    );
}

#[test]
fn multiword_clauses_preserve_case_spacing_and_qualified_keywords() {
    let text = "SeLeCt t.Order FrOm t LeFt\tOUTER  join q ON t.id Is  NoT\tNULL OrDeR By t.id";
    super::check_prefixes(Sql, text);
    let names = captures(Sql, text);
    for item in [
        ("Order", "property"),
        ("OUTER", "keyword"),
        ("NoT", "keyword.operator"),
        ("NULL", "constant.builtin"),
        ("By", "keyword.operator"),
    ] {
        assert!(names.contains(&item), "{item:?}");
    }
    let runs = stacks(Sql, text);
    let dml = "keyword.other.DML.sql";
    assert!(runs.contains(&("LeFt\tOUTER  join", vec![ROOT, dml])));
    assert!(runs.contains(&(
        "Is  NoT\tNULL",
        vec![ROOT, "keyword.other.DDL.create.II.sql"]
    )));
    assert!(runs.contains(&("OrDeR By", vec![ROOT, dml])));
}

#[test]
fn builtin_names_keep_their_column_role_outside_calls() {
    let sql = "SELECT read_parquet, count FROM read_parquet('logs.parquet')";
    assert_eq!(selected(DuckDb, sql, "property"), ["read_parquet", "count"]);
    assert_eq!(selected(DuckDb, sql, "function.call"), ["read_parquet"]);
    let calls: Vec<_> = stacks(DuckDb, sql)
        .into_iter()
        .filter(|(_, scopes)| scopes.iter().any(|s| s.starts_with("support.function.")))
        .collect();
    assert_eq!(
        calls,
        [("read_parquet", vec![ROOT, "support.function.rowset.sql"])]
    );
}

#[test]
fn soft_names_calls_casts_and_column_lists_use_their_sql_positions() {
    let source =
        "INSERT INTO db.t (key, name, type) SELECT CAST(x AS INT), left(name, 2), sum FROM src";
    assert_eq!(selected(Sql, source, "function.call"), ["CAST", "left"]);
    assert_eq!(
        selected(Sql, source, "property"),
        ["key", "name", "type", "x", "name", "sum"]
    );
    assert_eq!(selected(Sql, source, "type.builtin"), ["INT"]);
    let source = "SELECT data, key, comment, role FROM names WHERE type = 'admin'";
    assert_eq!(
        selected(Sql, source, "property"),
        ["data", "key", "comment", "role", "type"]
    );
    assert_eq!(
        selected(
            Sql,
            "select CAST(CAST(k AS TEXT) AS INT) as key",
            "type.builtin"
        ),
        ["TEXT", "INT"]
    );
}

#[test]
fn comments_can_nest_only_in_the_corresponding_dialects() {
    let src = "/* a /* b */ c */";
    assert_eq!(selected(PostgreSql, src, "comment"), [src]);
    assert_eq!(selected(MySql, src, "comment"), ["/* a /* b */"]);
    let block = "comment.block";
    let mark = "punctuation.definition.comment.sql";
    assert_eq!(
        stacks(TSql, src),
        [
            ("/*", vec![ROOT, block, mark]),
            (" a ", vec![ROOT, block]),
            ("/*", vec![ROOT, block, block, mark]),
            (" b ", vec![ROOT, block, block]),
            ("*/", vec![ROOT, block, block, mark]),
            (" c ", vec![ROOT, block]),
            ("*/", vec![ROOT, block, mark]),
        ]
    );
}

#[test]
fn postgres_dollar_strings_and_procedure_bodies_have_different_boundaries() {
    let src = r#"SELECT data #>> '{x,y}', $tag$-- 'ignored' $other$ $tag$, E'can\'t', $2::int;"#;
    assert_eq!(
        selected(PostgreSql, src, "string"),
        ["'{x,y}'", "$tag$-- 'ignored' $other$ $tag$", r"E'can\'t'"]
    );
    assert_eq!(selected(PostgreSql, src, "operator"), ["#>>", "::"]);
    assert_eq!(selected(PostgreSql, src, "parameter"), ["$2"]);
    let body = "CREATE FUNCTION f() RETURNS int AS $fn$BEGIN RETURN $1; END;$fn$ LANGUAGE plpgsql;";
    assert!(captures(PostgreSql, body).contains(&("RETURN", "keyword")));
    assert!(captures(PostgreSql, body).contains(&("plpgsql", "variable")));
    assert!(stacks(PostgreSql, body).contains(&(
        "$1",
        vec![ROOT, "string.quoted.single.sql", ROOT, "text.variable"]
    )));
    assert_eq!(
        selected(
            PostgreSql,
            "CREATE FUNCTION f() RETURNS int AS $$return 42$$ LANGUAGE plpythonu;",
            "string"
        ),
        ["$$return 42$$"]
    );
    assert_eq!(
        selected(PostgreSql, "DO $α$BEGIN SELECT $$嵌套$$; END;$α$", "string"),
        ["$$嵌套$$"]
    );
}

#[test]
fn mysql_declarations_and_assignment_targets_use_distinct_name_roles() {
    let src = "CREATE TABLE t (engine INT) ENGINE /* storage */ = MyISAM;
        CREATE PROCEDURE p(IN a INT, OUT `b` INT, INOUT c INT) BEGIN SELECT engine FROM t; END;";
    assert_eq!(selected(MySql, src, "property"), ["engine", "engine"]);
    let src = "INSERT INTO t VALUES (?) ON DUPLICATE KEY /* upsert */ UPDATE engine = @n;
        UPDATE t SET engine = @@port";
    assert_eq!(selected(MySql, src, "type"), ["t", "t"]);
    assert_eq!(selected(MySql, src, "property"), ["engine", "engine"]);
    assert_eq!(selected(MySql, src, "parameter"), ["?"]);
    for name in ["@n", "@@port"] {
        assert!(captures(MySql, src).contains(&(name, "variable")));
        assert!(stacks(MySql, src).contains(&(name, vec![ROOT, "text.variable"])));
    }
}

#[test]
fn sqlite_conflict_clauses_preserve_expression_roles() {
    let src = "UPDATE OR /* conflict */ REPLACE t SET title = replace(title, 'a', 'b')
        WHERE x OR y; SELECT title COLLATE custom FROM t";
    assert_eq!(selected(Sqlite, src, "type"), ["t", "replace", "t"]);
    assert_eq!(selected(Sqlite, src, "function.call"), ["replace"]);
    assert_eq!(
        selected(Sqlite, src, "property"),
        ["title", "title", "x", "y", "title"]
    );
    assert!(selected(Sqlite, src, "variable").contains(&"custom"));
    assert!(selected(Sqlite, src, "keyword").contains(&"OR"));
    assert!(selected(Sqlite, src, "keyword.operator").contains(&"OR"));
}

#[test]
fn mysql_client_delimiters_and_comment_introducers_do_not_swallow_arithmetic() {
    let src = "DELIMITER //\r\nCREATE PROCEDURE p() BEGIN SELECT 'a//', 1--2; END//\r\nDELIMITER ;\r\n# 注释\r\n-- comment\r\n";
    assert_eq!(selected(MySql, src, "comment"), ["# 注释", "-- comment"]);
    assert_eq!(selected(MySql, src, "operator"), ["-", "-"]);
    assert_eq!(selected(MySql, src, "string"), ["'a//'", "1", "2"]);
    assert_eq!(
        selected(MySql, src, "punctuation.delimiter"),
        ["//", ",", ";", "//", ";"]
    );
    assert_eq!(
        selected(MySql, "select `a``b`, \"text\"", "property"),
        ["`a``b`"]
    );
    assert_eq!(selected(MySql, "select \"text\"", "string"), ["\"text\""]);
    assert_eq!(
        selected(PostgreSql, "select \"text\"", "property"),
        ["\"text\""]
    );
}

#[test]
fn sqlite_binds_named_and_numbered_markers_while_duckdb_keeps_lists() {
    let src = "SELECT [x], ?1, $foo, @bar, :baz, ?, X'1234';";
    assert_eq!(
        selected(Sqlite, src, "parameter"),
        ["?1", "$foo", "@bar", ":baz", "?"]
    );
    assert_eq!(selected(Sqlite, src, "property"), ["[x]"]);
    assert_eq!(selected(Sqlite, src, "string"), ["X'1234'"]);
    let query = "SELECT [x, y], 5 // 2 FROM read_csv('data') WHERE k=$name";
    assert_eq!(
        selected(DuckDb, query, "punctuation.bracket"),
        ["[", "]", "(", ")"]
    );
    assert_eq!(selected(DuckDb, query, "operator"), ["//", "="]);
    assert_eq!(selected(DuckDb, query, "function.call"), ["read_csv"]);
    assert_eq!(selected(DuckDb, query, "parameter"), ["$name"]);
}

#[test]
fn tsql_bracket_escapes_batch_separators_and_namespaces() {
    let bracket = "text.bracketed";
    assert_eq!(
        stacks(TSql, "[a]]b]"),
        [
            (
                "[",
                vec![ROOT, bracket, "punctuation.definition.bracket.begin.sql"]
            ),
            ("a", vec![ROOT, bracket]),
            ("]]", vec![ROOT, bracket, "constant.character.bracket.sql"]),
            ("b", vec![ROOT, bracket]),
            (
                "]",
                vec![ROOT, bracket, "punctuation.definition.bracket.end.sql"]
            ),
        ]
    );
    let src = "SELECT @@ROWCOUNT, N'a''b' FROM ##items WHERE id=@id;\r\nGO 2";
    assert!(
        stacks(TSql, src).contains(&("@@ROWCOUNT", vec![ROOT, "support.function.globalvar.sql"]))
    );
    assert_eq!(selected(TSql, src, "type"), ["##items"]);
    assert_eq!(selected(TSql, src, "parameter"), ["@id"]);
    assert_eq!(selected(TSql, src, "string"), ["N'a''b'", "2"]);
    assert!(captures(TSql, src).contains(&("GO", "keyword")));
}

#[test]
fn derived_table_aliases_and_their_columns_are_not_calls_or_fields() {
    let src = "SELECT a + b AS total FROM (VALUES ((1 + 2), 3)) AS [pair]([a], key) \
               JOIN (SELECT y FROM s) u(z) ON u.z = b;";
    assert_eq!(selected(TSql, src, "type"), ["[pair]", "s", "u", "u"]);
    assert_eq!(selected(TSql, src, "property"), ["a", "b", "y", "z", "b"]);
    assert!(selected(TSql, src, "function.call").is_empty());
    let vars = selected(TSql, src, "variable");
    for name in ["total", "[a]", "key", "z"] {
        assert!(vars.contains(&name), "{name}");
    }
    super::check_prefixes(TSql, src);
}

#[test]
fn oracle_local_names_and_sql_fields_share_a_block() {
    let src = "DECLARE\r\n\tFUNCTION \"amount\"(p IN NUMBER) RETURN NUMBER IS\r\n    fee NUMBER;\r\n\
               BEGIN SELECT cost INTO fee FROM rates WHERE rate_id = 1;\r\n\
               IF fee < p THEN fee := fee + rec.surcharge; END IF;\r\n\
               RETURN fee; END \"amount\";\r\nBEGIN emit(p => 1); END;\r\n/\r\nSELECT fee FROM rates;";
    assert_eq!(
        selected(PlSql, src, "property"),
        ["cost", "rate_id", "surcharge", "fee"]
    );
    assert_eq!(
        selected(PlSql, src, "type"),
        ["\"amount\"", "rates", "rec", "\"amount\"", "emit", "rates"]
    );
    let root = "source.plsql.oracle";
    let routine = "meta.procedure.oracle";
    let runs = stacks(PlSql, src);
    assert!(runs.contains(&("\t", vec![root, routine])));
    assert!(runs.contains(&("FUNCTION", vec![root, routine, "keyword.other.oracle"])));
    assert!(runs.contains(&("amount", vec![root, routine, "entity.name.function.oracle"])));
    let condition = "BEGIN IF CASE WHEN ok THEN TRUE ELSE FALSE END THEN NULL; END IF; END;";
    assert!(selected(PlSql, condition, "type").is_empty());
    assert_eq!(
        selected(PlSql, condition, "keyword")
            .iter()
            .filter(|&&s| s == "THEN")
            .count(),
        2
    );
    super::check_prefixes(PlSql, src);
}

#[test]
fn oracle_package_members_keep_the_qualifier_and_call_boundaries() {
    let src = "BEGIN sys.dbms_output.put_line('ok'); UTL_FILE.FOPEN('a'); HTP.p('x'); DBMS_OUTPUT.NEW_LINE; customer.put_line('x'); END;";
    let runs = stacks(PlSql, src);
    let package = ["source.plsql.oracle", "support.function.oracle"];
    for name in ["dbms_output.", "UTL_FILE.", "HTP.", "DBMS_OUTPUT."] {
        assert!(runs.contains(&(name, package.to_vec())), "{name}");
    }
    for name in ["put_line", "FOPEN", "p", "NEW_LINE"] {
        assert!(
            runs.iter().any(|(text, stack)| *text == name
                && stack
                    == &[
                        "source.plsql.oracle",
                        "support.function.oracle",
                        "support.class.oracle",
                    ]),
            "{name}"
        );
    }
    assert!(runs.contains(&(
        "put_line",
        vec![package[0], "support.function.user-defined.oracle"]
    )));
    assert_eq!(
        selected(PlSql, src, "function.call"),
        ["put_line", "FOPEN", "p", "put_line"]
    );
    assert!(selected(PlSql, src, "property").contains(&"NEW_LINE"));
    let table = "SELECT * FROM dbms_data.records;";
    assert!(
        !stacks(PlSql, table)
            .iter()
            .any(|(_, stack)| stack.contains(&package[1]))
    );
    super::check_prefixes(PlSql, src);
}

#[test]
fn oracle_block_terminators_do_not_change_division() {
    let src = "BEGIN IF ok THEN n := x / 2; END IF; END;\r\n  / \r\n";
    let runs = stacks(PlSql, src);
    let root = "source.plsql.oracle";
    assert!(runs.contains(&("END IF", vec![root, "keyword.control.oracle"])));
    assert!(runs.contains(&("END", vec![root, "keyword.other.oracle"])));
    assert_eq!(
        runs.iter()
            .filter(|(_, scopes)| scopes.ends_with(&["keyword.operator.oracle"]))
            .filter(|(text, _)| *text == "/")
            .count(),
        1
    );
    assert!(
        runs.iter()
            .any(|(text, scopes)| text.trim() == "/" && scopes == &[root])
    );
    assert_eq!(
        selected(PlSql, src, "operator")
            .iter()
            .filter(|t| **t == "/")
            .count(),
        2
    );
}

#[test]
fn oracle_alternative_quotes_are_paired_and_preserve_bind_scopes() {
    let src = "BEGIN :new.note := q'[a'b]'; :id := NQ'αhi'α'; END;";
    assert_eq!(selected(PlSql, src, "string"), ["q'[a'b]'", "NQ'αhi'α'"]);
    assert_eq!(selected(PlSql, src, "parameter"), [":id"]);
    let root = "source.plsql.oracle";
    let runs = stacks(PlSql, src);
    assert!(runs.contains(&(":new", vec![root, "variable.trigger.oracle"])));
    assert!(runs.contains(&("q'[a'b]'", vec![root, "string.quoted.single.oracle"])));
    assert!(runs.contains(&(":=", vec![root, "keyword.operator.oracle"])));
}

#[test]
fn bigquery_raw_bytes_and_triple_quoted_values_can_contain_comment_markers() {
    let src = "SELECT rb'''first\n# second''', @name FROM `proj.dataset.tbl`; # note";
    assert_eq!(
        selected(BigQuery, src, "string"),
        ["rb'''first\n# second'''"]
    );
    assert_eq!(selected(BigQuery, src, "type"), ["`proj.dataset.tbl`"]);
    assert_eq!(selected(BigQuery, src, "comment"), ["# note"]);
    assert_eq!(selected(BigQuery, src, "parameter"), ["@name"]);
    let root = "source.sql-bigquery";
    assert!(stacks(BigQuery, src).contains(&(
        "proj.dataset.tbl",
        vec![
            root,
            "meta.create.from.sql",
            "entity.name.function.table.standard.sql"
        ]
    )));
    assert!(stacks(BigQuery, src).contains(&(
        "#",
        vec![
            root,
            "comment.line.number-sign.sql",
            "punctuation.definition.comment.sql"
        ]
    )));
}

#[test]
fn bigquery_sources_end_before_arguments_and_keep_range_aliases() {
    let src = "SELECT y AS result FROM UNNEST(ARRAY(SELECT x FROM logs.items)) AS y";
    let table = vec![
        "source.sql-bigquery",
        "meta.create.from.sql",
        "entity.name.function.table.standard.sql",
    ];
    let runs = stacks(BigQuery, src);
    assert!(runs.contains(&("UNNEST", table.clone())));
    assert!(runs.contains(&("logs.items", table)));
    assert_eq!(
        selected(BigQuery, src, "type"),
        ["UNNEST", "ARRAY", "logs", "items", "y"]
    );
    assert_eq!(
        selected(BigQuery, src, "function.call"),
        ["UNNEST", "ARRAY"]
    );
    let indices = stacks(
        BigQuery,
        "SELECT a[SAFE_ORDINAL(1)], b[OFFSET(0)] LIMIT 1 OFFSET 2",
    );
    let scope = "support.function.aggregate.sql.array";
    let names: Vec<_> = indices
        .iter()
        .filter_map(|(word, stack)| stack.ends_with(&[scope]).then_some(*word))
        .collect();
    assert_eq!(names, ["SAFE_ORDINAL", "OFFSET"]);
}

#[test]
fn bigquery_regex_scopes_are_limited_to_pattern_arguments() {
    let src = r#"SELECT REGEXP_REPLACE(REGEXP_EXTRACT(x, r'\d+'), R"(\w+)雪", r'\1'), r'\s'"#;
    super::check_prefixes(BigQuery, src);
    let escapes: Vec<_> = stacks(BigQuery, src)
        .into_iter()
        .filter_map(|(text, stack)| {
            stack
                .ends_with(&[
                    "meta.regex.sql",
                    "string.regexp.sql",
                    "constant.character.escape.sql",
                ])
                .then_some(text)
        })
        .collect();
    assert_eq!(escapes, [r"\d", r"\w"]);
    assert_eq!(
        selected(BigQuery, src, "string"),
        [r"r'\d+'", r#"R"(\w+)雪""#, r"r'\1'", r"r'\s'"]
    );
}

#[test]
fn snowflake_distinguishes_paths_bindings_and_assignment_targets() {
    let src =
        "-- threshold\nSET alarm = :minimum; UPDATE probes SET reading = :payload:time::NUMBER;";
    assert_eq!(selected(Snowflake, src, "type"), ["alarm", "probes"]);
    assert_eq!(selected(Snowflake, src, "property"), ["reading", "time"]);
    assert_eq!(
        selected(Snowflake, src, "parameter"),
        [":minimum", ":payload"]
    );
    assert_eq!(selected(Snowflake, src, "operator"), ["=", "=", "::"]);
    let src = r#"SELECT f.value:"時刻", parse_json($1):limit FROM TABLE(FLATTEN(INPUT => :items, OUTER => TRUE)) f"#;
    super::check_prefixes(Snowflake, src);
    assert_eq!(selected(Snowflake, src, "parameter"), ["$1", ":items"]);
    assert_eq!(
        selected(Snowflake, src, "property"),
        ["value", "\"時刻\"", "limit"]
    );
    let variables: Vec<_> = stacks(Snowflake, src)
        .into_iter()
        .filter_map(|(text, scopes)| scopes.ends_with(&["text.variable"]).then_some(text))
        .collect();
    assert_eq!(variables, ["$1", ":items"]);
}

#[test]
fn snowflake_stages_and_cassandra_collections_preserve_their_dialects() {
    let src = "SELECT $1, $region, :input FROM @stage/path QUALIFY row_number() over()=1;";
    assert_eq!(
        selected(Snowflake, src, "parameter"),
        ["$1", "$region", ":input"]
    );
    assert!(captures(Snowflake, src).contains(&("@stage", "type")));
    assert!(captures(Snowflake, src).contains(&("QUALIFY", "keyword")));
    let src = "CREATE TABLE t (id uuid, tags map<text, set<int>>); UPDATE t SET tags = ?;";
    assert_eq!(
        selected(Cql, src, "type"),
        ["uuid", "map", "text", "set", "int"]
    );
    assert!(captures(Cql, src).contains(&("SET", "keyword")));
    let id = "2e4b14a0-1234-11ea-8d71-362b9e155667";
    assert_eq!(captures(Cql, id), [(id, "number")]);
    assert_eq!(
        selected(Cql, "SELECT now() FROM users; // comment", "comment"),
        ["// comment"]
    );
}

#[test]
fn truncated_delimiters_keep_utf8_coordinates_and_balanced_stacks() {
    super::check_prefixes(
        PostgreSql,
        "DO $tag$BEGIN /* α /* β */\r\nSELECT '𐌂'; END;$tag$",
    );
    super::check_prefixes(MySql, "DELIMITER $$\nSELECT '雪\\'冰', `表`$$");
    super::check_prefixes(PlSql, "select q'雪中'雪' from dual");
    super::check_prefixes(BigQuery, "select rb'''🦀\nα''' from `p.q`");
    super::check_prefixes(TSql, "SELECT [猫]]狗], N'💡' FROM #t");
}

#[test]
fn conflict_updates_and_normal_updates_have_different_table_positions() {
    let src = "INSERT INTO stock VALUES (4, 2) ON CONFLICT (id) DO UPDATE SET qty = 3; UPDATE stock SET qty = 4;";
    for names in [
        captures(Sql, src),
        captures(PostgreSql, src),
        captures(Sqlite, src),
    ] {
        assert_eq!(
            names.iter().filter(|t| **t == ("SET", "keyword")).count(),
            2
        );
        assert!(names.contains(&("stock", "type")));
    }
    assert_eq!(
        stacks(Sql, src)
            .iter()
            .filter(|(t, s)| *t == "SET" && s.ends_with(&["keyword.other.DML.sql"]))
            .count(),
        2
    );
}

#[test]
fn package_body_can_start_with_a_nested_routine() {
    let src = "CREATE OR REPLACE PACKAGE BODY shipping.rates AS\n  PROCEDURE clear_fee IS\n  BEGIN NULL; END clear_fee;\nEND rates;";
    let names = captures(PlSql, src);
    for word in ["BODY", "PROCEDURE"] {
        assert!(names.contains(&(word, "keyword")), "{word}");
    }
    let tokens = stacks(PlSql, src);
    assert!(tokens.iter().any(|(w, s)| *w == "shipping.rates"
        && s.ends_with(&["meta.package.oracle", "entity.name.type.oracle"])));
    assert!(tokens.iter().any(|(w, s)| *w == "clear_fee"
        && s.ends_with(&["meta.procedure.oracle", "entity.name.function.oracle"])));
    super::check_prefixes(PlSql, src);
}

#[test]
fn type_definitions_do_not_introduce_column_aliases() {
    let source =
        r#"CREATE TYPE app."shade" AS ENUM ('red', 'blue'); SELECT shade AS enum FROM paint;"#;
    assert_eq!(selected(Sql, source, "type.builtin"), ["ENUM"]);
    assert_eq!(selected(PostgreSql, source, "type.builtin"), ["ENUM"]);
    assert_eq!(
        selected(DuckDb, "CREATE TYPE tint AS ENUM ('grey')", "type.builtin"),
        ["ENUM"]
    );
    let roles = stacks(Sql, source);
    assert!(roles.contains(&("ENUM", vec![ROOT, "storage.type.sql"])));
    assert!(!roles.contains(&("enum", vec![ROOT, "storage.type.sql"])));
}
