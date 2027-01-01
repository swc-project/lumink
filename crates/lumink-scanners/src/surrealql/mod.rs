//! SurrealQL uses colons for keys, type annotations, records and namespaces.
//! Keep those roles distinct even when a projection only needs the outer span.

mod literals;
mod scan;
mod words;

use crate::projection::Scopes;
use scan::scan;

crate::languages! {
    /// SurrealDB queries and schema definitions in SurrealQL files.
    ///
    /// The scanner distinguishes record links, graph paths and query parameters.
    /// It doesn't resolve schema names or evaluate user-defined functions.
    struct SurrealQl => "surrealql";
}

// siteforge-io/surql-zed 0.0.2, languages/surql/highlights.scm (d279b59a).
crate::captures! {
    Comment => "comment",
    Operator => "operator",
    Keyword => "keyword",
    Type => "type",
    Function => "function",
    String => "string",
    Number => "number",
    Boolean => "boolean",
    Constant => "constant",
    Variable => "variable",
    Parameter => "attribute.special",
    Record => "variable.special",
    Property => "property",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
}

#[derive(Clone, Copy)]
enum Part<'s> {
    DashComment,
    SlashComment,
    HashComment,
    BlockComment,
    Keyword,
    Operator(&'s str),
    WordOperator,
    KeywordComponent,
    Is,
    IsNot,
    Path,
    Arrow,
    Identifier,
    Member,
    Function,
    Arguments,
    Parameter,
    Record,
    RecordName,
    RecordNumber,
    Object,
    Key,
    Assignment,
    Boolean,
    Void,
    Position,
    Literal,
    Distance,
    Filter,
    Tokenizer,
    TokenType,
    IndexType,
    Integer,
    Decimal,
    Duration,
    Version,
    String(u8),
    Escape,
    Regex,
    QuotedName,
    Annotation,
    TypeKeyword,
    TableKind,
    Type,
    TypeName,
    TypeBracket,
    TypeSeparator,
    Union,
    Bracket,
    Delimiter,
    ArrayComma,
}

fn zed(_: SurrealQl, part: Part<'_>) -> Option<Kind> {
    use Part::*;
    Some(match part {
        DashComment | SlashComment | HashComment | BlockComment => Kind::Comment,
        Keyword | KeywordComponent | TypeKeyword | TableKind | Position | Literal | Distance
        | TokenType => Kind::Keyword,
        Operator(_) | WordOperator | Is | IsNot | Path | Union => Kind::Operator,
        Identifier | Member | QuotedName => Kind::Variable,
        Function => Kind::Function,
        Parameter => Kind::Parameter,
        Record => Kind::Record,
        Key | Assignment => Kind::Property,
        String(_) | Regex => Kind::String,
        Integer | RecordNumber | Decimal | Duration | Version => Kind::Number,
        Boolean => Kind::Boolean,
        Void => Kind::Constant,
        Type | TypeName | IndexType => Kind::Type,
        Bracket | TypeBracket => Kind::Bracket,
        Delimiter | ArrayComma | TypeSeparator => Kind::Delimiter,
        Arrow | Arguments | RecordName | Object | Escape | Annotation | Filter | Tokenizer => {
            return None;
        }
    })
}

// surrealdb/surrealql-vsx 0.4.7, syntaxes/surrealql.tmLanguage.json (f51492a2).
fn root(_: SurrealQl) -> Scopes {
    &["source.surrealql"]
}

