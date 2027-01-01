//! VS Code make/syntaxes/make.tmLanguage.json (make.tmbundle 1d4c0b54).
//! Keep the editor's published spelling of the comma scope for theme matching.

use super::{Makefile, Part, Scopes};

pub(super) fn vscode(_: Makefile, part: Part<'_>) -> Scopes {
    match part {
        Part::Script(fragment) => fragment.vscode(),
        Part::Comment => &["comment.line.number-sign.makefile"],
        Part::Hash => &["punctuation.definition.comment.makefile"],
        Part::Indent => &["punctuation.whitespace.comment.leading.makefile"],
        Part::Continuation => &["constant.character.escape.continuation.makefile"],
        Part::Conditional => &["meta.scope.conditional.makefile"],
        Part::Condition => &["meta.scope.condition.makefile"],
        Part::ElseIf => directive("else"),
        Part::Directive(word) => directive(word),
        Part::Variable => &["variable.other.makefile"],
        Part::BuiltinVariable | Part::Short => &["variable.language.makefile"],
        Part::Operator | Part::Colon => &["punctuation.separator.key-value.makefile"],
        Part::Rule => &["meta.scope.target.makefile"],
        Part::Target(name) => target(name),
        Part::Prerequisites => &["meta.scope.prerequisites.makefile"],
        Part::Placeholder => &["constant.other.placeholder.makefile"],
        Part::Comma => &["punctuation.separator.delimeter.comma.makefile"],
        Part::Reference => &["string.interpolated.makefile"],
        Part::Marker => &["punctuation.definition.variable.makefile"],
        Part::Call => &["meta.scope.function-call.makefile"],
        Part::Function(name) => function(name),
        Part::Recipe => &["meta.scope.recipe.makefile"],
        Part::Flags(flags) => flags_scope(flags),
        Part::Shell => &["source.shell"],
        Part::Dollar
        | Part::Bracket
        | Part::Separator
        | Part::Flag
        | Part::Automatic
        | Part::AssignmentName
        | Part::Name(_)
        | Part::Pattern
        | Part::Text
        | Part::Diagnostic(_)
        | Part::ConditionWord
        | Part::Substitution => &[],
    }
}

fn directive(word: &str) -> Scopes {
    match word {
        "include" | "-include" | "sinclude" => &["keyword.control.include.makefile"],
        "vpath" => &["keyword.control.vpath.makefile"],
        "override" => &["keyword.control.override.makefile"],
        "define" => &["keyword.control.define.makefile"],
        "endef" => &["keyword.control.endef.makefile"],
        "export" => &["keyword.control.export.makefile"],
        "unexport" => &["keyword.control.unexport.makefile"],
        "private" => &["keyword.control.private.makefile"],
        "undefine" => &["keyword.control.undefine.makefile"],
        "ifeq" => &["keyword.control.ifeq.makefile"],
        "ifneq" => &["keyword.control.ifneq.makefile"],
        "ifdef" => &["keyword.control.ifdef.makefile"],
        "ifndef" => &["keyword.control.ifndef.makefile"],
        "else" => &["keyword.control.else.makefile"],
        "endif" => &["keyword.control.endif.makefile"],
        "load" => &["keyword.control.load.makefile"],
        _ => &["keyword.control.makefile"],
    }
}

fn flags_scope(flags: &str) -> Scopes {
    match flags {
        "@" => &["keyword.control.@.makefile"],
        "+" => &["keyword.control.+.makefile"],
        "-" => &["keyword.control.-.makefile"],
        "@+" => &["keyword.control.@+.makefile"],
        "@-" => &["keyword.control.@-.makefile"],
        "+@" => &["keyword.control.+@.makefile"],
        "-@" => &["keyword.control.-@.makefile"],
        "+-" => &["keyword.control.+-.makefile"],
        "-+" => &["keyword.control.-+.makefile"],
        "@+-" => &["keyword.control.@+-.makefile"],
        "@-+" => &["keyword.control.@-+.makefile"],
        "+@-" => &["keyword.control.+@-.makefile"],
        "+-@" => &["keyword.control.+-@.makefile"],
        "-@+" => &["keyword.control.-@+.makefile"],
        "-+@" => &["keyword.control.-+@.makefile"],
        _ => &["keyword.control.makefile"],
    }
}

