//! VS Code's built-in better-c-syntax (34712a61), better-cpp-syntax
//! (2fe8b635), better-objc and better-objcpp (119b75fb, 5a7eb15e), NVIDIA
//! cuda-cpp (81e88eae) and Galarius/vscode-opencl 0.10.2. Where a grammar
//! interpolates user text in a scope, retain its static classification.

use super::{
    CFamily as Lang, Comment, Directive, Group as G, Item as I, Name as N, Part, Quote, Radix,
    Role as R, Word,
};
use crate::projection::Scopes;

pub(super) fn root(lang: Lang) -> Scopes {
    match lang {
        Lang::C => &["source.c"],
        Lang::Cpp => &["source.cpp"],
        Lang::ObjectiveC => &["source.objc"],
        Lang::ObjectiveCpp => &["source.objcpp"],
        Lang::Cuda => &["source.cuda-cpp"],
        Lang::OpenCl => &["source.opencl"],
    }
}

// OpenCL extends the C++ grammar but leaves its inherited scopes intact.
macro_rules! scopes {
    ($lang:expr, $($name:expr),+ $(,)?) => {
        match $lang {
            Lang::C => &[$(concat!($name, ".c")),+],
            Lang::Cpp | Lang::OpenCl => &[$(concat!($name, ".cpp")),+],
            Lang::ObjectiveC => &[$(concat!($name, ".objc")),+],
            Lang::ObjectiveCpp => &[$(concat!($name, ".objcpp")),+],
            Lang::Cuda => &[$(concat!($name, ".cuda-cpp")),+],
        }
    };
}

// Only these grammars use the split function head, parameters and body scopes.
fn modern(lang: Lang) -> bool {
    matches!(lang, Lang::Cpp | Lang::Cuda | Lang::OpenCl)
}

