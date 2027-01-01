//! templ-go/templ-vscode 0.0.35, syntaxes/templ.tmLanguage.json
//! (0dd7b9b8). Its HTML subsets have different tag scopes from HTML
//! documents. Included Go fragments use VS Code's built-in Go vocabulary.

use super::{
    Block, Definition, Hole, Html, Part, Scopes, Templ,
    go::{Role, Token},
};
use crate::ascii;

pub(super) fn vscode(_: Templ, part: Part<'_>) -> Scopes {
    match part {
        Part::Markup(f) => match f.html() {
            Some(Html::Tag(name, _)) => tag(name, false),
            Some(Html::Attribute("id")) => &["meta.attribute-with-value.id.html"],
            Some(
                Html::Attribute(_)
                | Html::Equals
                | Html::Quoted(0)
                | Html::InlineStyle
                | Html::InlineScript
                | Html::StyleValue
                | Html::ScriptValue,
            ) => &[],
            Some(Html::Doctype) => &["meta.tag.sgml.html"],
            Some(Html::DoctypeName | Html::DoctypeValue) => &[],
            _ => f.vscode(),
        },
        Part::TagName(name) => tag(name, true),
        Part::Attribute(true) => &["entity.other.attribute-name.id.html"],
        Part::Attribute(false) => &["entity.other.attribute-name.html"],
        Part::IdEquals => &["punctuation.separator.key-value.html"],
        Part::IdText => &["meta.toc-list.id.html"],
        Part::SgmlMark => &["punctuation.definition.tag.html"],
        Part::Doctype => &["meta.tag.sgml.doctype.html"],
        Part::Go(token) => go(token),
        Part::Capture(_) => &[],
        Part::Definition(Definition::Html) => &["html-template.templ"],
        Part::Definition(Definition::Css) => &["css-template.templ"],
        Part::Definition(Definition::Script) => &["script-template.templ"],
        Part::Params(Definition::Html) => &["params.html-template.templ"],
        Part::Params(Definition::Css) => &["params.css-template.templ"],
        Part::Params(Definition::Script) => &["params.script-template.templ"],
        Part::TypeParams => &["type-params.html-template.templ"],
        Part::Body(Definition::Html) => &["block.html-template.templ"],
        Part::Body(Definition::Css) => &["block.css-template.templ"],
        Part::Body(Definition::Script) => &["block.script-template.templ"],
        Part::Keyword | Part::At => &["keyword.control.go"],
        Part::Component => &["entity.name.function.support.go"],
        Part::Import => &["import-expression.templ"],
        Part::Arguments => &["params.import-expression.templ"],
        Part::ChildBrace(true) | Part::RenderMark => &["punctuation.brace.open"],
        Part::ChildBrace(false) => &["punctuation.brace.close"],
        Part::Block(Block::If) => &["if.html-template.templ"],
        Part::Block(Block::ElseIf) => &["else-if.html-template.templ"],
        Part::Block(Block::Else) => &["else.html-template.templ"],
        Part::Block(Block::For) => &["for.html-template.templ"],
        Part::Block(Block::Switch) => &["switch.html-template.templ"],
        Part::Head(Block::If) => &["expression.if.html-template.templ"],
        Part::Head(Block::ElseIf) => &["expression.else-if.html-template.templ"],
        Part::Head(Block::For | Block::Switch) => &["meta.embedded.block.go"],
        Part::Content(Block::If) => &["block.if.html-template.templ"],
        Part::Content(Block::ElseIf) => &["block.else-if.html-template.templ"],
        Part::Content(Block::Children) => &["children.import-expression.templ"],
        Part::Content(_) | Part::Block(Block::Children) | Part::Head(_) => &[],
        Part::Case(true) => &["default.switch.html-template.templ"],
        Part::Case(false) => &["case.switch.html-template.templ"],
        Part::AttributeBlock(Block::Else) => &["else.attribute.html"],
        Part::AttributeBlock(Block::ElseIf) => &["else-if.attribute.html"],
        Part::AttributeBlock(_) => &["if.attribute.html"],
        Part::AttributeHead(Block::If) => &["expression.if.attribute.html"],
        Part::AttributeHead(Block::ElseIf) => &["expression.else-if.attribute.html"],
        Part::AttributeContent(Block::If) => &["block.if.attribute.html"],
        Part::AttributeContent(Block::ElseIf) => &["block.else-if.attribute.html"],
        Part::AttributeContent(_) | Part::AttributeHead(_) => &[],
        Part::Hole(Hole::Value) => &["expression.html-template.templ"],
        Part::Start(Hole::Value) => &["start.string-expression.templ"],
        Part::End(Hole::Value) => &["end.string-expression.templ"],
        Part::Hole(Hole::Raw) => &["raw-go.templ"],
        Part::Start(Hole::Raw) => &["start.raw-go.templ"],
        Part::End(Hole::Raw) => &["end.raw-go.templ"],
        Part::Hole(Hole::Render) => &["call-expression.templ"],
        Part::Start(Hole::Render) => &["start.call-expression.templ"],
        Part::End(Hole::Render) => &["end.call-expression.templ", "punctuation.brace.close"],
        Part::Property => &["property.css-template.templ"],
        Part::PropertyName => &["support.type.property-name.css"],
        Part::CssExpression => &["expression.property.css-template.templ"],
        Part::CssConstant => &["constant.property.css-template.templ"],
        Part::CssValue => &["support.type.property-value.css"],
        Part::Semicolon => &["punctuation.terminator.rule.css"],
    }
}

