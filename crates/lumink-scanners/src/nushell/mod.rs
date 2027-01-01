//! Nushell expressions, pipelines and structured values.
//!
//! Vocabulary references: zed-extensions/nu 0.0.11, languages/nu/highlights.scm,
//! and nushell/vscode-nushell-lang 2.1.0, syntaxes/nushell.tmLanguage.json.

mod scan;
mod words;

use crate::projection::{Scopes, Sink};

crate::languages! {
    /// Lexical highlighting for Nushell scripts. Command classification uses the
    /// command position and built-in vocabulary without running or resolving code.
    struct Nushell => "nushell";
}

crate::captures! {
    Comment => "comment",
    Doc => "comment.doc",
    Directive => "keyword.directive",
    Keyword => "keyword",
    Conditional => "keyword.conditional",
    Repeat => "keyword.repeat",
    Exception => "keyword.exception",
    Definition => "keyword.function",
    Import => "keyword.import",
    Modifier => "keyword.modifier",
    Variable => "variable",
    Parameter => "variable.parameter",
    Special => "special",
    Namespace => "namespace",
    Constant => "constant",
    Property => "property",
    Attribute => "attribute",
    Function => "function",
    Builtin => "function.builtin",
    Type => "type",
    TypeDef => "type.definition",
    TypeEnum => "type.enum",
    Number => "number",
    Literal => "constant.builtin",
    String => "string",
    Escape => "constant.character.escape",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Punctuation => "punctuation.special",
    None => "none",
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Table,
    Parameters,
    Closure,
    Body,
    ModuleBody,
    Block,
    Parens,
    Interpolation,
    Binary,
    ListType,
    RecordType,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    Single,
    Double,
    Raw,
    InterpolatedSingle,
    InterpolatedDouble,
}

#[derive(Clone, Copy)]
enum Op {
    Pipe,
    Assignment,
    FlagValue,
    Comparison,
    Logical,
    Arithmetic,
    Bitwise,
    Range,
    Spread,
    Redirect,
    Arrow,
    ReturnType,
    External,
}

#[derive(Clone, Copy)]
enum Declaration {
    Binding,
    Definition,
    Extern,
    Alias,
    Module,
    Import,
    Type,
}

#[derive(Clone, Copy)]
enum Part {
    Group(Group),
    Begin(Group),
    End(Group),
    Comment,
    Doc,
    Shebang,
    Module,
    Declaration(Declaration),
    DeclarationWord(Declaration),
    BindingName,
    BindingColon,
    Attribute,
    At,
    Decorator,
    Variable,
    Reference,
    InternalVariable,
    Dollar,
    Name,
    Env,
    Input,
    Nu,
    Path,
    Member,
    Delimiter,
    Flag,
    DefinitionModifier,
    FlagPrefix,
    FlagName,
    Rest,
    Parameter,
    DefaultValue,
    Modifier,
    QuotedName,
    ImportPath,
    Namespace,
    ImportName,
    TypeName,
    Type,
    Generic,
    Conditional,
    Repeat,
    Exception,
    Loop,
    For,
    Command,
    BuiltinName,
    Head,
    Builtin,
    Keyword,
    UserCommand,
    External,
    Function,
    String(Quote),
    StringBegin(Quote),
    StringEnd(Quote),
    Content,
    Escape,
    Argument,
    Bare,
    Predicate,
    Bracket,
    Literal,
    Number,
    Digits,
    Unit,
    Separator,
    Punctuation,
    RecordEntry,
    Key,
    QuotedKey,
    Colon,
    Operator(Op),
}

fn scan(_: Nushell, source: &str, sink: &mut impl Sink<Part>) {
    scan::document(source, sink);
}