pub(super) fn vscode(lang: Lang, part: Part<'_>) -> Scopes {
    match part.role {
        R::Word(kind, word) => keyword(lang, kind, word),
        R::Name(name, word) => identifier(lang, name, word),
        R::FunctionSpecifier("constexpr") => scopes!(lang, "storage.modifier.constexpr"),
        R::FunctionSpecifier("noexcept") => scopes!(
            lang,
            "storage.modifier.specifier.functional.post-parameters.noexcept"
        ),
        R::ParameterScope => scopes!(
            lang,
            "punctuation.separator.namespace.access",
            "punctuation.separator.scope-resolution.parameter"
        ),
        R::Item(I::Assignment) => scopes!(lang, "meta.assignment"),
        R::AssignmentTarget => scopes!(lang, "variable.other.assignment"),
        R::DirectiveAt(true) => scopes!(lang, "punctuation.definition.storage.type"),
        R::DirectiveAt(false) => scopes!(lang, "punctuation.definition.keyword"),
        R::MethodColon => scopes!(
            lang,
            "meta.argument-type",
            "entity.name.function.name-of-parameter",
            "punctuation.separator.arguments"
        ),
        R::MessageColon => scopes!(
            lang,
            "support.function.any-method",
            "punctuation.separator.arguments"
        ),
        R::MessageCall => scopes!(lang, "meta.function-call"),
        R::Item(I::Implementation) => scopes!(lang, "meta.implementation"),
        R::Item(I::Interface) => scopes!(lang, "meta.interface-or-protocol"),
        R::Item(I::Method { definition: true }) => scopes!(lang, "meta.function-with-body"),
        R::Head(I::Method { .. }) => scopes!(lang, "meta.function"),
        R::Body(I::Implementation) => scopes!(lang, "meta.scope.implementation"),
        R::Body(I::Interface) => scopes!(lang, "meta.scope.interface"),
        R::Item(item) | R::Head(item) | R::Body(item) if modern(lang) => {
            item_scope(lang, item, part.role)
        }
        R::Body(_) => scopes!(lang, "meta.block"),
        R::QualifiedType if lang == Lang::Cuda => &["meta.qualified_type.cuda-cpp"],
        R::QualifiedType if modern(lang) => scopes!(lang, "meta.qualified-type"),
        R::Parameters if modern(lang) => match lang {
            Lang::Cuda => &[
                "meta.function.definition.parameters",
                "meta.parameter.cuda-cpp",
            ],
            _ => &["meta.function.definition.parameters", "meta.parameter.cpp"],
        },
        R::Group(g) => group(lang, g, part.replacement),
        R::Open(g) | R::Close(g) => delimiter(lang, g, matches!(part.role, R::Open(_))),
        R::Operator(op) => operator(lang, op),
        R::Pointer if modern(lang) => scopes!(lang, "storage.modifier.pointer"),
        R::Pointer => scopes!(lang, "keyword.operator"),
        R::Arrow => scopes!(lang, "punctuation.definition.function.return-type"),
        R::Inheritance if lang.objc() => {
            scopes!(lang, "punctuation.definition.entity.other.inherited-class")
        }
        R::Inheritance => scopes!(lang, "punctuation.separator.colon.inheritance"),
        R::Colon => scopes!(lang, "punctuation.separator.colon"),
        R::Comma if modern(lang) => scopes!(lang, "punctuation.separator.delimiter.comma"),
        R::Comma => scopes!(lang, "punctuation.separator.delimiter"),
        R::Semicolon => scopes!(lang, "punctuation.terminator.statement"),
        R::Directive(d) => match d {
            Directive::Include | Directive::Import => scopes!(lang, "meta.preprocessor.include"),
            Directive::Define => scopes!(lang, "meta.preprocessor.macro"),
            Directive::Pragma => scopes!(lang, "meta.preprocessor.pragma"),
            Directive::Error | Directive::Warning => scopes!(lang, "meta.preprocessor.diagnostic"),
            Directive::Conditional if modern(lang) => &[],
            Directive::Undef if modern(lang) => scopes!(lang, "meta.preprocessor.undef"),
            _ => scopes!(lang, "meta.preprocessor"),
        },
        R::DirectiveWord(d, word) => directive(lang, d, word),
        R::DirectiveMark => scopes!(lang, "punctuation.definition.directive"),
        R::Conditional if modern(lang) => &["meta.preprocessor.conditional"],
        R::Defined if modern(lang) => {
            scopes!(lang, "keyword.control.directive.conditional.defined")
        }
        R::Defined => scopes!(lang, "keyword.control.directive.conditional"),
        R::Diagnostic if modern(lang) => scopes!(lang, "string.unquoted"),
        R::Diagnostic => scopes!(lang, "string.unquoted.single"),
        R::PragmaName => scopes!(lang, "entity.other.attribute-name.pragma.preprocessor"),
        R::HeaderParameters if modern(lang) => {
            scopes!(lang, "meta.function.preprocessor.parameters")
        }
        R::MacroParen(true) if modern(lang) => {
            scopes!(lang, "punctuation.definition.parameters.begin.preprocessor")
        }
        R::MacroParen(false) if modern(lang) => {
            scopes!(lang, "punctuation.definition.parameters.end.preprocessor")
        }
        R::MacroParen(true) => scopes!(lang, "punctuation.definition.parameters.begin"),
        R::MacroParen(false) => scopes!(lang, "punctuation.definition.parameters.end"),
        R::MacroComma => scopes!(lang, "punctuation.separator.parameters"),
        R::Continuation => scopes!(lang, "constant.character.escape.line-continuation"),
        R::Comment(Comment::Line) => scopes!(lang, "comment.line.double-slash"),
        R::Comment(Comment::DocLine) => scopes!(lang, "comment.line.double-slash.documentation"),
        R::Comment(Comment::Block) => scopes!(lang, "comment.block"),
        R::Comment(Comment::DocBlock) => scopes!(lang, "comment.block.documentation"),
        R::CommentStart(Comment::Line) => scopes!(lang, "punctuation.definition.comment"),
        R::CommentStart(Comment::DocLine) => {
            scopes!(lang, "punctuation.definition.comment.documentation")
        }
        R::CommentStart(Comment::Block) => scopes!(lang, "punctuation.definition.comment.begin"),
        R::CommentStart(Comment::DocBlock) => {
            scopes!(lang, "punctuation.definition.comment.begin.documentation")
        }
        R::CommentEnd(Comment::DocBlock) => {
            scopes!(lang, "punctuation.definition.comment.end.documentation")
        }
        R::CommentEnd(_) => scopes!(lang, "punctuation.definition.comment.end"),
        R::String(Quote::Single) => scopes!(lang, "string.quoted.single"),
        R::String(Quote::Double) => scopes!(lang, "string.quoted.double"),
        R::String(Quote::Raw) => scopes!(lang, "string.quoted.double.raw"),
        R::String(Quote::Include(true)) => scopes!(lang, "string.quoted.other.lt-gt.include"),
        R::String(Quote::Include(false)) => scopes!(lang, "string.quoted.double.include"),
        R::StringStart => scopes!(lang, "punctuation.definition.string.begin"),
        R::StringEnd => scopes!(lang, "punctuation.definition.string.end"),
        R::Encoding => scopes!(lang, "meta.encoding"),
        R::Escape(true) if lang == Lang::Cpp => &["constant.character.escape"],
        R::Escape(_) => scopes!(lang, "constant.character.escape"),
        R::Placeholder if modern(lang) => &["constant.other.placeholder"],
        R::Placeholder => scopes!(lang, "constant.other.placeholder"),
        R::Prefix(Radix::Binary) => scopes!(lang, "keyword.other.unit.binary"),
        R::Prefix(Radix::Octal) => scopes!(lang, "keyword.other.unit.octal"),
        R::Prefix(Radix::Hex) => scopes!(lang, "keyword.other.unit.hexadecimal"),
        R::Digits(Radix::Decimal) => scopes!(lang, "constant.numeric.decimal"),
        R::Digits(Radix::Binary) => scopes!(lang, "constant.numeric.binary"),
        R::Digits(Radix::Hex) => scopes!(lang, "constant.numeric.hexadecimal"),
        R::Digits(Radix::Octal) => scopes!(lang, "constant.numeric.octal"),
        R::Point => scopes!(lang, "constant.numeric.decimal.point"),
        R::Exponent(true) => scopes!(lang, "keyword.other.unit.exponent.hexadecimal"),
        R::Exponent(false) => scopes!(lang, "keyword.other.unit.exponent.decimal"),
        R::ExponentSign(true, true) => scopes!(lang, "keyword.operator.minus.exponent.hexadecimal"),
        R::ExponentSign(true, false) => scopes!(lang, "keyword.operator.plus.exponent.hexadecimal"),
        R::ExponentSign(false, true) => scopes!(lang, "keyword.operator.minus.exponent.decimal"),
        R::ExponentSign(false, false) => scopes!(lang, "keyword.operator.plus.exponent.decimal"),
        R::ExponentDigits(true) => scopes!(lang, "constant.numeric.exponent.hexadecimal"),
        R::ExponentDigits(false) => scopes!(lang, "constant.numeric.exponent.decimal"),
        R::Suffix(true) if lang == Lang::Cpp => scopes!(
            lang,
            "keyword.other.suffix.literal.built-in.floating-point",
            "keyword.other.unit.suffix.floating-point"
        ),
        R::Suffix(false) if lang == Lang::Cpp => scopes!(
            lang,
            "keyword.other.suffix.literal.built-in.integer",
            "keyword.other.unit.suffix.integer"
        ),
        R::Suffix(true) => scopes!(lang, "keyword.other.unit.suffix.floating-point"),
        R::Suffix(false) => scopes!(lang, "keyword.other.unit.suffix.integer"),
        R::LiteralSuffix => scopes!(lang, "keyword.other.suffix.literal.user-defined"),
        _ => &[],
    }
}

