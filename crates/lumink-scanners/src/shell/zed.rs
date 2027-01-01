use super::{Kind, Modifier, Part, ShellDialect, Substitution, Variable};

pub(super) fn zed(shell: ShellDialect, part: Part) -> Option<Kind> {
    if shell == ShellDialect::Bats {
        return bats(part);
    }
    if shell == ShellDialect::Ksh
        && matches!(part, Part::Modifier(Modifier::Typeset | Modifier::KshType))
    {
        return Some(Kind::Keyword);
    }
    common(part)
}

// nertzy/zed-bats 0.1.1, languages/bats/highlights.scm. Bats singles
// out command and hook names, but does not capture every bare word.
fn bats(part: Part) -> Option<Kind> {
    Some(match part {
        Part::Control(_) | Part::Modifier(_) | Part::TestKeyword | Part::TestMarker => {
            Kind::Keyword
        }
        Part::Helper | Part::BuiltinName | Part::Hook => Kind::BuiltinFunction,
        Part::Assertion => Kind::Function,
        Part::Variable(Variable::Bats | Variable::Digit) | Part::FixtureName => {
            Kind::SpecialVariable
        }
        Part::TestName => Kind::String,
        Part::ArithmeticExpansion(false) => Kind::Bracket,
        Part::HereDocStart => Kind::SpecialString,
        Part::CaseEnd | Part::Background => Kind::Delimiter,
        Part::TestOperator | Part::HereString | Part::HereDoc(true) | Part::ParameterDefault => {
            Kind::Operator
        }
        Part::SubstitutionDelimiter(_, true)
        | Part::SubstitutionDelimiter(Substitution::Backtick, false) => Kind::Special,
        Part::Word
        | Part::Unquoted
        | Part::DeclarationValue
        | Part::ArrayKey
        | Part::ParameterWord
        | Part::DeclarationFlag
        | Part::BareArgument
        | Part::ParameterAll
        | Part::ExpansionOperator
        | Part::ParameterBrace(false, _)
        | Part::SubstitutionDelimiter(_, false) => return None,
        _ => return common(part),
    })
}

fn common(part: Part) -> Option<Kind> {
    Some(match part {
        Part::Prompt => Kind::Special,
        Part::Input => Kind::Embedded,
        Part::Comment => Kind::Comment,
        Part::Shebang => Kind::Directive,
        Part::Word
        | Part::Unquoted
        | Part::DeclarationValue
        | Part::ArrayKey
        | Part::ParameterAll
        | Part::DeclarationFlag
        | Part::BareArgument
        | Part::Quoted(_)
        | Part::ParameterWord
        | Part::HereDocStart
        | Part::HereDocBody { .. } => Kind::String,
        Part::CommandName | Part::FunctionName => Kind::Function,
        Part::Unset
        | Part::Modifier(Modifier::Export | Modifier::Local | Modifier::Declare)
        | Part::FunctionKeyword => Kind::Keyword,
        Part::Control(_) => Kind::Control,
        Part::Variable(Variable::At | Variable::Special) => Kind::SpecialVariable,
        Part::AssignName
        | Part::ForName
        | Part::SelectName
        | Part::Variable(_)
        | Part::UnsetTarget => Kind::Variable,
        Part::Number
        | Part::UnquotedNumber
        | Part::ArgumentNumber
        | Part::ArithmeticNumber
        | Part::NumericWord
        | Part::ArrayNumber
        | Part::Descriptor(_)
        | Part::DuplicatedDescriptor => Kind::Number,
        Part::Option => Kind::Constant,
        Part::CaseWord | Part::Regex | Part::ParameterPattern => Kind::Regex,
        Part::Parameter | Part::Substitution(_) => Kind::Embedded,
        Part::Pipe
        | Part::CaseAlternative
        | Part::Background
        | Part::And
        | Part::Or
        | Part::Operator
        | Part::Assign
        | Part::AddAssign
        | Part::HereDoc(false)
        | Part::ExpansionOperator
        | Part::Redirect
        | Part::ParameterOp
        | Part::ArithmeticOp
        | Part::Comparison
        | Part::Match => Kind::Operator,
        Part::Semicolon | Part::ArithmeticSemicolon => Kind::Delimiter,
        Part::TestOperator => Kind::Test,
        Part::FunctionParen
        | Part::FunctionBrace
        | Part::ArrayBracket
        | Part::ArrayAccess
        | Part::CaseClose
        | Part::ExpansionBracket
        | Part::GroupBrace
        | Part::Paren
        | Part::TestBracket
        | Part::ParameterIndex
        | Part::ArithmeticDelimiter => Kind::Bracket,
        Part::Dollar(_)
        | Part::ParameterOpen
        | Part::ParameterBrace(false, _)
        | Part::SubstitutionDelimiter(Substitution::Command | Substitution::Braced, _)
        | Part::ArithmeticExpansion(_) => Kind::Special,
        _ => return None,
    })
}