fn vscode(_: SurrealQl, part: Part<'_>) -> Scopes {
    use Part::*;
    match part {
        DashComment => &["comment.line.double-dash"],
        SlashComment => &["comment.line.double-slash"],
        HashComment => &["comment.line.number-sign"],
        BlockComment => &["comment.block.surrealql"],
        Keyword => &["keyword.control", "keyword.control.surrealql"],
        Operator(op) => operator(op),
        WordOperator => &["keyword.operator.word.surrealql"],
        Is => &["keyword.operator.is.surrealql"],
        IsNot => &["keyword.operator.is-not.surrealql"],
        Arrow => &["keyword.operator.arrow.surrealql"],
        Identifier => &["variable.other.surrealql"],
        Member => &["variable.other.property.surrealql"],
        Function => &["support.function"],
        Arguments => &["meta.function.arguments"],
        Parameter => &["variable.name"],
        RecordName | RecordNumber => &["entity.name.class"],
        Object => &["surrealql.block"],
        Key => &["meta.object-literal.key"],
        Boolean => &["constant.language.bool"],
        Void => &["constant.language.void"],
        Position => &["constant.language.positional"],
        Literal => &["constant.language.literal.surrealql"],
        Distance => &["support.constant.distance.surrealql"],
        Filter => &["support.constant.filter.surrealql"],
        Tokenizer => &["support.constant.analyzer-tokenizer.surrealql"],
        TokenType => &["support.constant.token-type.surrealql"],
        IndexType => &["constant.language.index-type.surrealql"],
        Integer => &["constant.numeric.int"],
        Decimal => &["constant.numeric.decimal"],
        Duration => &["constant.other"],
        Version => &["constant.numeric.version.surrealql"],
        String(b'"') => &["string.quoted.double"],
        String(_) => &["string.quoted.single"],
        Escape => &["constant.character.escape.surrealql"],
        Regex => &["string.regexp.surrealql"],
        QuotedName => &["support.type.property-name"],
        Annotation => &["meta.type.annotation.surrealql"],
        TypeKeyword => &["keyword.control.surrealql"],
        TypeName | TableKind => &["entity.name.type.surrealql"],
        TypeBracket => &["punctuation.definition.type.surrealql"],
        TypeSeparator => &["punctuation.separator.type.surrealql"],
        Union => &["keyword.operator.union.surrealql"],
        ArrayComma => &["punctuation.separator.array"],
        KeywordComponent | Path | Record | Assignment | Type | Bracket | Delimiter => &[],
    }
}

fn operator(op: &str) -> Scopes {
    match op {
        "->" | "<->" | "<-" | "<~" => &["keyword.operator.arrow.surrealql"],
        "..." | "…" => &["keyword.operator.flatten.surrealql"],
        ".." => &["keyword.operator.range.surrealql"],
        "&&" => &["keyword.operator.logical-and.surrealql"],
        "||" => &["keyword.operator.logical-or.surrealql"],
        "+?=" | "+=" | "-=" => &["keyword.operator.assignment.surrealql"],
        "!=" => &["keyword.operator.is-not.surrealql"],
        "=" => &["keyword.operator.is.surrealql"],
        "==" => &["keyword.operator.equal.surrealql"],
        "*=" => &["keyword.operator.all-equal.surrealql"],
        "?=" => &["keyword.operator.any-equal.surrealql"],
        "!" => &["keyword.operator.logical-not.surrealql"],
        "!~" => &["keyword.operator.fuzzy-inequal.surrealql"],
        "*~" => &["keyword.operator.fuzzy-all-equal.surrealql"],
        "?~" => &["keyword.operator.fuzzy-any-equal.surrealql"],
        "~" => &["keyword.operator.fuzzy-equal.surrealql"],
        "<=" => &["keyword.operator.less-or-equal.surrealql"],
        "<" => &["keyword.operator.less.surrealql"],
        ">=" => &["keyword.operator.more-or-equal.surrealql"],
        ">" => &["keyword.operator.more.surrealql"],
        "+" => &["keyword.operator.add.surrealql"],
        "-" => &["keyword.operator.subtract.surrealql"],
        "*" | "**" | "×" | "∙" => &["keyword.operator.multiply.surrealql"],
        // Preserve the extension's spelling for theme selectors.
        "/" | "÷" => &["keyword.operator.devide.surrealql"],
        "%" => &["keyword.operator.modulo.surrealql"],
        ".?" => &["keyword.operator.optional.surrealql"],
        "?:" => &["keyword.operator.either.surrealql"],
        "??" => &["keyword.operator.truthy.surrealql"],
        "∋" => &["keyword.operator.contains.surrealql"],
        "⊇" => &["keyword.operator.containsall.surrealql"],
        "⊃" => &["keyword.operator.containsany.surrealql"],
        "⊅" => &["keyword.operator.containsnone.surrealql"],
        "∌" => &["keyword.operator.containsnot.surrealql"],
        "⊆" => &["keyword.operator.allinside.surrealql"],
        "⊂" => &["keyword.operator.anyinside.surrealql"],
        "⊄" => &["keyword.operator.noneinside.surrealql"],
        "∉" => &["keyword.operator.notinside.surrealql"],
        "∈" => &["keyword.operator.inside.surrealql"],
        _ if op.starts_with('@') => &["keyword.operator.matches.surrealql"],
        _ if op.starts_with("<|") => &["keyword.operator.knn.surrealql"],
        _ => &[],
    }
}