fn directive(lang: Lang, d: Directive, word: &str) -> Scopes {
    match d {
        Directive::Include => scopes!(lang, "keyword.control.directive.include"),
        Directive::Import => scopes!(lang, "keyword.control.directive.import"),
        Directive::Define => scopes!(lang, "keyword.control.directive.define"),
        Directive::Undef => scopes!(lang, "keyword.control.directive.undef"),
        Directive::Pragma => scopes!(lang, "keyword.control.directive.pragma"),
        Directive::Error => scopes!(lang, "keyword.control.directive.diagnostic.error"),
        Directive::Warning => scopes!(lang, "keyword.control.directive.diagnostic.warning"),
        Directive::Conditional if modern(lang) => match word {
            "if" => scopes!(lang, "keyword.control.directive.conditional.if"),
            "ifdef" => scopes!(lang, "keyword.control.directive.conditional.ifdef"),
            "ifndef" => scopes!(lang, "keyword.control.directive.conditional.ifndef"),
            "else" => scopes!(lang, "keyword.control.directive.else"),
            "endif" => scopes!(lang, "keyword.control.directive.endif"),
            "elifdef" => scopes!(lang, "keyword.control.directive.elifdef"),
            "elifndef" => scopes!(lang, "keyword.control.directive.elifndef"),
            _ => scopes!(lang, "keyword.control.directive.elif"),
        },
        Directive::Conditional => scopes!(lang, "keyword.control.directive.conditional"),
        Directive::Other => scopes!(lang, "keyword.control.directive"),
    }
}