fn tag(name: &str, is_name: bool) -> Scopes {
    match ascii::lowercase(name, &mut [0; 12]).unwrap_or(name) {
        "address" | "blockquote" | "dd" | "div" | "section" | "article" | "aside" | "header"
        | "footer" | "nav" | "menu" | "dl" | "dt" | "fieldset" | "form" | "frame" | "frameset"
        | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "iframe" | "noframes" | "object" | "ol"
        | "p" | "ul" | "applet" | "center" | "dir" | "hr" | "pre" => {
            if is_name {
                &["entity.name.tag.block.any.html"]
            } else {
                &["meta.tag.block.any.html"]
            }
        }
        "a" | "abbr" | "acronym" | "area" | "b" | "base" | "basefont" | "bdo" | "big" | "br"
        | "button" | "caption" | "cite" | "code" | "col" | "colgroup" | "del" | "dfn" | "em"
        | "font" | "head" | "html" | "i" | "img" | "input" | "ins" | "isindex" | "kbd"
        | "label" | "legend" | "li" | "link" | "map" | "meta" | "noscript" | "optgroup"
        | "option" | "param" | "q" | "s" | "samp" | "script" | "select" | "small" | "span"
        | "strike" | "strong" | "style" | "sub" | "sup" | "table" | "tbody" | "td" | "textarea"
        | "tfoot" | "th" | "thead" | "title" | "tr" | "tt" | "u" | "var" => {
            if is_name {
                &["entity.name.tag.inline.any.html"]
            } else {
                &["meta.tag.inline.any.html"]
            }
        }
        _ if is_name => &["entity.name.tag.other.html"],
        _ => &["meta.tag.other.html"],
    }
}

