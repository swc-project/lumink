//! Vocabulary from VS Code's shellscript/syntaxes/shell-unix-bash.tmLanguage.json.
//! Delimiter-specific heredoc names keep the static prefix so an arbitrary
//! input word never needs to become a process-lifetime scope name.
//! Bats roles follow bats-core/bats-vscode 0.1.11 (extended and variables
//! injections). Transcript roles follow Shiki's shellsession TextMate grammar.

use super::{Control, Modifier, Part, Quote, Scopes, ShellDialect, Substitution, Variable};

pub(super) fn vscode(shell: ShellDialect, part: Part) -> Scopes {
    match part {
        Part::PromptPrefix => &["entity.other.prompt-prefix.shell-session"],
        Part::Prompt => &["punctuation.separator.prompt.shell-session"],
        Part::Input => &["source.shell"],
        Part::Output => &["meta.output.shell-session"],
        Part::TestKeyword => &["keyword.control.bats"],
        Part::TestMarker | Part::TestName => &[],
        Part::Helper | Part::Hook => &["support.function.bats.builtin"],
        Part::Assertion => &["support.function.bats.assertions"],
        Part::Comment => &["comment.line.number-sign.shell"],
        Part::CommentMarker => &["punctuation.definition.comment.shell"],
        Part::Shebang if shell == ShellDialect::Bats => {
            &["comment.line.number-sign.shell", "meta.shebang.shell"]
        }
        Part::Shebang => &["meta.shebang.shell"],
        Part::ShebangMarker => &["punctuation.definition.comment.shebang.shell"],
        Part::Statement => &["meta.statement.shell"],
        Part::Command => &["meta.statement.command.shell"],
        Part::EnvCommand => &["meta.statement.command.env.shell"],
        Part::CommandName | Part::BuiltinName | Part::UnsetName => &[
            "meta.statement.command.name.shell",
            "entity.name.function.call.shell",
            "entity.name.command.shell",
        ],
        Part::Builtin | Part::Unset => &["support.function.builtin.shell"],
        Part::Return => &["keyword.control.return.shell"],
        Part::Break => &["keyword.control.break.shell"],
        Part::Continue => &["keyword.control.continue.shell"],
        Part::Argument => &["meta.argument.shell"],
        Part::Word
        | Part::ParameterOpen
        | Part::ExpansionOperator
        | Part::ExpansionBracket
        | Part::NumericWord => &[],
        Part::Unquoted | Part::UnquotedNumber | Part::UnquotedFragment => {
            &["string.unquoted.shell"]
        }
        Part::BareArgument
        | Part::Option
        | Part::DeclarationFlag
        | Part::UnsetTarget
        | Part::ArgumentFragment => &["string.unquoted.argument.shell"],
        Part::OptionDash => &["constant.other.option.dash.shell"],
        Part::OptionName => &["constant.other.option.shell"],
        Part::Wildcard => &["variable.language.special.wildcard.shell"],
        Part::Number => &["constant.numeric.shell", "constant.numeric.integer.shell"],
        Part::ArgumentNumber => &[
            "string.unquoted.argument.shell",
            "constant.numeric.shell",
            "constant.numeric.integer.shell",
        ],
        Part::ArithmeticNumber => &["constant.numeric.integer.shell"],
        Part::Escape => &["constant.character.escape.shell"],
        Part::AnsiEscape => &["constant.character.escape.ansi-c.shell"],
        Part::Continuation => &["constant.character.escape.line-continuation.shell"],

        Part::Assignment => &["meta.expression.assignment.shell"],
        Part::Declaration => &[
            "meta.statement.shell",
            "meta.expression.assignment.modified.shell",
        ],
        Part::Modifier(Modifier::Export) => &["storage.modifier.export.shell"],
        Part::Modifier(Modifier::Local) => &["storage.modifier.local.shell"],
        Part::Modifier(Modifier::Declare) => &["storage.modifier.declare.shell"],
        Part::Modifier(Modifier::Typeset | Modifier::KshType) => {
            &["storage.modifier.typeset.shell"]
        }
        Part::Modifier(Modifier::Readonly) => &["storage.modifier.readonly.shell"],
        Part::AssignName
        | Part::FixtureName
        | Part::DeclarationValue
        | Part::ArrayKey
        | Part::ArrayNumber => &["variable.other.assignment.shell"],
        Part::Assign => &["keyword.operator.assignment.shell"],
        Part::AddAssign => &["keyword.operator.assignment.compound.shell"],
        Part::ArrayBracket => &["punctuation.definition.array.shell"],
        Part::ArrayAccess => &["punctuation.definition.array.access.shell"],
        Part::Function => &["meta.function.shell"],
        Part::FunctionKeyword => &["storage.type.function.shell"],
        Part::FunctionName => &["entity.name.function.shell"],
        Part::FunctionParen => &["punctuation.definition.arguments.shell"],
        Part::FunctionBody => &["meta.function.body.shell"],
        Part::FunctionBrace => &[
            "punctuation.definition.group.shell",
            "punctuation.section.function.definition.shell",
        ],

        Part::IfBlock => &["meta.scope.if-block.shell"],
        Part::WhileBlock => &["meta.scope.while-loop.shell"],
        Part::ForHeader => &["meta.for.in.shell"],
        Part::ForArithmetic => &["meta.for.shell"],
        Part::ForName => &["variable.other.for.shell"],
        Part::SelectBlock => &["meta.scope.select-block.shell"],
        Part::SelectName => &["variable.other.loop.shell"],
        Part::Case => &["meta.case.shell"],
        Part::CasePattern => &["meta.case.entry.pattern.shell"],
        Part::CaseBody => &["meta.case.entry.body.shell"],
        Part::CaseClose => &["keyword.operator.pattern.case.shell"],
        Part::CaseDefault => &["keyword.operator.pattern.case.default.shell"],
        Part::CaseAlternative => &[
            "keyword.operator.alternation.ruby.shell",
            "punctuation.definition.regex.alternation.shell",
            "punctuation.separator.regex.alternation.shell",
        ],
        Part::CaseStar => &[
            "variable.language.special.quantifier.star.shell",
            "keyword.operator.quantifier.star.shell",
            "punctuation.definition.arbitrary-repetition.shell",
            "punctuation.definition.regex.arbitrary-repetition.shell",
        ],
        Part::CaseQuestion => &[
            "variable.language.special.quantifier.question.shell",
            "keyword.operator.quantifier.question.shell",
            "punctuation.definition.arbitrary-repetition.shell",
            "punctuation.definition.regex.arbitrary-repetition.shell",
        ],
        Part::CaseWord => &[
            "string.unquoted.pattern.shell",
            "string.regexp.unquoted.shell",
        ],
        Part::CaseEnd => &["punctuation.terminator.statement.case.shell"],
        Part::Control(control) => keyword(control),
        Part::Group => &["meta.scope.group.shell"],
        Part::GroupBrace => &["punctuation.definition.group.shell"],
        Part::Parens => &["meta.statement.shell", "meta.parenthese.group.shell"],
        Part::Paren => &["punctuation.section.parenthese.shell"],
        Part::Pipe => &["keyword.operator.pipe.shell"],
        Part::Background => &["punctuation.separator.statement.background.shell"],
        Part::And => &["punctuation.separator.statement.and.shell"],
        Part::Or => &["punctuation.separator.statement.or.shell"],
        Part::Semicolon => &["punctuation.terminator.statement.semicolon.shell"],
        Part::Operator => &["keyword.operator.logical.shell"],
        Part::Redirect | Part::DuplicatedDescriptor => &["keyword.operator.redirect.shell"],
        Part::Descriptor(2) => &["keyword.operator.redirect.stderr.shell"],
        Part::Descriptor(1) => &["keyword.operator.redirect.stdout.shell"],
        Part::Descriptor(_) => &["keyword.operator.redirect.shell"],
        Part::HereString => &["keyword.operator.herestring.shell"],
        Part::HereDoc(_) => &["keyword.operator.heredoc.shell"],
        Part::HereDocStart => &[],
        Part::HereDocQuote => &["punctuation.definition.string.heredoc.quote.shell"],
        Part::HereDocName => &["punctuation.definition.string.heredoc.delimiter.shell"],
        Part::HereDocBody { quoted, strip } => match (quoted, strip) {
            (true, true) => &["string.quoted.heredoc.indent"],
            (true, false) => &["string.quoted.heredoc.no-indent"],
            (false, true) => &["string.unquoted.heredoc.indent"],
            (false, false) => &["string.unquoted.heredoc.no-indent"],
        },

        Part::Quoted(Quote::Single) => &["string.quoted.single.shell"],
        Part::Quoted(Quote::Double) => &["string.quoted.double.shell"],
        Part::Quoted(Quote::Ansi) => &["string.quoted.single.dollar.shell"],
        Part::OpenQuote => &["punctuation.definition.string.begin.shell"],
        Part::CloseQuote => &["punctuation.definition.string.end.shell"],
        Part::Dollar(Variable::Name) => &[
            "punctuation.definition.variable.shell",
            "variable.other.normal.shell",
        ],
        Part::Dollar(Variable::Bats) => &[],
        Part::Variable(Variable::Bats) => &["support.variable.bats"],
        Part::Dollar(Variable::Digit) => &[
            "punctuation.definition.variable.shell",
            "variable.parameter.positional.shell",
        ],
        Part::Dollar(Variable::At) => &[
            "punctuation.definition.variable.shell",
            "variable.parameter.positional.all.shell",
        ],
        Part::Dollar(Variable::Special) => &[
            "punctuation.definition.variable.shell",
            "variable.language.special.shell",
        ],
        Part::Variable(Variable::Name) | Part::ParameterWord | Part::ParameterPattern => {
            &["variable.other.normal.shell"]
        }
        Part::Variable(Variable::Digit) => &["variable.parameter.positional.shell"],
        Part::Variable(Variable::At) => &["variable.parameter.positional.all.shell"],
        Part::Variable(Variable::Special) => &["variable.language.special.shell"],
        Part::Parameter => &[],
        Part::ParameterDollar(false) => &["punctuation.definition.variable.shell"],
        Part::ParameterDollar(true) => &[
            "punctuation.definition.variable.shell",
            "variable.parameter.positional.shell",
        ],
        Part::ParameterBrace(true, false) => &[
            "punctuation.section.bracket.curly.variable.begin.shell",
            "punctuation.definition.variable.shell",
        ],
        Part::ParameterBrace(true, true) => &[
            "punctuation.section.bracket.curly.variable.begin.shell",
            "punctuation.definition.variable.shell",
            "variable.parameter.positional.shell",
        ],
        Part::ParameterBrace(false, false) => &[
            "punctuation.section.bracket.curly.variable.end.shell",
            "punctuation.definition.variable.shell",
        ],
        Part::ParameterBrace(false, true) => &[
            "punctuation.section.bracket.curly.variable.end.shell",
            "punctuation.definition.variable.shell",
            "variable.parameter.positional.shell",
        ],
        Part::ParameterBody => &["meta.parameter-expansion"],
        Part::ParameterOp | Part::ParameterDefault | Part::ParameterAll => {
            &["keyword.operator.expansion.shell"]
        }
        Part::ParameterIndex => &["punctuation.section.array.shell"],
        Part::Substitution(Substitution::Command) => &["meta.scope.subshell"],
        Part::Substitution(Substitution::Braced) => &["meta.scope.group.shell"],
        Part::Substitution(Substitution::Process) => {
            &["string.interpolated.process-substitution.shell"]
        }
        Part::Substitution(Substitution::Backtick) => &["string.interpolated.backtick.shell"],
        Part::SubstitutionDelimiter(Substitution::Command, _) => {
            &["punctuation.definition.subshell.single.shell"]
        }
        Part::SubstitutionDelimiter(Substitution::Braced, _) => {
            &["punctuation.definition.group.shell"]
        }
        Part::SubstitutionDelimiter(Substitution::Process, true) => {
            &["punctuation.definition.string.begin.shell"]
        }
        Part::SubstitutionDelimiter(Substitution::Process, false) => {
            &["punctuation.definition.string.end.shell"]
        }
        Part::SubstitutionDelimiter(Substitution::Backtick, _) => {
            &["punctuation.definition.evaluation.backticks.shell"]
        }
        Part::Arithmetic => &["meta.arithmetic.shell"],
        Part::ArithmeticDelimiter | Part::ArithmeticExpansion(_) => {
            &["punctuation.section.arithmetic.double.shell"]
        }
        Part::ArithmeticOp => &["keyword.operator.arithmetic.shell"],
        Part::ArithmeticSemicolon => &["punctuation.separator.semicolon.range"],
        Part::Test => &["meta.scope.logical-expression.shell"],
        Part::TestBracket => &["punctuation.definition.logical-expression.shell"],
        Part::TestOperator | Part::Comparison => &["keyword.operator.logical.shell"],
        Part::Match => &["keyword.operator.logical.regex.shell"],
        Part::Regex => &["string.regexp.unquoted.shell"],
    }
}

fn keyword(control: Control) -> Scopes {
    match control {
        Control::If => &["keyword.control.if.shell"],
        Control::Then => &["keyword.control.then.shell"],
        Control::Else => &["keyword.control.else.shell"],
        Control::Elif => &["keyword.control.elif.shell"],
        Control::Fi => &["keyword.control.fi.shell"],
        Control::While
        | Control::Until
        | Control::Select
        | Control::LoopEnd
        | Control::Repeat
        | Control::Namespace => &["keyword.control.shell"],
        Control::Do => &["keyword.control.do.shell"],
        Control::Done => &["keyword.control.done.shell"],
        Control::For => &["keyword.control.for.shell"],
        Control::In => &["keyword.control.in.shell"],
        Control::Case => &["keyword.control.case.shell"],
        Control::Esac => &["keyword.control.esac.shell"],
    }
}