fn item_scope(lang: Lang, item: I, role: R<'_>) -> Scopes {
    macro_rules! region {
        ($name:literal) => {
            match role {
                R::Item(I::Function) => scopes!(lang, "meta.function.definition"),
                R::Item(_) => scopes!(lang, concat!("meta.block.", $name)),
                R::Head(_) => scopes!(lang, concat!("meta.head.", $name)),
                _ => scopes!(lang, concat!("meta.body.", $name)),
            }
        };
    }
    match item {
        I::Constructor => match role {
            R::Item(_) => scopes!(lang, "meta.function.definition.special.constructor"),
            R::Head(_) => scopes!(lang, "meta.head.function.definition.special.constructor"),
            _ => scopes!(lang, "meta.body.function.definition.special.constructor"),
        },
        I::Function => region!("function.definition"),
        I::Struct => region!("struct"),
        I::Class => region!("class"),
        I::Namespace => region!("namespace"),
        I::Union => region!("union"),
        I::Enum => region!("enum"),
        _ => &[],
    }
}

fn group(lang: Lang, g: G, replacement: bool) -> Scopes {
    match g {
        G::Block(_) => scopes!(lang, "meta.block"),
        G::OuterParens => scopes!(lang, "meta.parens"),
        G::Parens if modern(lang) => scopes!(lang, "meta.parens"),
        G::Parens if !replacement => scopes!(lang, "meta.parens.block"),
        G::Params if !modern(lang) => {
            scopes!(lang, "meta.function", "meta.function.definition.parameters")
        }
        G::Call if !modern(lang) => scopes!(lang, "meta.function-call"),
        G::Index if modern(lang) => &["meta.bracket.square.access"],
        G::Index => scopes!(lang, "meta.bracket.square.access"),
        G::Message => scopes!(lang, "meta.bracketed"),
        G::PropertyAttributes => scopes!(lang, "meta.property-with-attributes"),
        G::MethodType(false) => scopes!(lang, "meta.return-type"),
        G::MethodType(true) => scopes!(lang, "meta.argument-type"),
        G::Template { .. } if lang == Lang::ObjectiveCpp => &["template.definition.objcpp"],
        G::Template { .. } => scopes!(lang, "meta.template.definition"),
        G::Protocols => scopes!(lang, "meta.protocol-list"),
        G::Arguments => scopes!(lang, "meta.template.call"),
        G::Attribute if modern(lang) => scopes!(lang, "support.other.attribute"),
        G::Attribute => scopes!(lang, "meta.attribute"),
        _ => &[],
    }
}

