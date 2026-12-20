//! Vocabulary from caius/zed-make 1.1.2 languages/make/highlights.scm.
//! Its "clean" captures are predicate helpers. Emit the matched category
//! once, including for standard targets covered twice by the query.

use super::{Kind, Makefile, Part};

pub(super) fn zed(_: Makefile, part: Part<'_>) -> Option<Kind> {
    Some(match part {
        Part::Script(fragment) => return fragment.zed().map(Into::into),
        Part::Comment => Kind::Comment,
        Part::Operator | Part::Substitution | Part::Flag => Kind::Operator,
        Part::Colon | Part::Separator | Part::Comma => Kind::Delimiter,
        Part::Bracket => Kind::Bracket,
        Part::Dollar | Part::Automatic => Kind::Special,
        Part::AssignmentName | Part::Text => Kind::String,
        Part::Directive("include" | "sinclude" | "-include") => Kind::Import,
        Part::ConditionWord
        | Part::Directive("ifeq" | "ifneq" | "ifdef" | "ifndef" | "else" | "endif") => {
            Kind::Conditional
        }
        Part::Directive(_) => Kind::Keyword,
        Part::Function("if" | "or" | "and" | "intcmp") => Kind::Conditional,
        Part::Function("error" | "warning" | "info") => Kind::Exception,
        Part::Function(_) => Kind::Definition,
        Part::Diagnostic("error") => Kind::Danger,
        Part::Diagnostic("warning") => Kind::Warning,
        Part::Diagnostic(_) => Kind::Note,
        Part::Pattern => Kind::Regex,
        Part::Target(name) if standard_target(name) => Kind::Macro,
        Part::Name(name) if builtin(name) => Kind::Builtin,
        Part::Name(_) => Kind::Constant,
        _ => return None,
    })
}

fn standard_target(name: &str) -> bool {
    matches!(
        name,
        "all"
            | "install"
            | "install-html"
            | "install-dvi"
            | "install-pdf"
            | "install-ps"
            | "uninstall"
            | "install-strip"
            | "clean"
            | "distclean"
            | "mostlyclean"
            | "maintainer-clean"
            | "TAGS"
            | "info"
            | "dvi"
            | "html"
            | "pdf"
            | "ps"
            | "dist"
            | "check"
            | "installcheck"
            | "installdirs"
            | ".PHONY"
            | ".SUFFIXES"
            | ".DEFAULT"
            | ".PRECIOUS"
            | ".INTERMEDIATE"
            | ".SECONDARY"
            | ".SECONDEXPANSION"
            | ".DELETE_ON_ERROR"
            | ".IGNORE"
            | ".LOW_RESOLUTION_TIME"
            | ".SILENT"
            | ".EXPORT_ALL_VARIABLES"
            | ".NOTPARALLEL"
            | ".ONESHELL"
            | ".POSIX"
            | ".NOTINTERMEDIATE"
    )
}

fn builtin(name: &str) -> bool {
    matches!(
        name,
        "AR" | "AS"
            | "CC"
            | "CXX"
            | "CPP"
            | "FC"
            | "M2C"
            | "PC"
            | "CO"
            | "GET"
            | "LEX"
            | "YACC"
            | "LINT"
            | "MAKEINFO"
            | "TEX"
            | "TEXI2DVI"
            | "WEAVE"
            | "CWEAVE"
            | "TANGLE"
            | "CTANGLE"
            | "RM"
            | "ARFLAGS"
            | "ASFLAGS"
            | "CFLAGS"
            | "CXXFLAGS"
            | "COFLAGS"
            | "CPPFLAGS"
            | "FFLAGS"
            | "GFLAGS"
            | "LDFLAGS"
            | "LDLIBS"
            | "LFLAGS"
            | "YFLAGS"
            | "PFLAGS"
            | "RFLAGS"
            | "LINTFLAGS"
            | "PRE_INSTALL"
            | "POST_INSTALL"
            | "NORMAL_INSTALL"
            | "PRE_UNINSTALL"
            | "POST_UNINSTALL"
            | "NORMAL_UNINSTALL"
            | "MAKEFILE_LIST"
            | "MAKE_RESTARTS"
            | "MAKE_TERMOUT"
            | "MAKE_TERMERR"
            | ".DEFAULT_GOAL"
            | ".RECIPEPREFIX"
            | ".EXTRA_PREREQS"
            | ".VARIABLES"
            | ".FEATURES"
            | ".INCLUDE_DIRS"
            | ".LOADED"
            | "VPATH"
    )
}
