//! VS Code's F# grammar, ionide/ionide-fsgrammar at 0cb968a4.
//! The unqualified names on control flow and lambdas are intentional.

use super::{FSharp, Part, Quote, Role};
use crate::projection::Scopes;

pub(super) fn root(_: FSharp) -> Scopes {
    &["source.fsharp"]
}

pub(super) fn vscode(_: FSharp, part: Part) -> Scopes {
    use Role::*;
    if part.in_hole {
        return &[];
    }
    match part.role {
        Binding => &["binding.fsharp"],
        TypeDecl => &["record.fsharp"],
        Lambda => &["function.anonymous"],
        CaseFields => &["du_declaration.fsharp"],
        BindingName => &["variable.fsharp"],
        Parameters => &["variable.parameter.fsharp"],
        TypeSpan => &["entity.name.type.fsharp"],
        Section => &["entity.name.section.fsharp"],
        Import => &["namespace.open.fsharp"],
        ImportSegment => &["entity.name.section.fsharp", "entity.name.section.fsharp"],
        ImportSeparator => &[
            "entity.name.section.fsharp",
            "punctuation.separator.namespace-reference.fsharp",
        ],
        AttributeGroup => &["support.function.attribute.fsharp"],
        Computation => &["cexpr.fsharp", "keyword.fsharp"],
        Keyword | KeywordGroup => &["keyword.fsharp"],
        Modifier => &["storage.modifier.fsharp"],
        Control | ControlWord => &["keyword.control"],
        Conditional => &["keyword.control.directive.fsharp"],
        Arrow | Assign => &["keyword.symbol.arrow.fsharp"],
        Operator | CaseBar | Delimiter | Bracket | Unit | Symbol => &["keyword.symbol.fsharp"],
        Boolean => &["constant.language.boolean.fsharp"],
        Null => &["constant.other.fsharp"],
        Integer => &["constant.numeric.integer.nativeint.fsharp"],
        Float => &["constant.numeric.float.fsharp"],
        Character => &["char.fsharp", "string.quoted.single.fsharp"],
        Body(Quote::Double) => &["string.quoted.double.fsharp"],
        Body(Quote::Verbatim) => &["string.quoted.literal.fsharp"],
        Body(Quote::Triple) => &["string.quoted.triple.fsharp"],
        QuoteOpen => &["punctuation.definition.string.begin.fsharp"],
        QuoteClose => &["punctuation.definition.string.end.fsharp"],
        Escape => &["constant.character.string.escape.fsharp"],
        Continuation => &["punctuation.separator.string.ignore-eol.fsharp"],
        InvalidEscape => &["invalid.illegal.character.string.fsharp"],
        Printf => &[
            "entity.name.type.format.specifier.fsharp",
            "keyword.format.specifier.fsharp",
        ],
        LineComment(false) => &["comment.line.double-slash.fsharp"],
        LineComment(true) => &["comment.line.markdown.fsharp"],
        DocParagraph => &["meta.paragraph.markdown"],
        BlockComment(_) | NestedComment | CommentMark => &["comment.block.fsharp"],
        _ => &[],
    }
}
