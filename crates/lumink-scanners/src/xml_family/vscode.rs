//! VS Code built-ins, atom/language-xml xml.cson (7bc75dfe) and
//! xsl.cson (507de2ee). XHTML uses the editor's HTML vocabulary.

use super::{Literal, Name, Part, XmlFamily};
use crate::{html::Token, projection::Scopes};

pub(super) fn root(lang: XmlFamily) -> Scopes {
    match lang {
        XmlFamily::Xml | XmlFamily::Svg => &["text.xml"],
        XmlFamily::Xhtml => &["text.html.derivative"],
        XmlFamily::Xslt => &["text.xml.xsl"],
    }
}

pub(super) fn vscode(lang: XmlFamily, part: Part<'_>) -> Scopes {
    use Literal::*;
    use Part as P;
    if lang == XmlFamily::Xhtml {
        if let Some(token) = part.xhtml() {
            return token.vscode();
        }
        match part {
            P::Instruction(false) => return &["meta.tag.metadata.processing.xml.html"],
            P::InstructionMark => return &["punctuation.definition.tag.html"],
            P::Target => return Token::TagName.vscode(),
            P::PseudoName => return Token::AttributeName.vscode(),
            P::PseudoEquals => return Token::Equals.vscode(),
            P::Quoted(Version | Encoding | Standalone | Pseudo, quote) => {
                return Token::Quoted(quote).vscode();
            }
            P::Quote(Version | Encoding | Standalone | Pseudo, false) => {
                return Token::QuoteBegin.vscode();
            }
            P::Quote(Version | Encoding | Standalone | Pseudo, true) => {
                return Token::QuoteEnd.vscode();
            }
            P::Doctype => return Token::Doctype.vscode(),
            P::DoctypeKeyword => return Token::DoctypeName.vscode(),
            P::Root | P::DocumentIdKeyword => return Token::DoctypeValue.vscode(),
            P::Quoted(DocumentPublic | DocumentUri, _) => return Token::DoctypeString.vscode(),
            P::Cdata => return Token::Cdata.vscode(),
            P::CdataStart => return Token::TagBegin.vscode(),
            P::CdataEnd => return Token::TagEnd.vscode(),
            P::Raw => return Token::CdataBody.vscode(),
            _ => {}
        }
    }
    match part {
        P::Embedded(fragment) => fragment.vscode(),
        P::Tag(..) => &["meta.tag.xml"],
        P::EmptyPair => &["meta.tag.no-content.xml"],
        P::Template => &["meta.tag.xml.template"],
        P::TagBegin | P::TagEnd | P::DeclarationMark | P::InstructionMark => {
            &["punctuation.definition.tag.xml"]
        }
        P::Name(Name::EmptyPair) | P::Target => &["entity.name.tag.xml"],
        P::Prefix(Name::Attribute) => &["entity.other.attribute-name.namespace.xml"],
        P::Prefix(_) => &["entity.name.tag.namespace.xml"],
        P::Local(Name::Attribute) => &["entity.other.attribute-name.localname.xml"],
        P::Local(_) => &["entity.name.tag.localname.xml"],
        P::Colon(Name::Attribute) => &[
            "entity.other.attribute-name.xml",
            "punctuation.separator.namespace.xml",
        ],
        P::Colon(Name::Element) => &["entity.name.tag.xml", "punctuation.separator.namespace.xml"],
        P::Colon(Name::EmptyPair) => &["punctuation.separator.namespace.xml"],
        P::Quoted(DocumentPublic | DocumentUri | Default | NotationUri, _)
        | P::Quote(DocumentPublic | DocumentUri | Default | NotationUri, _) => &[],
        P::Quoted(_, b'"') => &["string.quoted.double.xml"],
        P::Quoted(_, _) => &["string.quoted.single.xml"],
        P::CdataStart | P::Quote(_, false) => &["punctuation.definition.string.begin.xml"],
        P::CdataEnd | P::Quote(_, true) => &["punctuation.definition.string.end.xml"],
        P::Reference(..) => &["constant.character.entity.xml"],
        P::ParameterReference => &["constant.character.parameter-entity.xml"],
        P::ReferenceMark | P::SubsetMark => &["punctuation.definition.constant.xml"],
        P::BadReference => &["invalid.illegal.bad-ampersand.xml"],
        P::Comment => &["comment.block.xml"],
        P::CommentMark => &["punctuation.definition.comment.xml"],
        P::BadComment => &["invalid.illegal.bad-comments-or-CDATA.xml"],
        P::Cdata => &["string.unquoted.cdata.xml"],
        P::Instruction(_) => &["meta.tag.preprocessor.xml"],
        P::PseudoAttribute => &["entity.other.attribute-name.xml"],
        P::Doctype => &["meta.tag.sgml.doctype.xml"],
        P::DoctypeKeyword => &["keyword.other.doctype.xml"],
        P::Root => &["variable.language.documentroot.xml"],
        P::Subset => &["meta.internalsubset.xml"],
        P::EntityKeyword => &["keyword.other.entity.xml"],
        P::EntityName => &["variable.language.entity.xml"],
        P::EntityType => &["keyword.other.entitytype.xml"],
        P::ParameterMark => &["punctuation.definition.entity.xml"],
        _ => &[],
    }
}
