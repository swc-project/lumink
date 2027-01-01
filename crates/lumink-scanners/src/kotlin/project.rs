use super::{Kind, Kotlin, Part, Scopes};

pub(super) fn zed(_: Kotlin, part: Part) -> Option<Kind> {
    use Part::*;
    Some(match part {
        Identifier => Kind::Variable,
        Implicit | SelfRef | Field => Kind::BuiltinVariable,
        Property => Kind::Property,
        EnumEntry => Kind::Constant,
        Type => Kind::Type,
        BuiltinType => Kind::BuiltinType,
        Package => Kind::Namespace,
        Include => Kind::Include,
        Label => Kind::Label,
        Function | Call => Kind::Function,
        Accessor | BuiltinCall => Kind::BuiltinFunction,
        Constructor | Initializer => Kind::Constructor,
        Parameter => Kind::Parameter,
        LineComment | BlockComment(_) => Kind::Comment,
        Doc => Kind::Doc,
        Float => Kind::Float,
        Integer | Hex | Binary | Unsuffixed => Kind::Number,
        Null | Boolean => Kind::Boolean,
        Character => Kind::Character,
        String => Kind::String,
        CharacterEscape => Kind::Escape,
        Regex => Kind::Regex,
        PackageKeyword | ImportKeyword | Class | Object | Alias | Binding | Modifier | Control
        | Catch => Kind::Keyword,
        Fun => Kind::Fun,
        Jump => Kind::Return,
        Attribute => Kind::Attribute,
        Symbol | WordOperator | Arrow | Compare | Assign | Compound | Arithmetic | Logic
        | Increment | Range => Kind::Operator,
        Bracket => Kind::Bracket,
        Delimiter => Kind::Delimiter,
        Begin | End | Dollar => Kind::Special,
        Hole => Kind::None,
        DocTag | DocParameter | Import | Path | Wildcard | ClassName | ObjectName | Receiver
        | TypeName | Reference | Annotation | Site | JumpKeyword | Escape | Substitution
        | Expression => return None,
    })
}

// VS Code fwcd.kotlin 0.2.36, syntaxes/kotlin.tmLanguage.json. Both files
// and scripts use source.kotlin. Template delimiters have no language suffix.
pub(super) fn vscode(_: Kotlin, part: Part) -> Scopes {
    use Part::*;
    match part {
        LineComment => &["comment.line.double-slash.kotlin"],
        BlockComment(false) => &["comment.block.kotlin"],
        BlockComment(true) => &["comment.block.javadoc.kotlin"],
        DocTag => &["keyword.other.documentation.javadoc.kotlin"],
        DocParameter => &["variable.parameter.kotlin"],
        Package => &["meta.package.kotlin"],
        PackageKeyword => &["keyword.hard.package.kotlin"],
        Import => &["meta.import.kotlin"],
        ImportKeyword | Catch | Initializer | Field => &["keyword.soft.kotlin"],
        Path => &["entity.name.package.kotlin"],
        Wildcard => &["variable.language.wildcard.kotlin"],
        SelfRef => &["variable.language.this.kotlin"],
        ClassName => &["entity.name.type.class.kotlin"],
        ObjectName => &["entity.name.type.object.kotlin"],
        Receiver => &["entity.name.type.class.extension.kotlin"],
        TypeName => &["entity.name.type.kotlin"],
        Function => &["entity.name.function.declaration.kotlin"],
        Call => &["entity.name.function.call.kotlin"],
        Reference => &["entity.name.function.reference.kotlin"],
        Annotation => &["entity.name.type.annotation.kotlin"],
        Site => &["entity.name.type.annotation-site.kotlin"],
        Class => &["keyword.hard.class.kotlin"],
        Object => &["keyword.hard.object.kotlin"],
        Alias => &["keyword.hard.typealias.kotlin"],
        Fun => &["keyword.hard.fun.kotlin"],
        Binding | WordOperator => &["keyword.hard.kotlin"],
        Modifier | Accessor => &["storage.modifier.other.kotlin"],
        Control | JumpKeyword => &["keyword.control.kotlin"],
        Boolean => &["constant.language.boolean.kotlin"],
        Null => &["constant.language.null.kotlin"],
        Integer | Float => &["constant.numeric.decimal.kotlin"],
        Binary => &["constant.numeric.binary.kotlin"],
        Hex => &["constant.numeric.hex.kotlin"],
        Character => &["string.quoted.single.kotlin"],
        String => &["string.quoted.double.kotlin"],
        CharacterEscape | Escape => &["constant.character.escape.kotlin"],
        Substitution => &["variable.string-escape.kotlin"],
        Expression => &["meta.template.expression.kotlin"],
        Begin => &["punctuation.definition.template-expression.begin"],
        End => &["punctuation.definition.template-expression.end"],
        Arrow => &["storage.type.function.arrow.kotlin"],
        Compare => &["keyword.operator.comparison.kotlin"],
        Assign => &["keyword.operator.assignment.kotlin"],
        Compound => &["keyword.operator.assignment.arithmetic.kotlin"],
        Arithmetic => &["keyword.operator.arithmetic.kotlin"],
        Logic => &["keyword.operator.logical.kotlin"],
        Increment => &["keyword.operator.increment-decrement.kotlin"],
        Range => &["keyword.operator.range.kotlin"],
        Doc | Include | Identifier | Implicit | Label | Property | EnumEntry | Parameter | Type
        | BuiltinType | Constructor | BuiltinCall | Attribute | Jump | Unsuffixed | Regex
        | Dollar | Hole | Bracket | Delimiter | Symbol => &[],
    }
}
