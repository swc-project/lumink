//! VS Code's bundled sql.tmLanguage.json (vscode-mssql 684648ee).
//! Dialect-specific overrides follow shinichi-takii/vscode-language-sql-bigquery
//! (23d70848) and the Oracle PL/SQL TextMate grammar (Shiki b4523fe9).

use super::{Ddl, Function, Keyword, Op, Part, Quote, SqlDialect};
use crate::projection::Scopes;

pub(super) fn root(lang: SqlDialect) -> Scopes {
    match lang {
        SqlDialect::BigQuery => &["source.sql-bigquery"],
        SqlDialect::PlSql => &["source.plsql.oracle"],
        _ => &["source.sql"],
    }
}

pub(super) fn vscode(lang: SqlDialect, part: Part) -> Scopes {
    if lang == SqlDialect::PlSql {
        return oracle(part);
    }
    if lang == SqlDialect::BigQuery {
        return bigquery(part);
    }
    sql(part)
}

fn sql(part: Part) -> Scopes {
    use Part::*;
    match part {
        LeadingSpace => &["punctuation.whitespace.comment.leading.sql"],
        LineComment(b'#') => &["comment.line.number-sign.sql"],
        LineComment(_) => &["comment.line.double-dash.sql"],
        BlockComment | NestedComment => &["comment.block"],
        CommentMark => &["punctuation.definition.comment.sql"],
        Quoted(Quote::Regex, _) | RegexBody => &[],
        Quoted(Quote::Single | Quote::Dollar, _) | Embedded => &["string.quoted.single.sql"],
        Quoted(Quote::Double, _) => &["string.quoted.double.sql"],
        Quoted(Quote::Backtick, _) => &["string.quoted.other.backtick.sql"],
        Quoted(Quote::Bracket, _) => &["text.bracketed"],
        QuoteMark(Quote::Bracket, true) => &["punctuation.definition.bracket.begin.sql"],
        QuoteMark(Quote::Bracket, false) => &["punctuation.definition.bracket.end.sql"],
        QuoteMark(_, true) => &["punctuation.definition.string.begin.sql"],
        QuoteMark(_, false) => &["punctuation.definition.string.end.sql"],
        Escape(Quote::Bracket) => &["constant.character.bracket.sql"],
        Escape(_) => &["constant.character.escape.sql"],
        EmbeddedSql => &["source.sql"],
        Global(f) => function(f),
        Parameter | SessionVariable | Trigger => &["text.variable"],
        Number => &["constant.numeric.sql"],
        Boolean | Variable => &["keyword.other.sql"],
        Null => &["keyword.other.DDL.create.II.sql"],
        Qualifier => &["constant.other.database-name.sql"],
        Qualified => &["constant.other.table-name.sql"],
        Call(Some(f)) => function(f),
        Builtin => &["storage.type.sql"],
        Statement(Ddl::Create) => &["meta.create.sql"],
        Statement(Ddl::Alter) => &["meta.alter.sql"],
        Statement(Ddl::Drop) => &["meta.drop.sql"],
        Command => &["keyword.other.create.sql"],
        Definition => &["entity.name.function.sql"],
        Keyword(category) => keyword(category),
        Operator(Op::Star) => &["keyword.operator.star.sql"],
        Operator(Op::Math) => &["keyword.operator.math.sql"],
        Operator(Op::Compare) => &["keyword.operator.comparison.sql"],
        Operator(Op::Concat) => &["keyword.operator.concatenator.sql"],
        Operator(Op::Other) => &["keyword.operator.sql"],
        EmptyParens => &["meta.block.sql"],
        Paren(true) => &["punctuation.section.scope.begin.sql"],
        Paren(false) => &["punctuation.section.scope.end.sql"],
        From | TablePath | NumericLiteral | Identifier | Object | Field | Word | WordOperator
        | Call(None) | Bracket(_) | Delimiter(_) | NullWord | Package | PackageField
        | PackageCall | Execute | LocalRoutine | PackageHeader | PackageName => &[],
    }
}

fn keyword(role: Keyword) -> Scopes {
    match role {
        Keyword::Dml | Keyword::Join => &["keyword.other.DML.sql"],
        Keyword::Values => &["keyword.other.DML.II.sql"],
        Keyword::Nullability => &["keyword.other.DDL.create.II.sql"],
        Keyword::Transaction => &["keyword.other.LUW.sql"],
        Keyword::Authorization => &["keyword.other.authorization.sql"],
        Keyword::Membership => &["keyword.other.data-integrity.sql"],
        Keyword::Alias => &["keyword.other.alias.sql"],
        Keyword::Order => &["keyword.other.order.sql"],
        Keyword::Modifier => &["storage.modifier.sql"],
        Keyword::ArrayIndex | Keyword::Control | Keyword::Other => &["keyword.other.sql"],
    }
}