fn delimiter(lang: Lang, g: G, open: bool) -> Scopes {
    macro_rules! pair {
        ($a:literal,$b:literal) => {
            if open {
                scopes!(lang, $a)
            } else {
                scopes!(lang, $b)
            }
        };
    }
    macro_rules! brace {
        ($suffix:literal) => {
            if open {
                scopes!(
                    lang,
                    concat!("punctuation.section.block.begin.bracket.curly.", $suffix)
                )
            } else {
                scopes!(
                    lang,
                    concat!("punctuation.section.block.end.bracket.curly.", $suffix)
                )
            }
        };
    }
    match g {
        G::Block(Some(item)) if modern(lang) => match item {
            I::Constructor => brace!("function.definition.special.constructor"),
            I::Function => brace!("function.definition"),
            I::Class => brace!("class"),
            I::Struct => brace!("struct"),
            I::Enum => brace!("enum"),
            I::Namespace => brace!("namespace"),
            I::Union => brace!("union"),
            _ => &[],
        },
        G::Block(Some(_)) if open => scopes!(
            lang,
            "meta.block",
            "punctuation.section.block.begin.bracket.curly"
        ),
        G::Block(_) | G::NestedBlock | G::Dictionary => pair!(
            "punctuation.section.block.begin.bracket.curly",
            "punctuation.section.block.end.bracket.curly"
        ),
        G::Params => pair!(
            "punctuation.section.parameters.begin.bracket.round",
            "punctuation.section.parameters.end.bracket.round"
        ),
        G::StaticAssert => pair!(
            "punctuation.section.arguments.begin.bracket.round.static-assert",
            "punctuation.section.arguments.end.bracket.round.static-assert"
        ),
        G::Defined if modern(lang) => scopes!(lang, "punctuation.section.parens.control.defined"),
        G::Parens | G::OuterParens | G::Defined | G::GnuAttribute => pair!(
            "punctuation.section.parens.begin.bracket.round",
            "punctuation.section.parens.end.bracket.round"
        ),
        G::Call if modern(lang) => pair!(
            "punctuation.section.arguments.begin.bracket.round.function.call",
            "punctuation.section.arguments.end.bracket.round.function.call"
        ),
        G::Call => pair!(
            "punctuation.section.arguments.begin.bracket.round",
            "punctuation.section.arguments.end.bracket.round"
        ),
        G::MemberCall => pair!(
            "punctuation.section.arguments.begin.bracket.round.function.member",
            "punctuation.section.arguments.end.bracket.round.function.member"
        ),
        G::Index if modern(lang) && open => &["punctuation.definition.begin.bracket.square"],
        G::Index if modern(lang) => &["punctuation.definition.end.bracket.square"],
        G::Attribute if modern(lang) => pair!(
            "punctuation.section.attribute.begin",
            "punctuation.section.attribute.end"
        ),
        G::Index | G::Attribute | G::Capture => pair!(
            "punctuation.definition.begin.bracket.square",
            "punctuation.definition.end.bracket.square"
        ),
        G::Message | G::PropertyAttributes => pair!(
            "punctuation.section.scope.begin",
            "punctuation.section.scope.end"
        ),
        G::MethodType(_) => pair!(
            "punctuation.definition.type.begin",
            "punctuation.definition.type.end"
        ),
        G::Template { .. } if lang == Lang::ObjectiveCpp => pair!(
            "meta.template.angle-brackets.start",
            "meta.template.angle-brackets.end"
        ),
        G::Template { .. } if lang == Lang::Cuda && open => {
            &["punctuation.section.angle-brackets.start.template.definition.cuda-cpp"]
        }
        G::Template { .. } => pair!(
            "punctuation.section.angle-brackets.begin.template.definition",
            "punctuation.section.angle-brackets.end.template.definition"
        ),
        G::Protocols => pair!(
            "punctuation.section.scope.begin",
            "punctuation.section.scope.end"
        ),
        G::Arguments | G::Launch => pair!(
            "punctuation.section.angle-brackets.begin.template.call",
            "punctuation.section.angle-brackets.end.template.call"
        ),
    }
}

