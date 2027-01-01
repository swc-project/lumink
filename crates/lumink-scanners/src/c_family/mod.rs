//! One C preprocessing and expression scanner. Context that depends on types
//! or macro expansion is approximated at declaration and expression boundaries.

mod scan;
mod vscode;
mod words;
mod zed;

use crate::projection::Sink;
use scan::scan;
use vscode::{root, vscode};
use words::Word;
use zed::zed;

crate::languages! {
    /// Syntax highlighters for C, its object-oriented dialects and GPU kernels.
    ///
    /// Each recognizes source as written, including inactive conditional branches.
    /// These adapters do not expand macros, resolve typedefs or run a compiler.
    enum CFamily {
        /// C source and headers, including C23 literals and attributes.
        c::C,
        /// C++ source, headers and modules.
        cpp::Cpp,
        /// Objective-C with message expressions and boxed literals.
        objective_c::ObjectiveC => "objective-c",
        /// Objective-C++ combines Objective-C expressions with C++ declarations.
        objective_cpp::ObjectiveCpp => "objective-cpp",
        /// CUDA C++ with kernel launches and device qualifiers.
        cuda::Cuda,
        /// OpenCL C kernels, address spaces and vector types.
        opencl::OpenCl,
    }
}

impl CFamily {
    fn cpp(self) -> bool {
        matches!(self, Self::Cpp | Self::ObjectiveCpp | Self::Cuda)
    }

    fn objc(self) -> bool {
        matches!(self, Self::ObjectiveC | Self::ObjectiveCpp)
    }
}

crate::captures! {
    Keyword => "keyword", Control => "keyword.control", Directive => "keyword.preproc",
    Preproc => "preproc", Include => "include", Variable => "variable",
    BuiltinVariable => "variable.builtin", Property => "property", Function => "function",
    BuiltinFunction => "function.builtin", FunctionCall => "function.call",
    FunctionMacro => "function.special", Type => "type", BuiltinType => "type.builtin",
    TypeQualifier => "type.qualifier", Namespace => "namespace", Concept => "concept",
    Module => "module", Constant => "constant", BuiltinConstant => "constant.builtin",
    Macro => "constant.macro", Boolean => "boolean", Comment => "comment",
    Number => "number", String => "string", Escape => "string.escape", Attribute => "attribute",
    Operator => "operator", Spaceship => "operator.spaceship", Label => "label",
    Bracket => "punctuation.bracket", Delimiter => "punctuation.delimiter",
    Special => "punctuation.special", Method => "method", MethodCall => "method.call",
    Constructor => "constructor", MethodMark => "keyword.function", Parameter => "parameter",
    Exception => "exception", Coroutine => "keyword.coroutine",
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Item {
    Function,
    Constructor,
    Assignment,
    Struct,
    Class,
    Union,
    Enum,
    Namespace,
    Interface,
    Implementation,
    Method { definition: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Block(Option<Item>),
    NestedBlock,
    Dictionary,
    Parens,
    OuterParens,
    Capture,
    Params,
    StaticAssert,
    Call,
    MemberCall,
    Index,
    Message,
    MethodType(bool),
    PropertyAttributes,
    Protocols,
    Defined,
    GnuAttribute,
    Attribute,
    Template { isolated: bool },
    Arguments,
    Launch,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    Plain,
    Object,
    Subscript,
    ParameterType,
    ParameterNamespace,
    Type,
    Tag(Item),
    Base,
    TypeParameter,
    Namespace,
    Qualifier,
    Concept,
    Module,
    Alias,
    Label,
    Parameter,
    Field,
    Member,
    Function,
    Constructor,
    Call,
    MemberCall,
    BuiltinCall,
    Macro,
    FunctionMacro,
    MacroParameter,
    Attribute,
    Property,
    PropertyAttribute,
    Protocol,
    Selector,
    Method,
    MethodComponent,
    MethodParameter,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Radix {
    Decimal,
    Binary,
    Octal,
    Hex,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Quote {
    Single,
    Double,
    Raw,
    Include(bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Directive {
    Include,
    Import,
    Define,
    Undef,
    Conditional,
    Pragma,
    Error,
    Warning,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comment {
    Line,
    Block,
    DocLine,
    DocBlock,
}

#[derive(Clone, Copy)]
enum Role<'s> {
    Item(Item),
    Head(Item),
    Body(Item),
    QualifiedType,
    AssignmentTarget,
    FunctionSpecifier(&'s str),
    ParameterScope,
    Parameters,
    Group(Group),
    Open(Group),
    Close(Group),
    MessageCall,
    Word(Word, &'s str),
    Name(Name, &'s str),
    Identifier,
    AllCaps,
    QualifiedCall,
    Constructor,
    ObjMark,
    PropertyComma,
    DictionaryColon,
    DirectiveAt(bool),
    MethodMark,
    MethodColon,
    MessageColon,
    Directive(Directive),
    DirectiveWord(Directive, &'s str),
    DirectiveMark,
    DirectiveAlias,
    Argument,
    Diagnostic,
    PragmaName,
    Conditional,
    Defined,
    DefinedName,
    HeaderParameters,
    MacroParen(bool),
    MacroComma,
    Continuation,
    Comment(Comment),
    CommentStart(Comment),
    CommentEnd(Comment),
    String(Quote),
    StringStart,
    StringEnd,
    Encoding,
    RawDelimiter,
    RawBracket,
    Escape(bool),
    Placeholder,
    Number,
    Prefix(Radix),
    Digits(Radix),
    Point,
    Exponent(bool),
    ExponentSign(bool, bool),
    ExponentDigits(bool),
    Suffix(bool),
    LiteralSuffix,
    Operator(&'s str),
    Pointer,
    Arrow,
    Colon,
    Inheritance,
    Comma,
    Semicolon,
}

#[derive(Clone, Copy)]
struct Part<'s> {
    role: Role<'s>,
    // Macro replacement text is opaque in Zed's grammar. TextMate still
    // assigns distinct scopes to its literals, operators and nested groups.
    replacement: bool,
}