fn go(token: Token<'_>) -> Scopes {
    match token {
        Token::Word(name, Role::Keyword) => match name {
            "package" => &["keyword.package.go"],
            "import" => &["keyword.control.import.go"],
            "const" => &["keyword.const.go"],
            "var" => &["keyword.var.go"],
            "func" => &["keyword.function.go"],
            "chan" => &["keyword.channel.go"],
            "interface" => &["keyword.interface.go"],
            "map" => &["keyword.map.go"],
            "struct" => &["keyword.struct.go"],
            "type" => &["keyword.type.go"],
            _ => &["keyword.control.go"],
        },
        Token::Word(_, Role::Package) => &["entity.name.type.package.go"],
        Token::Word(_, Role::Declaration) => &["entity.name.function.go"],
        Token::Word(_, Role::TypeDeclaration) => &["entity.name.type.go"],
        Token::Word(_, Role::ConstDeclaration) => &["variable.other.constant.go"],
        Token::Word(_, Role::StructField) => &["variable.other.property.go"],
        Token::Word(_, Role::Assignment) => &["variable.other.assignment.go"],
        Token::Word(
            "append" | "cap" | "clear" | "close" | "complex" | "copy" | "delete" | "imag" | "len"
            | "make" | "max" | "min" | "new" | "panic" | "print" | "println" | "real" | "recover",
            Role::Function,
        ) => &["entity.name.function.support.builtin.go"],
        Token::Word(_, Role::Function | Role::Method) => &["entity.name.function.support.go"],
        Token::Word("true" | "false", Role::Constant) => &["constant.language.boolean.go"],
        Token::Word("iota", Role::Constant) => &["constant.language.iota.go"],
        Token::Word(_, Role::Constant) => &["constant.language.null.go"],
        Token::Word(word, Role::Type) => match word {
            "bool" => &["storage.type.boolean.go"],
            "byte" => &["storage.type.byte.go"],
            "rune" => &["storage.type.rune.go"],
            "error" => &["storage.type.error.go"],
            "string" => &["storage.type.string.go"],
            "any" => &["entity.name.type.any.go"],
            "comparable" => &["entity.name.type.comparable.go"],
            "uintptr" => &["storage.type.uintptr.go"],
            "int" | "int8" | "int16" | "int32" | "int64" | "uint" | "uint8" | "uint16"
            | "uint32" | "uint64" | "float32" | "float64" | "complex64" | "complex128" => {
                &["storage.type.numeric.go"]
            }
            _ => &["variable.other.go"],
        },
        Token::Word(_, _) => &["variable.other.go"],
        Token::Punctuation(op) => match op {
            "(" => &["punctuation.definition.begin.bracket.round.go"],
            ")" => &["punctuation.definition.end.bracket.round.go"],
            "[" => &["punctuation.definition.begin.bracket.square.go"],
            "]" => &["punctuation.definition.end.bracket.square.go"],
            "{" => &["punctuation.definition.begin.bracket.curly.go"],
            "}" => &["punctuation.definition.end.bracket.curly.go"],
            "." => &["punctuation.other.period.go"],
            "," => &["punctuation.other.comma.go"],
            ":" => &["punctuation.other.colon.go"],
            ";" => &["punctuation.terminator.go"],
            "..." => &["keyword.operator.ellipsis.go"],
            "<-" => &["keyword.operator.channel.go"],
            "++" => &["keyword.operator.increment.go"],
            "--" => &["keyword.operator.decrement.go"],
            "<" | ">" | "<=" | ">=" | "!=" | "==" => &["keyword.operator.comparison.go"],
            "!" | "&&" | "||" => &["keyword.operator.logical.go"],
            "+" | "-" | "*" | "/" | "%" => &["keyword.operator.arithmetic.go"],
            "=" | ":=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>="
            | "&^=" => &["keyword.operator.assignment.go"],
            _ => &["keyword.operator.arithmetic.bitwise.go"],
        },
        Token::Number(n) => match n.as_bytes() {
            [b'0', b'x' | b'X', ..] => &["constant.numeric.hexadecimal.go"],
            [b'0', b'b' | b'B', ..] => &["constant.numeric.binary.go"],
            [b'0', b'o' | b'O', ..] => &["constant.numeric.octal.go"],
            _ => &["constant.numeric.decimal.go"],
        },
        Token::Comment(true) => &["comment.block.go"],
        Token::Comment(false) => &["comment.line.double-slash.go"],
        Token::CommentMark => &["punctuation.definition.comment.go"],
        Token::Quoted(b'`') => &["string.quoted.raw.go"],
        Token::Quoted(b'\'') => &["string.quoted.rune.go"],
        Token::Quoted(_) => &["string.quoted.double.go"],
        Token::QuoteBegin => &["punctuation.definition.string.begin.go"],
        Token::QuoteEnd => &["punctuation.definition.string.end.go"],
        Token::Escape => &["constant.character.escape.go"],
        Token::Rune => &["constant.other.rune.go"],
        Token::ImportPath => &["entity.name.import.go"],
    }
}