fn identifier(lang: Lang, name: N, word: &str) -> Scopes {
    match name {
        N::Method => scopes!(lang, "meta.return-type", "entity.name.function"),
        N::MethodComponent => scopes!(lang, "entity.name.function.name-of-parameter"),
        N::MethodParameter => scopes!(lang, "meta.argument-type", "variable.parameter.function"),
        N::Selector => scopes!(lang, "support.function.any-method"),
        N::PropertyAttribute => scopes!(lang, "keyword.other.property.attribute"),
        N::Subscript if modern(lang) => &["variable.other.object"],
        N::Subscript => scopes!(lang, "variable.object"),
        N::Protocol => scopes!(lang, "support.other.protocol"),
        N::Type | N::ParameterType | N::Alias if lang == Lang::C && word.ends_with("_t") => {
            &["support.type.posix-reserved.c"]
        }
        N::ParameterType if modern(lang) => scopes!(lang, "entity.name.type.parameter"),
        N::ParameterNamespace => scopes!(lang, "entity.name.scope-resolution.parameter"),
        N::Object if lang != Lang::Cpp => scopes!(lang, "variable.other.object.access"),
        N::Field | N::Plain | N::Object if lang == Lang::Cpp => {
            if word.as_bytes()[0].is_ascii_uppercase() {
                &["variable.upper-case.cpp"]
            } else {
                &["variable.lower-case.cpp"]
            }
        }
        N::Member if modern(lang) => scopes!(lang, "variable.other.property"),
        N::Member => scopes!(lang, "variable.other.member"),
        N::Tag(I::Interface | I::Implementation) => scopes!(lang, "entity.name.type"),
        N::Tag(I::Namespace) => scopes!(lang, "entity.name.namespace"),
        N::Tag(I::Class) => scopes!(lang, "entity.name.type.class"),
        N::Tag(I::Struct) if modern(lang) => scopes!(lang, "entity.name.type.struct"),
        N::Tag(I::Enum) => scopes!(lang, "entity.name.type.enum"),
        N::Tag(I::Union) => scopes!(lang, "entity.name.type.union"),
        N::Base if lang.objc() => scopes!(lang, "entity.other.inherited-class"),
        N::Type if lang.objc() && word.starts_with("NS") => scopes!(lang, "support.class.cocoa"),
        N::Type | N::Base if modern(lang) => scopes!(lang, "entity.name.type"),
        N::TypeParameter => scopes!(lang, "entity.name.type.template"),
        N::Qualifier if lang == Lang::ObjectiveCpp => scopes!(
            lang,
            "punctuation.separator.namespace.access",
            "entity.scope.name"
        ),
        N::Namespace | N::Qualifier => scopes!(lang, "entity.name.scope-resolution"),
        N::Alias if lang.cpp() => scopes!(lang, "entity.name.type.alias"),
        N::Concept => scopes!(lang, "entity.name.type.concept"),
        N::Module => scopes!(lang, "entity.name.module"),
        N::Label => scopes!(lang, "entity.name.label"),
        N::Parameter if modern(lang) => scopes!(lang, "variable.parameter"),
        N::Parameter => scopes!(lang, "variable.parameter.probably"),
        N::Constructor => scopes!(
            lang,
            "entity.name.function.constructor",
            "entity.name.function.definition.special.constructor"
        ),
        N::Function if modern(lang) => scopes!(lang, "entity.name.function.definition"),
        N::Call | N::BuiltinCall if modern(lang) => scopes!(lang, "entity.name.function.call"),
        N::Call | N::BuiltinCall | N::Function => scopes!(lang, "entity.name.function"),
        N::MemberCall => scopes!(lang, "entity.name.function.member"),
        N::Macro | N::FunctionMacro => scopes!(lang, "entity.name.function.preprocessor"),
        N::MacroParameter => scopes!(lang, "variable.parameter.preprocessor"),
        N::Attribute if modern(lang) => match word {
            "carries_dependency" => scopes!(lang, "entity.other.attribute.carries_dependency"),
            "deprecated" => scopes!(lang, "entity.other.attribute.deprecated"),
            "fallthrough" => scopes!(lang, "entity.other.attribute.fallthrough"),
            "likely" => scopes!(lang, "entity.other.attribute.likely"),
            "maybe_unused" => scopes!(lang, "entity.other.attribute.maybe_unused"),
            "no_unique_address" => scopes!(lang, "entity.other.attribute.no_unique_address"),
            "nodiscard" => scopes!(lang, "entity.other.attribute.nodiscard"),
            "noreturn" => scopes!(lang, "entity.other.attribute.noreturn"),
            "unlikely" => scopes!(lang, "entity.other.attribute.unlikely"),
            _ => scopes!(lang, "entity.other.attribute-name"),
        },
        N::Attribute => scopes!(lang, "entity.other.attribute-name"),
        _ => &[],
    }
}

