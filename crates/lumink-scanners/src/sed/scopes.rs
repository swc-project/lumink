use super::{Kind, Operand, Part, Scopes, Sed};

pub(super) fn zed(_: Sed, part: Part) -> Option<Kind> {
    use Part::*;
    Some(match part {
        CommentLine | CommentMarker | DelimiterByte | Flags | Body(_) | AddressPattern
        | SearchPattern | Interval | Set => {
            return None;
        }
        Comment => Kind::Comment,
        Directive => Kind::Directive,
        Command | LabelMarker | Branch => Kind::Command,
        Flag => Kind::Modifier,
        Label => Kind::Label,
        Filename | WriteFilename => Kind::Filename,
        Text | Version => Kind::String,
        AddressNumber | Occurrence | Count => Kind::Number,
        LastLine => Kind::Constant,
        Step | Negation | Anchor | Alternation | Quantifier | SetOperator | RegexOperator => {
            Kind::Operator
        }
        Block | Group | Bracket => Kind::Bracket,
        Separator | Range | Delimiter | AddressStart | Comma | ClassMarker => Kind::Delimiter,
        Continuation | TextStart => Kind::Special,
        Wildcard | ClassName | Shorthand => Kind::Character,
        Character => Kind::Regex,
        WholeMatch | Reference | Backreference => Kind::Reference,
        Escape | CaseConversion | RegexEscape => Kind::Escape,
    })
}

// 0xp.sh-inline-syntax 0.1.0, syntaxes/sed.tmLanguage.json. Pattern and
// operand parents are opened by the scanner before their internal tokens.
pub(super) fn vscode(_: Sed, part: Part) -> Scopes {
    use Part::*;
    match part {
        CommentLine => &["comment.line.number-sign.sed"],
        CommentMarker => &["punctuation.definition.comment.sed"],
        Separator => &["punctuation.terminator.command.sed"],
        Block => &["punctuation.section.block.sed"],
        AddressNumber => &["constant.numeric.line-number.sed"],
        LastLine => &["constant.language.last-line.sed"],
        Range | Step => &["keyword.operator.range.sed"],
        Negation => &["keyword.operator.negation.sed"],
        Command => &["keyword.control.command.sed"],
        LabelMarker => &["punctuation.definition.label.sed"],
        Branch => &["keyword.control.branch.sed"],
        Label => &["entity.name.label.sed"],
        Filename => &["string.unquoted.filename.sed"],
        Delimiter | DelimiterByte => &["punctuation.definition.delimiter.sed"],
        Flags => &["storage.modifier.flag.sed"],
        Body(Operand::Text) | Version => &["string.unquoted.text.sed"],
        Body(Operand::Translation) => &["string.other.characters.sed"],
        Body(Operand::Replacement) => &["string.other.replacement.sed"],
        TextStart | Escape => &["constant.character.escape.sed"],
        CaseConversion => &["keyword.other.case.sed"],
        WholeMatch => &["variable.language.match.sed"],
        Reference => &["variable.other.back-reference.sed"],
        AddressPattern => &["string.regexp.address.sed"],
        SearchPattern => &["string.regexp.sed"],
        RegexEscape | Shorthand => &["constant.character.escape.regexp"],
        Backreference => &["keyword.other.back-reference.regexp"],
        Anchor => &["keyword.control.anchor.regexp"],
        Group => &["punctuation.definition.group.regexp"],
        Alternation => &["keyword.operator.or.regexp"],
        Wildcard => &["constant.character.wildcard.regexp"],
        Interval | Quantifier => &["keyword.operator.quantifier.regexp"],
        Set => &["constant.other.character-class.set.regexp"],
        Comment | Directive | Text | Character | Bracket | Comma | Count | SetOperator | Flag
        | Occurrence | AddressStart | WriteFilename | ClassMarker | ClassName | Continuation
        | RegexOperator => &[],
    }
}
