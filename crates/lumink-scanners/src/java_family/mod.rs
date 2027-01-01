//! Java and Apex share declaration and expression syntax. Keep keyword
//! folding, trigger events and inline queries specific to Apex.

mod scan;
mod vscode;
mod zed;

use crate::projection::{Scopes, Sink};
use scan::scan;
use vscode::{root, vscode};
use zed::zed;

crate::languages! {
    /// A Java-like syntax scanner. Each dialect has its own editor vocabularies.
    enum JavaFamily {
        /// Java source, including records, text blocks and module declarations.
        java::Java,
        /// Salesforce Apex, including triggers and common inline SOQL expressions.
        apex::Apex,
    }
}

crate::captures! {
    Variable => "variable", Parameter => "variable.parameter", BuiltinVariable => "variable.builtin",
    Property => "property", Function => "function", BuiltinFunction => "function.builtin",
    Constructor => "constructor", Type => "type", BuiltinType => "type.builtin",
    Enum => "enum", Constant => "constant", BuiltinConstant => "constant.builtin",
    Attribute => "attribute", Keyword => "keyword", Label => "label",
    Number => "number", Boolean => "boolean", String => "string", Escape => "string.escape",
    Operator => "operator", Punctuation => "punctuation", Delimiter => "punctuation.delimiter",
    Special => "punctuation.special", Bracket => "punctuation.bracket",
    Comment => "comment", Documentation => "comment.doc",
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Class,
    Interface,
    AnnotationType,
    Try,
    Catch,
    Finally,
    Enum,
    Record,
    Module,
    Trigger,
    Method,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Params {
    Method,
    Record,
    Annotation,
    Catch,
    FunctionCall,
    MemberCall,
    Trigger,
    For,
    Plain,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Inheritance {
    Extends,
    Implements,
    Permits,
    Throws,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Word {
    If,
    Else,
    For,
    While,
    Do,
    Switch,
    Case,
    Default,
    Break,
    Continue,
    Return,
    Throw,
    New,
    Try,
    Catch,
    Finally,
    Assert,
    Instanceof,
    When,
    Yield,
    Module,
    On,
    Get,
    Set,
    Dml,
    This,
    Super,
    Null,
    True,
    False,
}

#[derive(Clone, Copy)]
enum Query {
    Select,
    From,
    Where,
    OrderBy,
    Asc,
    Desc,
    NullsFirst,
    NullsLast,
    Using,
    Other,
    Operator,
    Field,
    Object,
    Function,
    Binding,
    Punctuation,
}

#[derive(Clone, Copy)]
enum Op {
    Assign,
    ArithmeticAssign,
    BitwiseAssign,
    Equal,
    Relational,
    Logical,
    Shift,
    Bitwise,
    Arithmetic,
    Inc,
    Dec,
    Question,
    Colon,
    Iterator,
    SafeNavigation,
    Arrow,
    Reference,
}

#[derive(Clone, Copy)]
enum Numeric {
    Binary,
    Decimal,
    Hex,
    Octal,
}

#[derive(Clone, Copy)]
enum Part {
    Item(Item),
    ItemKeyword(Item),
    ItemName(Item),
    Body(Item),
    Open(Option<Item>),
    Close(Option<Item>),
    ClassIdentifier,
    RecordHeader,
    Params(Params),
    Left(Params),
    Right(Params),
    Square(bool),
    Annotation,
    At,
    KnownAt,
    AnnotationName,
    AnnotationKey,
    Modifier,
    MemberModifier,
    Sharing,
    Inheritance(Inheritance),
    InheritWord(Inheritance),
    Base(Inheritance),
    TriggerOn,
    TriggerEvent,
    Before,
    After,
    EventVerb,
    Directive(bool),
    DirectiveWord(bool),
    Path(bool),
    PathDot,
    Wildcard,
    ReturnType,
    Definition(bool),
    Type,
    Primitive,
    PrimitiveArray,
    ObjectArray,
    Inferred,
    Builtin,
    Generic,
    GenericWildcard,
    ComparisonMark,
    Angle(bool),
    Varargs,
    Parameter,
    MethodParameter,
    Component,
    Field,
    Property,
    Local,
    EnumMember,
    Method,
    Constructor,
    Member,
    ClassLiteral,
    Receiver,
    System,
    SystemMethod,
    TriggerType,
    TriggerProperty,
    Object,
    Identifier,
    Constant,
    TypeReference,
    Variable,
    Label,
    Word(Word),
    Op(Op),
    Query(Query),
    Dot,
    Comma,
    Semi,
    Number(Numeric),
    Character,
    String,
    TextBlock,
    QuoteOpen,
    QuoteClose,
    Escape,
    CharacterEscape,
    Comment,
    CommentIndent,
    LineComment,
    BlockComment,
    Documentation,
    CommentMarker,
    Tag,
    DocumentedParam,
}