fn keyword(lang: Lang, kind: Word, word: &str) -> Scopes {
    if lang.objc() {
        match word {
            "@interface" | "@implementation" | "@protocol" | "@end" | "@class" => {
                return scopes!(lang, "storage.type");
            }
            "@property" => return scopes!(lang, "keyword.other.property"),
            "self" | "super" => return scopes!(lang, "variable.language"),
            "NSInteger" | "NSUInteger" | "CGFloat" => {
                return scopes!(lang, "support.type.cocoa.leopard");
            }
            "id" => return scopes!(lang, "storage.type.id"),
            "SEL" | "BOOL" | "Class" | "IMP" | "instancetype" => {
                return scopes!(lang, "storage.type");
            }
            _ => {}
        }
    }
    if lang == Lang::Cuda {
        match word {
            "__global__" => return &["storage.modifier.__global__.cuda-cpp"],
            "__host__" => return &["storage.modifier.__host__.cuda-cpp"],
            "__device__" => return &["storage.modifier.__device__.cuda-cpp"],
            "__shared__" => return &["storage.modifier.__shared__.cuda-cpp"],
            "__constant__" => return &["storage.modifier.__constant__.cuda-cpp"],
            "threadIdx" | "blockIdx" | "blockDim" | "gridDim" => {
                return &["variable.other.object.access.cuda-cpp"];
            }
            "warpSize" => return &["constant.language.cuda-cpp"],
            _ => {}
        }
    }
    if lang == Lang::OpenCl
        && kind == Word::Modifier
        && !matches!(word, "const" | "volatile" | "restrict")
    {
        return &["storage.modifier.specifier.functional.pre-parameters.opencl"];
    }
    match kind {
        Word::Type => {
            let primitive = matches!(
                word,
                "int"
                    | "short"
                    | "long"
                    | "signed"
                    | "unsigned"
                    | "bool"
                    | "char"
                    | "double"
                    | "float"
                    | "void"
                    | "auto"
                    | "char8_t"
                    | "char16_t"
                    | "char32_t"
                    | "wchar_t"
                    | "_Bool"
            );
            match (primitive, modern(lang)) {
                (true, true) => scopes!(
                    lang,
                    "storage.type.primitive",
                    "storage.type.built-in.primitive"
                ),
                (true, false) => scopes!(lang, "storage.type.built-in.primitive"),
                (false, _) if lang == Lang::OpenCl => {
                    &["storage.type.opencl", "storage.type.built-in.opencl"]
                }
                (false, true) if lang != Lang::Cuda => {
                    scopes!(lang, "storage.type", "storage.type.built-in")
                }
                _ => scopes!(lang, "storage.type.built-in"),
            }
        }
        Word::Control if modern(lang) => control(lang, word),
        Word::Control => scopes!(lang, "keyword.control"),
        Word::Storage | Word::Modifier if modern(lang) => match word {
            "const" => scopes!(lang, "storage.modifier.specifier.const"),
            "static" => scopes!(lang, "storage.modifier.specifier.static"),
            "volatile" => scopes!(lang, "storage.modifier.specifier.volatile"),
            "extern" => scopes!(lang, "storage.modifier.specifier.extern"),
            "inline" => scopes!(lang, "storage.modifier.specifier.inline"),
            "constexpr" if lang == Lang::Cuda => scopes!(
                lang,
                "storage.modifier.specifier.functional.pre-parameters.constexpr"
            ),
            "constexpr" => scopes!(lang, "storage.modifier.specifier.constexpr"),
            "virtual" => scopes!(
                lang,
                "storage.modifier.specifier.functional.pre-parameters.virtual"
            ),
            "final" => scopes!(lang, "storage.type.modifier.final"),
            "override" => scopes!(
                lang,
                "storage.modifier.specifier.functional.post-parameters.override"
            ),
            "public" => scopes!(lang, "storage.type.modifier.access.public"),
            "protected" => scopes!(lang, "storage.type.modifier.access.protected"),
            "private" => scopes!(lang, "storage.type.modifier.access.private"),
            _ => scopes!(lang, "storage.modifier"),
        },
        Word::Storage | Word::Modifier => scopes!(lang, "storage.modifier"),
        Word::Keyword => match word {
            "typedef" => scopes!(lang, "keyword.other.typedef"),
            "struct" => scopes!(lang, "storage.type.struct"),
            "union" => scopes!(lang, "storage.type.union"),
            "class" => scopes!(lang, "storage.type.class"),
            "enum" => scopes!(lang, "storage.type.enum"),
            "namespace" => scopes!(
                lang,
                "keyword.other.namespace.definition",
                "storage.type.namespace.definition"
            ),
            "template" => scopes!(lang, "storage.type.template"),
            "typename" => scopes!(lang, "storage.type.template.argument.typename"),
            "using" => scopes!(lang, "keyword.other.using"),
            _ => scopes!(lang, "keyword.other"),
        },
        Word::Boolean | Word::Constant if modern(lang) => match word {
            "true" => scopes!(lang, "constant.language.true"),
            "false" => scopes!(lang, "constant.language.false"),
            "nullptr" => scopes!(lang, "constant.language.nullptr"),
            "NULL" => scopes!(lang, "constant.language.NULL"),
            _ => scopes!(lang, "constant.language"),
        },
        Word::Boolean | Word::Constant => scopes!(lang, "constant.language"),
        Word::Builtin if word == "this" => scopes!(lang, "variable.language.this"),
        Word::Builtin if word == "static_assert" && lang == Lang::Cpp => {
            scopes!(lang, "keyword.other.static-assert")
        }
        Word::Builtin => scopes!(lang, "support.function"),
        Word::Operator if modern(lang) && word == "sizeof" => scopes!(
            lang,
            "keyword.operator.functionlike",
            "keyword.operator.sizeof"
        ),
        Word::Operator => scopes!(lang, "keyword.operator"),
    }
}