fn zed(_: Nushell, part: Part) -> Option<Kind> {
    use self::{Declaration as D, Group as G};
    use Part::*;
    Some(match part {
        Shebang => Kind::Directive,
        Comment => Kind::Comment,
        Doc => Kind::Doc,
        DeclarationWord(D::Binding | D::Type) | For | Keyword => Kind::Keyword,
        Conditional => Kind::Conditional,
        Repeat => Kind::Repeat,
        Exception => Kind::Exception,
        DeclarationWord(D::Definition) => Kind::Definition,
        DeclarationWord(D::Extern | D::Alias) | Modifier => Kind::Modifier,
        DeclarationWord(D::Module | D::Import) => Kind::Import,
        Variable => Kind::None,
        BindingName | Name => Kind::Variable,
        Env => Kind::Constant,
        Input => Kind::Special,
        Nu => Kind::Namespace,
        Member | Predicate | Unit | Parameter | Argument => Kind::Parameter,
        Key => Kind::Property,
        FlagName | Decorator => Kind::Attribute,
        Function | External | UserCommand | Head => Kind::Function,
        Builtin => Kind::Builtin,
        TypeName => Kind::TypeDef,
        Type => Kind::Type,
        Generic => Kind::TypeEnum,
        Group(G::Binary) | Digits => Kind::Number,
        Literal => Kind::Literal,
        String(Quote::InterpolatedSingle | Quote::InterpolatedDouble) => return None,
        String(_) | Content | Bare | QuotedName | QuotedKey => Kind::String,
        StringBegin(Quote::Raw) | StringEnd(Quote::Raw) => Kind::Punctuation,
        StringBegin(Quote::InterpolatedSingle | Quote::InterpolatedDouble)
        | StringEnd(Quote::InterpolatedSingle | Quote::InterpolatedDouble) => Kind::String,
        Escape => Kind::Escape,
        Operator(Op::ReturnType) | At | BindingColon | Colon | Punctuation | Dollar => {
            Kind::Punctuation
        }
        Delimiter | FlagPrefix | Rest | Operator(Op::External) => Kind::Delimiter,
        Operator(_) => Kind::Operator,
        Begin(G::Interpolation) | End(G::Interpolation) => Kind::Parameter,
        Begin(G::Closure) | End(G::Closure) => Kind::Operator,
        Begin(_) | End(_) | Bracket => Kind::Bracket,
        Group(_) | Module | Attribute | Declaration(_) | Reference | Path | InternalVariable
        | ImportPath | Separator | Command | BuiltinName | Loop | Number | RecordEntry
        | DefinitionModifier | Flag | DefaultValue | Namespace | ImportName | StringBegin(_)
        | StringEnd(_) => return None,
    })
}

fn root(_: Nushell) -> Scopes {
    &["source.nushell"]
}

