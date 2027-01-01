use crate::{markup::Kind, projection::Scopes};

use super::Fragment::{self, *};

impl Fragment {
    // zed-extensions/ruby 0.16.23, languages/ruby/highlights.scm.
    pub(crate) fn zed(self) -> Option<Kind> {
        Some(match self {
            Name | AssignmentName | Global | GlobalSpecial => Kind::Variable,
            Constant | Namespace => Kind::Type,
            Uppercase => Kind::Constant,
            Instance => Kind::InstanceVariable,
            ClassVariable => Kind::ClassVariable,
            SelfRef | Super => Kind::SpecialVariable,
            Method | Command | Kernel | SpecialMethod => Kind::Method,
            Definition => Kind::MethodDefinition,
            Parameter => Kind::Parameter,
            Conditional => Kind::ControlConditional,
            Repeat => Kind::ControlRepeat,
            Jump => Kind::ControlReturn,
            Do | End | Visibility => Kind::Keyword,
            Declare | Class | Module | Alias => Kind::FunctionKeyword,
            Exception | Raise => Kind::Exception,
            Include | Defined => Kind::Builtin,
            Import => Kind::Import,
            BuiltinConstant | Nil => Kind::BuiltinConstant,
            Boolean => Kind::Boolean,
            Number => Kind::Number,
            Symbol | KeyName | KeyColon | Symbols => Kind::StringSymbol,
            Single | Double | CommandString | PercentString | PercentInterpolated | Words
            | WordsInterpolated => Kind::String,
            Regex => Kind::Regex,
            Interpolation => Kind::Embedded,
            BeginInterpolation | EndInterpolation => Kind::Special,
            Escape => Kind::Escape,
            Comment => Kind::Comment,
            Parenthesis | ArrayStart | ArrayEnd | BraceStart | BraceEnd | Bar => Kind::Bracket,
            Dot | Path | Comma | Semicolon | ParameterSeparator => Kind::Delimiter,
            Arithmetic | Compare | Logical | Assign | Compound | Arrow | Other | Colon => {
                Kind::Operator
            }
            LogicalWord => Kind::KeywordOperator,
            Call | Parameters | Key | Sigil | SymbolMark | StringStart | StringEnd | RegexMark
            | CommentMark | EmbeddedRuby => return None,
        })
    }

    // Shopify/ruby-lsp, vscode/grammars/ruby.cson.json. The template already
    // supplies the embedded Ruby root. Plain identifiers inherit that scope.
    pub(crate) fn vscode(self) -> Scopes {
        match self {
            Name | Uppercase | KeyName | Command => &[],
            AssignmentName => &["variable.ruby"],
            Namespace => &["support.class.ruby"],
            Constant => &["variable.other.constant.ruby"],
            Instance => &["variable.other.readwrite.instance.ruby"],
            ClassVariable => &["variable.other.readwrite.class.ruby"],
            Global => &["variable.other.readwrite.global.ruby"],
            GlobalSpecial => &["variable.other.readwrite.global.pre-defined.ruby"],
            Sigil => &["punctuation.definition.variable.ruby"],
            SelfRef => &["variable.language.self.ruby"],
            Super | Jump | Defined | Alias => &["keyword.control.pseudo-method.ruby"],
            Method | Definition => &["entity.name.function.ruby"],
            Call => &["meta.function-call.ruby"],
            Kernel => &["support.function.kernel.ruby"],
            Parameters => &["meta.block.parameters.ruby"],
            Parameter => &["variable.other.block.ruby"],
            Bar | ParameterSeparator => &["punctuation.separator.variable.ruby"],
            Conditional | Repeat | End | Exception => &["keyword.control.ruby"],
            Do => &["keyword.control.start-block.ruby"],
            Declare => &["keyword.control.def.ruby"],
            Class => &["meta.class.ruby", "keyword.control.class.ruby"],
            Module => &["meta.module.ruby", "keyword.control.module.ruby"],
            Raise | Visibility | Include | Import | SpecialMethod => {
                &["keyword.other.special-method.ruby"]
            }
            BuiltinConstant => &["variable.language.ruby"],
            Boolean => &["constant.language.boolean.ruby"],
            Nil => &["constant.language.nil.ruby"],
            Number => &["constant.numeric.ruby"],
            Symbol | Symbols => &["constant.language.symbol.ruby"],
            SymbolMark => &["punctuation.definition.constant.ruby"],
            Key => &["constant.language.symbol.hashkey.ruby"],
            KeyColon => &["punctuation.definition.constant.hashkey.ruby"],
            Single => &["string.quoted.single.ruby"],
            Double => &["string.quoted.double.interpolated.ruby"],
            CommandString => &["string.interpolated.ruby"],
            PercentString | Words => &["string.quoted.other.ruby"],
            PercentInterpolated | WordsInterpolated => &["string.quoted.other.interpolated.ruby"],
            StringStart => &["punctuation.definition.string.begin.ruby"],
            StringEnd => &["punctuation.definition.string.end.ruby"],
            Regex => &["string.regexp.interpolated.ruby"],
            RegexMark => &["punctuation.section.regexp.ruby"],
            Interpolation => &["meta.embedded.line.ruby"],
            BeginInterpolation => &["punctuation.section.embedded.begin.ruby"],
            EndInterpolation => &["punctuation.section.embedded.end.ruby"],
            EmbeddedRuby => &["source.ruby"],
            Escape => &["constant.character.escape.ruby"],
            Comment => &["comment.line.number-sign.ruby"],
            CommentMark => &["punctuation.definition.comment.ruby"],
            Parenthesis => &["punctuation.section.function.ruby"],
            ArrayStart => &["punctuation.section.array.begin.ruby"],
            ArrayEnd => &["punctuation.section.array.end.ruby"],
            BraceStart => &["punctuation.section.scope.begin.ruby"],
            BraceEnd => &["punctuation.section.scope.end.ruby"],
            Dot => &["punctuation.separator.method.ruby"],
            Path => &["punctuation.separator.namespace.ruby"],
            Comma => &["punctuation.separator.object.ruby"],
            Semicolon => &["punctuation.separator.statement.ruby"],
            Colon => &["punctuation.separator.other.ruby"],
            Arithmetic => &["keyword.operator.arithmetic.ruby"],
            Compare => &["keyword.operator.comparison.ruby"],
            Logical | LogicalWord => &["keyword.operator.logical.ruby"],
            Assign => &["keyword.operator.assignment.ruby"],
            Compound => &["keyword.operator.assignment.augmented.ruby"],
            Arrow => &["punctuation.separator.key-value"],
            Other => &["keyword.operator.other.ruby"],
        }
    }
}