fn control(lang: Lang, word: &str) -> Scopes {
    match word {
        "if" => scopes!(lang, "keyword.control.if"),
        "else" => scopes!(lang, "keyword.control.else"),
        "for" => scopes!(lang, "keyword.control.for"),
        "while" => scopes!(lang, "keyword.control.while"),
        "do" => scopes!(lang, "keyword.control.do"),
        "switch" => scopes!(lang, "keyword.control.switch"),
        "case" => scopes!(lang, "keyword.control.case"),
        "default" => scopes!(lang, "keyword.control.default"),
        "break" => scopes!(lang, "keyword.control.break"),
        "continue" => scopes!(lang, "keyword.control.continue"),
        "goto" => scopes!(lang, "keyword.control.goto"),
        "return" => scopes!(lang, "keyword.control.return"),
        "throw" => scopes!(lang, "keyword.control.throw"),
        "try" => scopes!(lang, "keyword.control.try"),
        "catch" => scopes!(lang, "keyword.control.catch"),
        _ => scopes!(lang, "keyword.control"),
    }
}

fn operator(lang: Lang, op: &str) -> Scopes {
    match op {
        "=" => scopes!(lang, "keyword.operator.assignment"),
        "&=" | "^=" | "|=" | "<<=" | ">>=" => {
            scopes!(lang, "keyword.operator.assignment.compound.bitwise")
        }
        "+=" | "-=" | "*=" | "/=" | "%=" => {
            scopes!(lang, "keyword.operator.assignment.compound")
        }
        "==" | "!=" | "<" | ">" | "<=" | ">=" | "<=>" => {
            scopes!(lang, "keyword.operator.comparison")
        }
        "&&" | "||" | "!" => scopes!(lang, "keyword.operator.logical"),
        "<<" | ">>" => scopes!(lang, "keyword.operator.bitwise.shift"),
        "&" | "|" | "^" | "~" if lang == Lang::Cpp => scopes!(lang, "keyword.operator.bitwise"),
        "?" | ":" => scopes!(lang, "keyword.operator.ternary"),
        "." | ".*" => scopes!(lang, "punctuation.separator.dot-access"),
        "->" | "->*" => scopes!(lang, "punctuation.separator.pointer-access"),
        "::" if lang == Lang::ObjectiveCpp => scopes!(
            lang,
            "punctuation.separator.namespace.access",
            "punctuation.separator.namespace.access"
        ),
        "::" => scopes!(
            lang,
            "punctuation.separator.namespace.access",
            "punctuation.separator.scope-resolution"
        ),
        "++" => scopes!(lang, "keyword.operator.increment"),
        "--" => scopes!(lang, "keyword.operator.decrement"),
        "+" | "-" | "*" | "/" | "%" if lang == Lang::Cpp => {
            scopes!(lang, "keyword.operator.arithmetic")
        }
        _ => scopes!(lang, "keyword.operator"),
    }
}
