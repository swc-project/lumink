//! C# and script files share a scanner. Declaration context is local to
//! delimiters, including expression holes in interpolated strings.

mod comments;
mod literals;
mod scan;
mod words;

use crate::projection::{Scopes, Sink};
use scan::scan;
use words::{Directive, Word};

crate::languages! {
    /// C# and C# Script syntax, including verbatim and interpolated raw strings.
    ///
    /// Directives are highlighted without evaluating conditional compilation.
    /// Name roles use lexical context and do not require a symbol table.
    struct CSharp => "csharp";
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Name {
    Class,
    Struct,
    Interface,
    Enum,
    Delegate,
    Namespace,
    Alias,
    Import,
    Type,
    TypeParameter,
    Attribute,
    AttributeTarget,
    Constructor,
    Function,
    GenericCall,
    Parameter,
    Lambda,
    Property,
    Field,
    Event,
    EnumMember,
    Local,
    QueryVariable,
    TupleElement,
    Variable,
    Object,
    Member,
    Indexed,
    Value,
    Discard,
}

#[derive(Clone, Copy)]
enum Operator {
    Arrow,
    Assign,
    Compound,
    CompoundBitwise,
    Arithmetic,
    Increment,
    Decrement,
    Logical,
    Bitwise,
    Shift,
    Comparison,
    Relational,
    Conditional,
    Otherwise,
    Coalesce,
    NullConditional,
    Nullable,
    Colon,
    Range,
    Pointer,
    Namespace,
}

#[derive(Clone, Copy)]
enum Part {
    Identifier,
    MemberAccess,
    TypeReference,
    Modifier,
    Name(Name),
    Word(Word),
    QueryIn,
    QueryWhere,
    StaticImport,
    ParameterIn,
    ExtensionReceiver,
    CheckedExpression,
    UncheckedExpression,
    UsingResource,
    AccessorBody(bool),
    DefaultExpression,
    Operator(Operator),
    Dot,
    Comma,
    Alignment,
    Semicolon,
    Bracket(u8),
    LineComment,
    BlockComment,
    Documentation,
    CommentMarker,
    LeadingSpace,
    LeadingDocSpace,
    XmlTag,
    XmlTagMarker,
    XmlName,
    XmlAttribute,
    XmlEquals,
    XmlValue,
    Preprocessor,
    Hash,
    Directive(Directive),
    Symbol,
    DefineSymbol,
    Message,
    Path,
    Number,
    Decimal,
    Hex,
    Binary,
    HexPrefix,
    BinaryPrefix,
    Separator,
    Point,
    Exponent,
    ExponentSign,
    Suffix,
    String,
    Character,
    OpenString,
    CloseString,
    OpenChar,
    CloseChar,
    Escape,
    DoubleQuote,
    Interpolation,
    StringPrefix,
    RawQuotes,
    OpenHole,
    CloseHole,
    Format,
}

crate::captures! {
    Variable => "variable",
    Function => "function",
    Type => "type",
    Definition => "property.definition",
    Constructor => "constructor",
    Builtin => "type.builtin",
    Number => "number",
    String => "string",
    Escape => "string.escape",
    Constant => "constant.builtin",
    Comment => "comment",
    Delimiter => "punctuation.delimiter",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Keyword => "keyword",
    Attribute => "attribute",
    Property => "property",
    Parameter => "variable.parameter",
}

// Hosts can project a C# fragment without depending on the scanner's state
// or inserting an extra source.cs layer around the fragment.
#[cfg(feature = "razor")]
#[derive(Clone, Copy)]
pub(super) struct Fragment(Part);

#[cfg(feature = "razor")]
impl Fragment {
    pub(super) fn scan<P>(
        source: &str,
        range: std::ops::Range<usize>,
        sink: &mut impl Sink<P>,
        members: bool,
        wrap: impl Fn(Self) -> P,
    ) {
        let region = if members {
            scan::Region::Type(None)
        } else {
            scan::Region::Block
        };
        let mut child = sink.region(range.start, |part| wrap(Self(part)));
        scan::fragment(&source[range], region, &mut child);
    }

    pub(super) fn zed(self) -> Option<Kind> {
        zed(CSharp, self.0)
    }

    pub(super) fn vscode(self) -> Scopes {
        vscode(CSharp, self.0)
    }
}

// zed-extensions/csharp 1.3.0, languages/csharp/highlights.scm. Broad
// identifier captures precede specific roles at the same byte range.
fn zed(_: CSharp, part: Part) -> Option<Kind> {
    Some(match part {
        Part::Identifier => Kind::Variable,
        Part::MemberAccess | Part::Name(Name::Member) => Kind::Property,
        Part::TypeReference
        | Part::Name(
            Name::Class
            | Name::Struct
            | Name::Enum
            | Name::Interface
            | Name::Type
            | Name::GenericCall,
        )
        | Part::Word(Word::Dynamic) => Kind::Type,
        Part::Name(Name::TypeParameter | Name::EnumMember) => Kind::Definition,
        Part::Name(Name::Constructor) => Kind::Constructor,
        Part::Name(Name::Function) | Part::Word(Word::Nameof) => Kind::Function,
        Part::Name(Name::Attribute) => Kind::Attribute,
        Part::Name(Name::Parameter) => Kind::Parameter,
        Part::Word(Word::True | Word::False | Word::Null) => Kind::Constant,
        Part::Word(word) if word.builtin() => Kind::Builtin,
        Part::Word(
            Word::Join
            | Word::Into
            | Word::Orderby
            | Word::Ascending
            | Word::Descending
            | Word::Equals
            | Word::On
            | Word::By
            | Word::Group
            | Word::Unmanaged,
        ) => return None,
        Part::Word(_)
        | Part::Modifier
        | Part::QueryIn
        | Part::QueryWhere
        | Part::StaticImport
        | Part::ParameterIn
        | Part::ExtensionReceiver
        | Part::CheckedExpression
        | Part::UncheckedExpression
        | Part::UsingResource
        | Part::DefaultExpression => Kind::Keyword,
        Part::Symbol => Kind::Variable,
        Part::Operator(Operator::Range | Operator::Namespace | Operator::Pointer) => return None,
        Part::Operator(_) | Part::Bracket(b'<' | b'>') => Kind::Operator,
        Part::Bracket(_) | Part::OpenHole | Part::CloseHole => Kind::Bracket,
        Part::Dot | Part::Comma | Part::Alignment | Part::Semicolon => Kind::Delimiter,
        Part::Number => Kind::Number,
        Part::String | Part::Character | Part::StringPrefix | Part::RawQuotes | Part::Path => {
            Kind::String
        }
        Part::Escape => Kind::Escape,
        Part::LineComment | Part::BlockComment | Part::Documentation => Kind::Comment,
        _ => return None,
    })
}

// VS Code extensions/csharp/syntaxes/csharp.tmLanguage.json (source.cs).
fn root(_: CSharp) -> Scopes {
    &["source.cs"]
}

fn vscode(_: CSharp, part: Part) -> Scopes {
    match part {
        Part::Name(name) => match name {
            Name::Class => &["entity.name.type.class.cs"],
            Name::Struct => &["entity.name.type.struct.cs"],
            Name::Interface => &["entity.name.type.interface.cs"],
            Name::Enum => &["entity.name.type.enum.cs"],
            Name::Delegate => &["entity.name.type.delegate.cs"],
            Name::Namespace => &["entity.name.type.namespace.cs"],
            Name::Alias => &["entity.name.type.alias.cs"],
            Name::Import | Name::Type | Name::Attribute => &["entity.name.type.cs"],
            Name::TypeParameter => &["entity.name.type.type-parameter.cs"],
            Name::AttributeTarget => &["keyword.other.attribute-specifier.cs"],
            Name::Function | Name::GenericCall | Name::Constructor => &["entity.name.function.cs"],
            Name::Parameter | Name::Lambda => &["entity.name.variable.parameter.cs"],
            Name::Property => &["entity.name.variable.property.cs"],
            Name::Field => &["entity.name.variable.field.cs"],
            Name::Event => &["entity.name.variable.event.cs"],
            Name::EnumMember => &["entity.name.variable.enum-member.cs"],
            Name::Local => &["entity.name.variable.local.cs"],
            Name::QueryVariable => &["entity.name.variable.range-variable.cs"],
            Name::TupleElement => &["entity.name.variable.tuple-element.cs"],
            Name::Variable => &["variable.other.readwrite.cs"],
            Name::Object => &["variable.other.object.cs"],
            Name::Member | Name::Indexed => &["variable.other.object.property.cs"],
            Name::Value => &["variable.other.value.cs"],
            Name::Discard => &["variable.language.discard.cs"],
        },
        Part::Word(word) => word.scopes(),
        Part::QueryIn => &["keyword.operator.expression.query.in.cs"],
        Part::QueryWhere => &["keyword.operator.expression.query.where.cs"],
        Part::StaticImport => &["keyword.other.directive.static.cs"],
        Part::ParameterIn => &["storage.modifier.in.cs"],
        Part::ExtensionReceiver => &["storage.modifier.this.cs"],
        Part::CheckedExpression => &["keyword.operator.expression.checked.cs"],
        Part::UncheckedExpression => &["keyword.operator.expression.unchecked.cs"],
        Part::UsingResource => &["keyword.control.context.using.cs"],
        Part::DefaultExpression => &["keyword.operator.expression.default.cs"],
        Part::AccessorBody(true) => &["meta.accessor.getter.cs"],
        Part::AccessorBody(false) => &["meta.accessor.setter.cs"],
        Part::Operator(op) => match op {
            Operator::Arrow => &["keyword.operator.arrow.cs"],
            Operator::Assign => &["keyword.operator.assignment.cs"],
            Operator::Compound => &["keyword.operator.assignment.compound.cs"],
            Operator::CompoundBitwise => &["keyword.operator.assignment.compound.bitwise.cs"],
            Operator::Arithmetic => &["keyword.operator.arithmetic.cs"],
            Operator::Increment => &["keyword.operator.increment.cs"],
            Operator::Decrement => &["keyword.operator.decrement.cs"],
            Operator::Logical => &["keyword.operator.logical.cs"],
            Operator::Bitwise => &["keyword.operator.bitwise.cs"],
            Operator::Shift => &["keyword.operator.bitwise.shift.cs"],
            Operator::Comparison => &["keyword.operator.comparison.cs"],
            Operator::Relational => &["keyword.operator.relational.cs"],
            Operator::Conditional => &["keyword.operator.conditional.question-mark.cs"],
            Operator::Otherwise => &["keyword.operator.conditional.colon.cs"],
            Operator::Coalesce => &["keyword.operator.null-coalescing.cs"],
            Operator::NullConditional => &["keyword.operator.null-conditional.cs"],
            Operator::Nullable => &["punctuation.separator.question-mark.cs"],
            Operator::Colon => &["punctuation.separator.colon.cs"],
            Operator::Range => &["keyword.operator.range.cs"],
            Operator::Pointer => &["punctuation.accessor.pointer.cs"],
            Operator::Namespace => &["punctuation.separator.coloncolon.cs"],
        },
        Part::Dot => &["punctuation.accessor.cs"],
        Part::Comma => &["punctuation.separator.comma.cs"],
        Part::Semicolon => &["punctuation.terminator.statement.cs"],
        Part::Bracket(b'(') => &["punctuation.parenthesis.open.cs"],
        Part::Bracket(b')') => &["punctuation.parenthesis.close.cs"],
        Part::Bracket(b'{') => &["punctuation.curlybrace.open.cs"],
        Part::Bracket(b'}') => &["punctuation.curlybrace.close.cs"],
        Part::Bracket(b'[') => &["punctuation.squarebracket.open.cs"],
        Part::Bracket(b']') => &["punctuation.squarebracket.close.cs"],
        Part::Bracket(b'<') => &["punctuation.definition.typeparameters.begin.cs"],
        Part::Bracket(b'>') => &["punctuation.definition.typeparameters.end.cs"],
        Part::LineComment => &["comment.line.double-slash.cs"],
        Part::BlockComment => &["comment.block.cs"],
        Part::Documentation => &["comment.block.documentation.cs"],
        Part::CommentMarker => &["punctuation.definition.comment.cs"],
        Part::LeadingSpace => &[
            "comment.line.double-slash.cs",
            "punctuation.whitespace.comment.leading.cs",
        ],
        Part::LeadingDocSpace => &[
            "comment.block.documentation.cs",
            "punctuation.whitespace.comment.leading.cs",
        ],
        Part::XmlTag => &["meta.tag.cs"],
        Part::XmlTagMarker => &["punctuation.definition.tag.cs"],
        Part::XmlName => &["entity.name.tag.cs", "entity.name.tag.localname.cs"],
        Part::XmlAttribute => &[
            "entity.other.attribute-name.cs",
            "entity.other.attribute-name.localname.cs",
        ],
        Part::XmlEquals => &["punctuation.separator.equals.cs"],
        Part::XmlValue => &["string.quoted.double.cs"],
        Part::Preprocessor => &["meta.preprocessor.cs"],
        Part::Hash => &["punctuation.separator.hash.cs"],
        Part::Directive(directive) => directive.scopes(),
        Part::Symbol | Part::DefineSymbol => &["entity.name.variable.preprocessor.symbol.cs"],
        Part::Message => &["string.unquoted.preprocessor.message.cs"],
        Part::Decimal => &["constant.numeric.decimal.cs"],
        Part::Hex => &["constant.numeric.hex.cs"],
        Part::Binary => &["constant.numeric.binary.cs"],
        // The grammar spells both prefix scopes with a double f.
        Part::HexPrefix => &["constant.numeric.other.preffix.hex.cs"],
        Part::BinaryPrefix => &["constant.numeric.other.preffix.binary.cs"],
        Part::Separator => &["constant.numeric.other.separator.thousands.cs"],
        Part::Point => &["constant.numeric.other.separator.decimals.cs"],
        Part::Exponent => &["constant.numeric.other.exponent.cs"],
        Part::ExponentSign => &["keyword.operator.arithmetic.cs"],
        Part::Suffix => &["constant.numeric.other.suffix.cs"],
        Part::String | Part::Path => &["string.quoted.double.cs"],
        Part::Character => &["string.quoted.single.cs"],
        Part::OpenString => &["punctuation.definition.string.begin.cs"],
        Part::CloseString => &["punctuation.definition.string.end.cs"],
        Part::OpenChar => &["punctuation.definition.char.begin.cs"],
        Part::CloseChar => &["punctuation.definition.char.end.cs"],
        Part::Escape | Part::DoubleQuote => &["constant.character.escape.cs"],
        Part::Interpolation => &["meta.embedded.interpolation.cs"],
        Part::OpenHole => &["punctuation.definition.interpolation.begin.cs"],
        Part::CloseHole => &["punctuation.definition.interpolation.end.cs"],
        Part::Format => &["variable.other.readwrite.cs"],
        _ => &[],
    }
}