fn target(name: &str) -> Scopes {
    match name {
        ".PHONY" => &["support.function.target.PHONY.makefile"],
        ".SUFFIXES" => &["support.function.target.SUFFIXES.makefile"],
        ".DEFAULT" => &["support.function.target.DEFAULT.makefile"],
        ".PRECIOUS" => &["support.function.target.PRECIOUS.makefile"],
        ".INTERMEDIATE" => &["support.function.target.INTERMEDIATE.makefile"],
        ".SECONDARY" => &["support.function.target.SECONDARY.makefile"],
        ".SECONDEXPANSION" => &["support.function.target.SECONDEXPANSION.makefile"],
        ".DELETE_ON_ERROR" => &["support.function.target.DELETE_ON_ERROR.makefile"],
        ".IGNORE" => &["support.function.target.IGNORE.makefile"],
        ".LOW_RESOLUTION_TIME" => &["support.function.target.LOW_RESOLUTION_TIME.makefile"],
        ".SILENT" => &["support.function.target.SILENT.makefile"],
        ".EXPORT_ALL_VARIABLES" => &["support.function.target.EXPORT_ALL_VARIABLES.makefile"],
        ".NOTPARALLEL" => &["support.function.target.NOTPARALLEL.makefile"],
        ".ONESHELL" => &["support.function.target.ONESHELL.makefile"],
        ".POSIX" => &["support.function.target.POSIX.makefile"],
        ".NOTINTERMEDIATE" => &["support.function.target.NOTINTERMEDIATE.makefile"],
        _ => &["entity.name.function.target.makefile"],
    }
}

fn function(name: &str) -> Scopes {
    match name {
        "subst" => &["support.function.subst.makefile"],
        "patsubst" => &["support.function.patsubst.makefile"],
        "strip" => &["support.function.strip.makefile"],
        "findstring" => &["support.function.findstring.makefile"],
        "filter" => &["support.function.filter.makefile"],
        "filter-out" => &["support.function.filter-out.makefile"],
        "sort" => &["support.function.sort.makefile"],
        "word" => &["support.function.word.makefile"],
        "words" => &["support.function.words.makefile"],
        "wordlist" => &["support.function.wordlist.makefile"],
        "firstword" => &["support.function.firstword.makefile"],
        "lastword" => &["support.function.lastword.makefile"],
        "dir" => &["support.function.dir.makefile"],
        "notdir" => &["support.function.notdir.makefile"],
        "suffix" => &["support.function.suffix.makefile"],
        "basename" => &["support.function.basename.makefile"],
        "addsuffix" => &["support.function.addsuffix.makefile"],
        "addprefix" => &["support.function.addprefix.makefile"],
        "join" => &["support.function.join.makefile"],
        "wildcard" => &["support.function.wildcard.makefile"],
        "realpath" => &["support.function.realpath.makefile"],
        "abspath" => &["support.function.abspath.makefile"],
        "info" => &["support.function.info.makefile"],
        "error" => &["support.function.error.makefile"],
        "warning" => &["support.function.warning.makefile"],
        "shell" => &["support.function.shell.makefile"],
        "foreach" => &["support.function.foreach.makefile"],
        "if" => &["support.function.if.makefile"],
        "or" => &["support.function.or.makefile"],
        "and" => &["support.function.and.makefile"],
        "intcmp" => &["support.function.intcmp.makefile"],
        "let" => &["support.function.let.makefile"],
        "call" => &["support.function.call.makefile"],
        "eval" => &["support.function.eval.makefile"],
        "value" => &["support.function.value.makefile"],
        "file" => &["support.function.file.makefile"],
        "guile" => &["support.function.guile.makefile"],
        "origin" => &["support.function.origin.makefile"],
        "flavor" => &["support.function.flavor.makefile"],
        _ => &["support.function.makefile"],
    }
}