fn vscode(_: Nushell, part: Part) -> Scopes {
    use self::{Declaration as D, Group as G};
    use Part::*;
    match part {
        Shebang | Comment => &["comment.nushell"],
        Attribute => &["meta.attribute.nushell"],
        At => &["punctuation.definition.decorator.nushell"],
        Decorator => &["entity.name.function.decorator.nushell"],
        Declaration(D::Binding) | ImportName => &["keyword.other.nushell"],
        Declaration(D::Definition | D::Extern) => &["storage.type.function.nushell"],
        Declaration(D::Alias) => &["storage.type.alias.nushell"],
        Module => &["meta.module.nushell"],
        Declaration(D::Module) => &["storage.type.module.nushell"],
        Declaration(D::Import) => &["keyword.control.import.nushell"],
        Namespace => &["entity.name.namespace.nushell"],
        Declaration(D::Type) => &["storage.type.type.nushell"],
        TypeName | Type | Generic => &["entity.name.type.nushell"],
        Conditional | Repeat | Exception | For => &["keyword.control.nushell"],
        Loop => &["meta.for-loop.nushell"],
        Command => &["meta.command.nushell"],
        BuiltinName => &["support.function.builtin.nushell"],
        UserCommand | Function | QuotedName => &["entity.name.function.nushell"],
        External => &["entity.name.function.external.nushell"],
        BindingName | Reference => &["variable.other.nushell"],
        InternalVariable => &["variable.language.nushell"],
        Path => &["variable.other.member.nushell"],
        DefinitionModifier => &["storage.modifier.nushell"],
        Parameter | Flag => &["variable.parameter.nushell"],
        FlagPrefix => &["punctuation.definition.parameter.nushell"],
        DefaultValue => &["default.value.nushell"],
        String(Quote::Single) => &["string.quoted.single.nushell"],
        String(Quote::Double) => &["string.quoted.double.nushell"],
        String(Quote::InterpolatedSingle) => &["string.interpolated.single.nushell"],
        String(Quote::InterpolatedDouble) => &["string.interpolated.double.nushell"],
        String(Quote::Raw) => &["string.raw.nushell"],
        StringBegin(_) => &["punctuation.definition.string.begin.nushell"],
        StringEnd(_) => &["punctuation.definition.string.end.nushell"],
        Escape => &["constant.character.escape.nushell"],
        Bare | Predicate | ImportPath => &["string.bare.nushell"],
        Literal => &["constant.language.nushell"],
        Number => &["constant.numeric.nushell"],
        BindingColon | Separator => &["punctuation.separator.nushell"],
        RecordEntry => &["meta.record-entry.nushell"],
        Key | QuotedKey => &["meta.object-literal.key.nushell"],
        Colon => &["punctuation.separator.key-value.nushell"],
        Group(G::Table) => &["meta.table.nushell"],
        Group(G::Parameters) => &["meta.function.parameters.nushell"],
        Group(G::Closure) => &["meta.closure.parameters.nushell"],
        Group(G::Body) => &["meta.function.body.nushell"],
        Group(G::Block) => &["meta.expression.braced.nushell"],
        Group(G::Parens) => &["meta.expression.parenthesis.nushell"],
        Group(G::Interpolation) => &["meta.embedded.line.nushell"],
        Group(G::Binary) => &["constant.binary.nushell"],
        Group(G::ListType) => &["meta.list.nushell"],
        Group(G::RecordType) => &["meta.record.nushell"],
        Begin(G::Table | G::Parameters | G::Binary) => &["meta.brace.square.begin.nushell"],
        End(G::Table | G::Parameters | G::Binary) => &["meta.brace.square.end.nushell"],
        Begin(G::Closure) => &["punctuation.definition.parameters.begin.nushell"],
        End(G::Closure) => &["punctuation.definition.parameters.end.nushell"],
        End(G::ModuleBody) => &["punctuation.definition.module.end.nushell"],
        Begin(G::Body) => &["punctuation.definition.function.begin.nushell"],
        End(G::Body) => &["punctuation.definition.function.end.nushell"],
        Begin(G::Block) => &["punctuation.section.block.begin.bracket.curly.nushell"],
        End(G::Block) => &["punctuation.section.block.end.bracket.curly.nushell"],
        Begin(G::Parens) => &["meta.brace.round.begin.nushell"],
        End(G::Parens) => &["meta.brace.round.end.nushell"],
        Begin(G::Interpolation) => &["punctuation.section.embedded.begin.nushell"],
        End(G::Interpolation) => &["punctuation.section.embedded.end.nushell"],
        Operator(Op::Pipe) => &["keyword.control.pipe.nushell"],
        Operator(Op::Assignment) => &["keyword.operator.expression.assignment.nushell"],
        Operator(Op::FlagValue) => &["punctuation.separator.flag-value.nushell"],
        Operator(Op::Comparison) => &["keyword.operator.expression.comparison.nushell"],
        Operator(Op::Arithmetic) => &["keyword.operator.expression.arithmetic.nushell"],
        Operator(Op::Logical) => &["keyword.operator.expression.logical.nushell"],
        Operator(Op::Bitwise) => &["keyword.operator.expression.bitwise.nushell"],
        Operator(Op::Range) => &["keyword.operator.expression.range.nushell"],
        Operator(Op::Spread) | Rest => &["keyword.operator.expression.spread.nushell"],
        Operator(Op::Redirect) => &["keyword.control.redirection.nushell"],
        Operator(Op::Arrow) => &["keyword.operator.arrow.nushell"],
        Operator(Op::External | Op::ReturnType) => &["keyword.operator.nushell"],
        Doc
        | DeclarationWord(_)
        | Variable
        | Member
        | Bracket
        | Modifier
        | Head
        | Builtin
        | Keyword
        | Name
        | Env
        | Input
        | Nu
        | Dollar
        | Delimiter
        | FlagName
        | Content
        | Argument
        | Digits
        | Unit
        | Punctuation
        | Group(G::ModuleBody)
        | Begin(G::ListType | G::RecordType | G::ModuleBody)
        | End(G::ListType | G::RecordType) => &[],
    }
}
