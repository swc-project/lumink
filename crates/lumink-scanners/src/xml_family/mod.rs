//! XML names, declarations, references and quoted values share a single
//! scanner. Dialects choose additional element roles and embedded content.

mod scan;
mod vscode;
mod zed;

use crate::markup::{self, NAMES};
use scan::scan;
use vscode::{root, vscode};
use zed::zed;

crate::languages! {
    /// Case-sensitive XML syntax and XML-based document types.
    ///
    /// These adapters highlight syntax without expanding entities, loading
    /// external resources, validating schemas or resolving namespace bindings.
    enum XmlFamily {
        /// XML documents and data formats based on XML.
        xml::Xml,
        /// SVG, including CSS and JavaScript in elements and CDATA sections.
        svg::Svg,
        /// XML syntax with HTML tag and attribute vocabulary.
        xhtml::Xhtml,
        /// XSL stylesheets with the conventional `xsl:` prefix.
        xslt::Xslt,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    Element,
    EmptyPair,
    Attribute,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Literal {
    Attribute,
    Version,
    Encoding,
    Standalone,
    Pseudo,
    Instruction,
    Entity,
    DocumentUri,
    DocumentPublic,
    Public,
    System,
    NotationUri,
    Default,
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Tag(&'s str, bool),
    EmptyPair,
    Template,
    TagBegin,
    TagEnd,
    Attribute(&'s str),
    Name(Name),
    Prefix(Name),
    Colon(Name),
    Local(Name),
    Equals,
    Quoted(Literal, u8),
    Quote(Literal, bool),
    Value(Literal),
    Reference(&'s str, bool),
    Predefined,
    ParameterReference,
    ReferenceMark,
    BadReference,
    Comment,
    CommentMark,
    BadComment,
    Cdata,
    CdataMark,
    CdataStart,
    CdataEnd,
    Text,
    Raw,
    Embedded(markup::Fragment<'s>),
    Instruction(bool),
    InstructionMark,
    Target,
    PseudoAttribute,
    PseudoName,
    PseudoEquals,
    Doctype,
    DoctypeKeyword,
    DocumentIdKeyword,
    Root,
    Subset,
    SubsetMark,
    EntityKeyword,
    EntityName,
    EntityType,
    ParameterMark,
    DeclarationMark,
    Keyword,
    Type,
    Operator,
    Bracket,
    Delimiter,
    Constant,
    Symbol,
    String,
    SpecialString,
    Label,
    Property,
    Modifier,
    Element,
    Error,
}

// Reuse HTML roles after the XML scanner has identified a valid element
// or quoted value. Declarations and processing instructions remain XML.
impl<'s> Part<'s> {
    fn xhtml(self) -> Option<crate::html::Token<'s>> {
        use crate::html::Token;
        use Literal::Attribute;
        Some(match self {
            Self::Tag(name, end) => Token::Tag(name, end),
            Self::TagBegin => Token::TagBegin,
            Self::TagEnd => Token::TagEnd,
            Self::Name(Name::Attribute) => Token::AttributeName,
            Self::Name(_) => Token::TagName,
            Self::Attribute(name) => Token::Attribute(name),
            Self::Equals => Token::Equals,
            Self::Quoted(Attribute, quote) => Token::Quoted(quote),
            Self::Quote(Attribute, false) => Token::QuoteBegin,
            Self::Quote(Attribute, true) => Token::QuoteEnd,
            Self::Reference(name, attr) => Token::Entity(name, attr),
            Self::ReferenceMark => Token::EntityMark,
            Self::Comment => Token::Comment,
            Self::CommentMark => Token::CommentMark,
            Self::Value(Attribute) => Token::Value,
            _ => return None,
        })
    }
}