fn function(f: Function) -> Scopes {
    match f {
        Function::Aggregate => &["support.function.aggregate.sql"],
        Function::Analytic => &["support.function.analytic.sql"],
        Function::Bit => &["support.function.bitmanipulation.sql"],
        Function::Cast => &["support.function.conversion.sql"],
        Function::Collation => &["support.function.collation.sql"],
        Function::Cryptographic => &["support.function.cryptographic.sql"],
        Function::Cursor => &["support.function.cursor.sql"],
        Function::DateTime => &["support.function.datetime.sql"],
        Function::DataType => &["support.function.datatype.sql"],
        Function::Expression => &["support.function.expression.sql"],
        Function::GlobalVar => &["support.function.globalvar.sql"],
        Function::Json => &["support.function.json.sql"],
        Function::Logical => &["support.function.logical.sql"],
        Function::Math => &["support.function.mathematical.sql"],
        Function::Metadata => &["support.function.metadata.sql"],
        Function::Ranking => &["support.function.ranking.sql"],
        Function::Rowset => &["support.function.rowset.sql"],
        Function::Security => &["support.function.security.sql"],
        Function::String => &["support.function.string.sql"],
        Function::System => &["support.function.system.sql"],
        Function::TextImage => &["support.function.textimage.sql"],
        Function::Vector => &["support.function.vector.sql"],
        Function::Other => &["support.function.sql"],
    }
}

fn oracle(part: Part) -> Scopes {
    match part {
        Part::LineComment(b'r') => &["comment.line.sqlplus.oracle"],
        Part::LineComment(b'p') => &["comment.line.sqlplus-prompt.oracle"],
        Part::LineComment(_) => &["comment.line.double-dash.oracle"],
        Part::BlockComment => &["comment.block.oracle"],
        Part::Quoted(Quote::Double, _) => &["string.quoted.double.oracle"],
        Part::Quoted(..) => &["string.quoted.single.oracle"],
        Part::Number => &["constant.numeric.oracle"],
        Part::Boolean | Part::Null => &["constant.language.oracle"],
        Part::Variable => &["variable.language.oracle"],
        Part::Parameter => &["variable.parameter.oracle"],
        Part::Trigger => &["variable.trigger.oracle"],
        Part::Builtin => &["storage.type.oracle"],
        Part::Statement(Ddl::Create) => &["meta.create.oracle"],
        Part::LocalRoutine => &["meta.procedure.oracle"],
        Part::PackageHeader => &["meta.package.oracle"],
        Part::PackageName => &["entity.name.type.oracle"],
        Part::Definition => &["entity.name.function.oracle"],
        Part::Keyword(Keyword::Control) => &["keyword.control.oracle"],
        Part::Keyword(Keyword::Dml | Keyword::Join | Keyword::Values) => {
            &["keyword.other.sql.oracle"]
        }
        Part::Keyword(_) | Part::Command => &["keyword.other.oracle"],
        Part::Operator(_) => &["keyword.operator.oracle"],
        Part::Call(Some(Function::Aggregate)) => &["support.function.builtin.aggregate.oracle"],
        Part::Call(Some(Function::String)) => &["support.function.builtin.char.oracle"],
        Part::Call(Some(Function::Math)) => &["support.function.builtin.math.oracle"],
        Part::Call(Some(Function::DateTime)) => &["support.function.builtin.date.oracle"],
        Part::Call(Some(Function::Cast)) => &["support.function.builtin.convert.oracle"],
        Part::Call(Some(_)) | Part::Package => &["support.function.oracle"],
        Part::PackageCall | Part::PackageField => &["support.class.oracle"],
        Part::Call(None) => &["support.function.user-defined.oracle"],
        _ => &[],
    }
}

fn bigquery(part: Part) -> Scopes {
    match part {
        Part::BlockComment => &["comment.block.c"],
        Part::From => &["meta.create.from.sql"],
        Part::TablePath => &["entity.name.function.table.standard.sql"],
        Part::Quoted(Quote::Regex, _) => &["meta.regex.sql"],
        Part::QuoteMark(Quote::Regex, true) => &["storage.type.string.regex.begin.sql"],
        Part::QuoteMark(Quote::Regex, false) => &["storage.type.string.regex.end.sql"],
        Part::RegexBody => &["string.regexp.sql"],
        Part::Keyword(Keyword::ArrayIndex) => &["support.function.aggregate.sql.array"],
        Part::Null | Part::Keyword(Keyword::Dml) => &["keyword.other.select.sql"],
        Part::Keyword(Keyword::Join) => &["keyword.other.select.join.sql"],
        Part::Keyword(Keyword::Control) => &["keyword.other.case.sql"],
        Part::Keyword(Keyword::Membership | Keyword::Nullability) => {
            &["keyword.other.select.other.sql"]
        }
        Part::Call(Some(Function::Cast)) => &["support.function.cast.sql"],
        Part::Call(Some(Function::DateTime)) => &["support.function.date.sql"],
        Part::Call(Some(Function::Math)) => &["support.function.math.sql"],
        Part::Call(Some(Function::Ranking | Function::Analytic)) => {
            &["support.function.window.sql"]
        }
        Part::Call(Some(Function::Expression | Function::Logical)) => {
            &["support.function.conditional.sql"]
        }
        Part::Call(Some(Function::Other)) => &["support.function.scalar.sql"],
        Part::Delimiter(b',') => &["punctuation.separator.comma.sql"],
        Part::Delimiter(b'.') => &["punctuation.separator.period.sql"],
        Part::Delimiter(b';') => &["punctuation.terminator.statement.semicolon.sql"],
        Part::Paren(true) | Part::Bracket(b'(') => {
            &["punctuation.definition.section.bracket.round.begin.sql"]
        }
        Part::Paren(false) | Part::Bracket(b')') => {
            &["punctuation.definition.section.bracket.round.end.sql"]
        }
        Part::EmptyParens => &[],
        _ => sql(part),
    }
}
