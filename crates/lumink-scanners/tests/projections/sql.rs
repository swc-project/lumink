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
