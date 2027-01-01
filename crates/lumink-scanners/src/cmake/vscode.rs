//! Scope vocabulary from ms-vscode.cmake-tools 1.26.0,
//! syntaxes/CMake.tmLanguage.json. Only some commands have dedicated
//! argument rules. Generic calls and their unquoted values use the fallback.

mod words;

use super::{CMake, Command, Part, Reference, Scopes};

impl Command {
    fn scoped(self) -> bool {
        matches!(
            self,
            Self::Condition
                | Self::While
                | Self::Foreach
                | Self::List
                | Self::String
                | Self::Message
                | Self::Project
                | Self::Target
                | Self::Set
                | Self::Install
                | Self::FindArgs
                | Self::External
                | Self::ExternalProperty
                | Self::Property
                | Self::TargetProperties
        )
    }

    fn text(self) -> Scopes {
        if !self.scoped() || matches!(self, Self::Target | Self::TargetProperties) {
            &["string.unquoted.cmake"]
        } else {
            &[]
        }
    }
}

pub(super) fn vscode(_: CMake, part: Part<'_>) -> Scopes {
    match part {
        Part::Command(Command::Condition | Command::Else) => &["keyword.control.conditional.cmake"],
        Part::Command(Command::While | Command::Foreach | Command::EndLoop | Command::LoopJump) => {
            &["keyword.control.loop.cmake"]
        }
        Part::Command(Command::Definition | Command::EndDefinition) => {
            &["keyword.control.command.cmake"]
        }
        Part::Command(Command::Return) => &["keyword.control.return.cmake"],
        Part::Command(Command::Other | Command::Module) => &["entity.name.function.cmake"],
        Part::Command(_) => &["support.function.cmake"],
        Part::Open(cmd) if cmd.scoped() => &["punctuation.section.arguments.begin.cmake"],
        Part::Close(cmd) if cmd.scoped() => &["punctuation.section.arguments.end.cmake"],
        Part::Argument(cmd, text, first) => words::argument(cmd, text, first),
        Part::Text(cmd) => cmd.text(),
        Part::LineComment => &["comment.line.number-sign.cmake"],
        Part::CommentBody => &["comment.line.cmake"],
        Part::BracketComment => &["comment.block.bracket.cmake"],
        Part::CommentOpen => &["punctuation.definition.comment.begin.cmake"],
        Part::CommentClose => &["punctuation.definition.comment.end.cmake"],
        Part::BracketArgument => &["variable.parameter.cmake"],
        Part::StringOpen => &["punctuation.definition.string.begin.cmake"],
        Part::StringClose => &["punctuation.definition.string.end.cmake"],
        Part::Quoted => &["string.quoted.double.cmake"],
        Part::Escape => &["constant.character.escape.cmake"],
        Part::Variable(Reference::Normal) => &["variable.other.cmake"],
        Part::Variable(Reference::Env) => &["variable.other.env.cmake"],
        Part::Variable(Reference::Cache) => &["variable.other.cache.cmake"],
        Part::VariableBegin => &["punctuation.section.variable.begin.cmake"],
        Part::VariableEnd => &["punctuation.section.variable.end.cmake"],
        Part::VariableWord(Reference::Normal, name) => words::variable(name),
        Part::Generator => &["meta.generator-expression.cmake"],
        Part::GeneratorBegin => &["punctuation.definition.generator-expression.begin.cmake"],
        Part::GeneratorEnd => &["punctuation.definition.generator-expression.end.cmake"],
        Part::GeneratorWord => &["keyword.other.generator-expression.cmake"],
        _ => &[],
    }
}
