//! TextMate vocabularies from samuelcolvin.jinjahtml 0.21.0,
//! mblode.vscode-twig-language-2 0.13.2, ronnidc.vscode-nunjucks 1.0.2
//! and batisteo.vscode-django 2.1.0. Only template roles are mapped here.

use super::*;

pub(super) fn root(lang: JinjaFamily) -> Scopes {
    match lang {
        Jinja => &["text.html.jinja"],
        Twig => &["text.html.twig"],
        Nunjucks => &["text.html.nunjucks"],
        Django => &["text.html.django"],
    }
}

pub(super) fn vscode(lang: JinjaFamily, part: Part<'_>) -> Scopes {
    if let Part::Html(f) = part {
        return f.vscode();
    }
    match lang {
        Jinja => jinja(part),
        Twig => twig(part),
        Nunjucks => nunjucks(part),
        Django => django(part),
    }
}

fn jinja(part: Part<'_>) -> Scopes {
    match part {
        Part::Section(Section::Value) => &["variable.meta.scope.jinja"],
        Part::Section(Section::Comment) => &["comment.block.jinja"],
        Part::Section(Section::Raw) => &["comment.block.jinja.raw"],
        Part::Section(_) => &["meta.scope.jinja.tag"],
        Part::Marker(Section::Value, _) => &["variable.entity.other.jinja.delimiter"],
        Part::Marker(Section::Comment, _) => &["entity.other.jinja.delimiter.comment"],
        Part::Marker(..) => &["entity.other.jinja.delimiter.tag"],
        Part::Tag(_)
        | Part::Name(
            Name::Logical | Name::ForIn | Name::Keyword | Name::Import | Name::Attribute,
            _,
        ) => &["keyword.control.jinja"],
        Part::Name(Name::Member, _) => &["variable.other.jinja.attribute"],
        Part::Name(Name::Filter, _) => &["variable.other.jinja.filter"],
        Part::Name(Name::Test, _) => &["variable.other.jinja.test"],
        Part::Name(Name::Block, _) => &["variable.other.jinja.block"],
        Part::Name(Name::Boolean | Name::Null, _) => &["constant.language.jinja"],
        Part::Name(_, "loop" | "super" | "self" | "varargs" | "kwargs") => {
            &["variable.language.jinja"]
        }
        Part::Name(..) => &["variable.other.jinja"],
        Part::String(b'"') => &["string.quoted.double.jinja"],
        Part::String(_) => &["string.quoted.single.jinja"],
        Part::Quote(true) => &["punctuation.definition.string.begin.jinja"],
        Part::Quote(false) => &["punctuation.definition.string.end.jinja"],
        Part::Escape(text) => jinja_escape(text),
        Part::Dot | Part::Colon | Part::Pipe | Part::Comma | Part::Bracket(..) => {
            &["punctuation.other.jinja"]
        }
        Part::Assign => &["keyword.operator.assignment.jinja"],
        Part::Operator("==" | "!=" | "<" | ">" | "<=" | ">=") => {
            &["keyword.operator.comparison.jinja"]
        }
        Part::Operator(_) => &["keyword.operator.arithmetic.jinja"],
        _ => &[],
    }
}

fn jinja_escape(text: &str) -> Scopes {
    match text.as_bytes().get(1) {
        Some(b'\\') => &["constant.character.escape.backlash.jinja"],
        Some(b'"') => &["constant.character.escape.double-quote.jinja"],
        Some(b'\'') => &["constant.character.escape.single-quote.jinja"],
        Some(b'n') => &["constant.character.escape.linefeed.jinja"],
        Some(b'r') => &["constant.character.escape.return.jinja"],
        Some(b't') => &["constant.character.escape.tab.jinja"],
        Some(b'f') => &["constant.character.escape.formfeed.jinja"],
        Some(b'a') => &["constant.character.escape.bell.jinja"],
        Some(b'b') => &["constant.character.escape.backspace.jinja"],
        Some(b'v') => &["constant.character.escape.vertical-tab.jinja"],
        Some(b'x') if text.len() == 4 => &["constant.character.escape.hex.jinja"],
        Some(b'u') if text.len() == 6 => &["constant.character.escape.unicode.16-bit-hex.jinja"],
        Some(b'U') if text.len() == 10 => &["constant.character.escape.unicode.32-bit-hex.jinja"],
        _ => &[],
    }
}

fn twig(part: Part<'_>) -> Scopes {
    match part {
        Part::Section(Section::Value) => &["meta.tag.template.value.twig"],
        Part::Section(Section::Raw) => &["meta.tag.template.verbatim.twig"],
        Part::Section(Section::Comment) | Part::InlineComment => &["comment.block.twig"],
        Part::Section(_) => &["meta.tag.template.block.twig"],
        Part::Marker(Section::Comment, true) => &["punctuation.definition.comment.begin.twig"],
        Part::Marker(Section::Comment, false) => &["punctuation.definition.comment.end.twig"],
        Part::Marker(Section::Raw, _) => &["punctuation.definition.tag.twig"],
        Part::Marker(..) => &["punctuation.section.tag.twig"],
        Part::RawText => &["string.unquoted.verbatim.twig"],
        Part::Tag(_) | Part::Name(Name::Import | Name::Attribute, _) => &["keyword.control.twig"],
        Part::Name(Name::Logical, _) | Part::Operator("?" | ":") => {
            &["keyword.operator.logical.twig"]
        }
        Part::Name(Name::Bitwise, _) => &["keyword.operator.bitwise.twig"],
        Part::Name(Name::Comparison | Name::ForIn, _)
        | Part::Operator("==" | "!=" | "<" | ">" | "<=" | ">=") => {
            &["keyword.operator.comparison.twig"]
        }
        Part::Name(Name::Member, _) | Part::Segment(Name::Member) => {
            &["variable.other.property.twig"]
        }
        Part::Name(Name::Test, _) => &["support.function.twig"],
        Part::Name(Name::Filter, word) if twig_filter(word) => &["support.function.twig"],
        Part::Name(Name::Filter, _) => &["meta.function-call.other.twig"],
        Part::Name(
            Name::Call,
            "attribute"
            | "block"
            | "constant"
            | "cycle"
            | "date"
            | "dump"
            | "include"
            | "max"
            | "min"
            | "parent"
            | "random"
            | "range"
            | "source"
            | "template_from_string",
        ) => &["support.function.twig"],
        Part::Name(Name::Call | Name::Macro, _) | Part::Segment(Name::Call) => {
            &["meta.function-call.twig"]
        }
        Part::Name(Name::Boolean | Name::Null, _) => &["constant.language.twig"],
        Part::Name(..) | Part::Segment(_) => &["variable.other.twig"],
        Part::String(b'"') => &["string.quoted.double.twig"],
        Part::String(_) => &["string.quoted.single.twig"],
        Part::Quote(true) => &["punctuation.definition.string.begin.twig"],
        Part::Quote(false) => &["punctuation.definition.string.end.twig"],
        Part::Escape(_) => &["constant.character.escape.twig"],
        Part::Number(_) => &["constant.numeric.twig"],
        Part::Group(Group::Map) => &["meta.hash.twig"],
        Part::Group(Group::List) => &["meta.array.twig"],
        Part::Inside(Group::Arguments | Group::Parameters) => &["meta.function.arguments.twig"],
        Part::Bracket(Group::Map, true) => &["punctuation.section.hash.begin.twig"],
        Part::Bracket(Group::Map, false) => &["punctuation.section.hash.end.twig"],
        Part::Bracket(Group::List, true) => &["punctuation.section.array.begin.twig"],
        Part::Bracket(Group::List, false) => &["punctuation.section.array.end.twig"],
        Part::Bracket(Group::Parameters | Group::Arguments, true) => {
            &["punctuation.definition.parameters.begin.twig"]
        }
        Part::Bracket(Group::Parameters | Group::Arguments, false) => {
            &["punctuation.definition.parameters.end.twig"]
        }
        Part::Bracket(Group::Interpolation, _) => &["punctuation.section.tag.twig"],
        Part::Dot | Part::PathDot => &["punctuation.separator.property.twig"],
        Part::Comma => &["punctuation.separator.object.twig"],
        Part::Colon => &["punctuation.separator.key-value.twig"],
        Part::Assign | Part::Operator("~") => &["keyword.operator.assignment.twig"],
        Part::Pipe | Part::Operator("..") => &["keyword.operator.other.twig"],
        Part::Operator("+" | "-" | "*" | "/" | "**" | "//" | "%") => {
            &["keyword.operator.arithmetic.twig"]
        }
        Part::Operator(_) => &["keyword.operator.twig"],
        _ => &[],
    }
}

fn twig_filter(word: &str) -> bool {
    matches!(
        word,
        "default"
            | "abs"
            | "capitalize"
            | "e"
            | "escape"
            | "first"
            | "join"
            | "json_encode"
            | "url_encode"
            | "keys"
            | "last"
            | "length"
            | "lower"
            | "nl2br"
            | "number_format"
            | "raw"
            | "reverse"
            | "round"
            | "sort"
            | "striptags"
            | "title"
            | "trim"
            | "upper"
            | "batch"
            | "convert_encoding"
            | "date"
            | "date_modify"
            | "format"
            | "merge"
            | "replace"
            | "slice"
            | "split"
    )
}

fn nunjucks(part: Part<'_>) -> Scopes {
    match part {
        Part::Section(Section::Value) => &["meta.embedded.expression.nunjucks"],
        Part::Section(Section::Comment) => &["comment.block.nunjucks"],
        Part::Section(_) => &["meta.embedded.tag.nunjucks"],
        Part::Marker(Section::Comment, true) => &["punctuation.definition.comment.begin.nunjucks"],
        Part::Marker(Section::Comment, false) => &["punctuation.definition.comment.end.nunjucks"],
        Part::Marker(Section::Value, true) | Part::SplitMarker(Section::Value, true) => {
            &["punctuation.definition.expression.begin.nunjucks"]
        }
        Part::Marker(Section::Value, false) | Part::SplitMarker(Section::Value, false) => {
            &["punctuation.definition.expression.end.nunjucks"]
        }
        Part::Marker(_, true) | Part::SplitMarker(_, true) => {
            &["punctuation.definition.tag.begin.nunjucks"]
        }
        Part::Marker(_, false) | Part::SplitMarker(_, false) => {
            &["punctuation.definition.tag.end.nunjucks"]
        }
        Part::Trim => &["keyword.operator.whitespace.nunjucks"],
        Part::RawText => &["meta.embedded.block.raw.nunjucks"],
        Part::Tag(
            "switch" | "case" | "default" | "endswitch" | "if" | "elif" | "elseif" | "else"
            | "endif",
        )
        | Part::Name(Name::Keyword, "if" | "else") => &["keyword.control.conditional.nunjucks"],
        Part::Tag("for" | "endfor" | "asyncEach" | "endeach" | "asyncAll" | "endall") => {
            &["keyword.control.loop.nunjucks"]
        }
        Part::Tag("extends" | "include" | "import" | "from")
        | Part::Name(Name::Import | Name::Attribute, _) => &["keyword.control.import.nunjucks"],
        Part::Tag("block") => &["keyword.control.block.nunjucks"],
        Part::Tag("macro") => &["keyword.control.macro.nunjucks"],
        Part::Tag("filter") => &["keyword.control.filter.nunjucks"],
        Part::Tag("raw" | "verbatim" | "endraw" | "endverbatim") => {
            &["keyword.control.raw.nunjucks"]
        }
        Part::Tag(
            "set" | "endset" | "endblock" | "endmacro" | "call" | "endcall" | "endfilter",
        ) => &["keyword.control.nunjucks"],
        Part::Tag("setAsync" | "endsetAsync") => &["keyword.control.eleventy.nunjucks"],
        Part::Tag(_) => &["entity.name.tag.custom.nunjucks"],
        Part::Name(Name::Logical | Name::ForIn | Name::Keyword, _) => {
            &["keyword.operator.logical.nunjucks"]
        }
        Part::Name(Name::Member, _) => &["variable.other.property.nunjucks"],
        Part::Name(Name::Test, word) if nunjucks_test(word) => &["support.function.test.nunjucks"],
        Part::Name(Name::Test, _) => &["entity.name.function.test.nunjucks"],
        Part::Name(Name::Filter, word) if nunjucks_filter(word) => {
            &["support.function.filter.nunjucks"]
        }
        Part::Name(
            Name::Filter,
            "url"
            | "slug"
            | "slugify"
            | "log"
            | "getCollectionItem"
            | "getPreviousCollectionItem"
            | "getNextCollectionItem"
            | "inputPathToUrl"
            | "renderTransforms"
            | "renderContent",
        ) => &["support.function.filter.eleventy.nunjucks"],
        Part::Name(Name::Filter, _) => &["entity.name.function.filter.nunjucks"],
        Part::Name(Name::Call, "range" | "cycler" | "joiner" | "super" | "caller") => {
            &["support.function.builtin.nunjucks"]
        }
        Part::Name(Name::Call, _) => &["entity.name.function.nunjucks"],
        Part::Name(Name::Macro, _) => &["entity.name.function.macro.nunjucks"],
        Part::Name(Name::Parameter, _) => &["variable.parameter.nunjucks"],
        Part::Name(Name::Block, _) => &["entity.name.section.block.nunjucks"],
        Part::Name(Name::Boolean | Name::Null, _) => &["constant.language.nunjucks"],
        Part::Name(_, "loop" | "varargs" | "kwargs") => &["variable.language.nunjucks"],
        Part::Name(..) => &["variable.other.nunjucks"],
        Part::String(b'"') => &["string.quoted.double.nunjucks"],
        Part::String(_) => &["string.quoted.single.nunjucks"],
        Part::Regex => &["string.regexp.nunjucks"],
        Part::Quote(true) => &["punctuation.definition.string.begin.nunjucks"],
        Part::Quote(false) => &["punctuation.definition.string.end.nunjucks"],
        Part::Escape(_) => &["constant.character.escape.nunjucks"],
        Part::Number(_) => &["constant.numeric.nunjucks"],
        Part::Group(Group::Parameters) => &["meta.parameters.nunjucks"],
        Part::Bracket(Group::Map, true) => &["punctuation.section.braces.begin.nunjucks"],
        Part::Bracket(Group::Map, false) => &["punctuation.section.braces.end.nunjucks"],
        Part::Bracket(Group::List, true) => &["punctuation.section.brackets.begin.nunjucks"],
        Part::Bracket(Group::List, false) => &["punctuation.section.brackets.end.nunjucks"],
        Part::Bracket(Group::Parameters, true) => {
            &["punctuation.definition.parameters.begin.nunjucks"]
        }
        Part::Bracket(Group::Parameters, false) => {
            &["punctuation.definition.parameters.end.nunjucks"]
        }
        Part::Bracket(_, true) => &["punctuation.section.parens.begin.nunjucks"],
        Part::Bracket(_, false) => &["punctuation.section.parens.end.nunjucks"],
        Part::Dot => &["punctuation.accessor.nunjucks"],
        Part::Comma => &["punctuation.separator.comma.nunjucks"],
        Part::Colon => &["punctuation.separator.key-value.nunjucks"],
        Part::Assign => &["keyword.operator.assignment.nunjucks"],
        Part::Pipe => &["keyword.operator.pipe.nunjucks"],
        Part::Operator("==" | "!=" | "<" | ">" | "<=" | ">=" | "===" | "!==") => {
            &["keyword.operator.comparison.nunjucks"]
        }
        Part::Operator(_) => &["keyword.operator.arithmetic.nunjucks"],
        _ => &[],
    }
}

fn nunjucks_filter(word: &str) -> bool {
    matches!(
        word,
        "abs"
            | "batch"
            | "capitalize"
            | "center"
            | "default"
            | "d"
            | "dictsort"
            | "dump"
            | "escape"
            | "e"
            | "first"
            | "float"
            | "forceescape"
            | "groupby"
            | "indent"
            | "int"
            | "join"
            | "last"
            | "length"
            | "list"
            | "lower"
            | "nl2br"
            | "random"
            | "reject"
            | "rejectattr"
            | "replace"
            | "reverse"
            | "round"
            | "safe"
            | "select"
            | "selectattr"
            | "slice"
            | "sort"
            | "string"
            | "striptags"
            | "sum"
            | "title"
            | "trim"
            | "truncate"
            | "upper"
            | "urlencode"
            | "urlize"
            | "wordcount"
    )
}

fn nunjucks_test(word: &str) -> bool {
    matches!(
        word,
        "callable"
            | "defined"
            | "divisibleby"
            | "escaped"
            | "equalto"
            | "eq"
            | "sameas"
            | "even"
            | "falsy"
            | "ge"
            | "greaterthan"
            | "gt"
            | "le"
            | "lessthan"
            | "lt"
            | "lower"
            | "ne"
            | "null"
            | "number"
            | "odd"
            | "string"
            | "truthy"
            | "undefined"
            | "upper"
            | "iterable"
            | "mapping"
    )
}

fn django(part: Part<'_>) -> Scopes {
    match part {
        Part::Section(Section::Value) => &["storage.type.variable.django"],
        Part::Section(Section::Custom) => &["storage.type.customtemplatetag.django"],
        Part::Section(Section::Comment) => &["comment.line.number-sign.django"],
        Part::Section(_) => &["storage.type.templatetag.django"],
        Part::BlockComment => &["comment.block.django"],
        Part::Marker(Section::Comment, _) => &[],
        Part::Marker(..) => &["entity.tag.tagbraces.django"],
        Part::Tag(name) if scan::django_tag(name) => &["keyword.control.tag-name.django"],
        Part::Tag(_) => &["constant.other.tag.name.django"],
        Part::Filter => &["entity.name.function.filter.django"],
        Part::Pipe => &["entity.tag.filter-pipe.django"],
        Part::Name(Name::Filter, word) if django_filter(word) => &["keyword.control.filter.django"],
        Part::Name(Name::Filter, _) => &["constant.other.filter.django"],
        Part::Name(Name::Logical | Name::ForIn | Name::Keyword | Name::Import, _) => {
            &["keyword.operator.django"]
        }
        Part::Name(
            Name::Library,
            "cache" | "i18n" | "l10n" | "static" | "tz" | "flatpages" | "humanize" | "admin_list"
            | "admin_modify" | "admin_static" | "admin_urls" | "base" | "log",
        ) => &["constant.other.contrib.django"],
        Part::Name(..) | Part::Segment(_) | Part::Number(_) | Part::Label => {
            &["string.unquoted.tag-string.django"]
        }
        Part::String(b'"') | Part::ArgumentString(b'"') => &["string.quoted.double.html"],
        Part::String(_) | Part::ArgumentString(_) => &["string.quoted.single.html"],
        Part::Quote(true) => &["punctuation.definition.string.begin.html"],
        Part::Quote(false) => &["punctuation.definition.string.end.html"],
        Part::Dot | Part::PathDot => &["keyword.operator.getter.django"],
        Part::Colon => &["keyword.operator.filter-argument.django"],
        Part::Comma => &["keyword.operator.argument-separator.django"],
        Part::Assign => &["keyword.operator.assignment.django"],
        Part::Operator(_) => &["keyword.operator.condition.django"],
        _ => &[],
    }
}

fn django_filter(word: &str) -> bool {
    matches!(
        word,
        "STATIC_PREFIX"
            | "add"
            | "addslashes"
            | "apnumber"
            | "capfirst"
            | "center"
            | "cut"
            | "date"
            | "default"
            | "default_if_none"
            | "dictsort"
            | "dictsortreversed"
            | "divisibleby"
            | "escape"
            | "escapejs"
            | "escapeseq"
            | "filesizeformat"
            | "first"
            | "fix_ampersands"
            | "floatformat"
            | "force_escape"
            | "get_digit"
            | "intcomma"
            | "intword"
            | "iriencode"
            | "join"
            | "json_script"
            | "language_bidi"
            | "language_name"
            | "language_name_local"
            | "language_name_translated"
            | "last"
            | "length"
            | "length_is"
            | "linebreaks"
            | "linebreaksbr"
            | "linenumbers"
            | "ljust"
            | "localize"
            | "localtime"
            | "lower"
            | "make_list"
            | "naturalday"
            | "naturaltime"
            | "ordinal"
            | "phone2numeric"
            | "pluralize"
            | "pprint"
            | "random"
            | "removetags"
            | "rjust"
            | "safe"
            | "safeseq"
            | "slice"
            | "slugify"
            | "stringformat"
            | "striptags"
            | "time"
            | "timesince"
            | "timeuntil"
            | "timeutil"
            | "timezone"
            | "title"
            | "truncatechars"
            | "truncatechars_html"
            | "truncatewords"
            | "truncatewords_html"
            | "unlocalize"
            | "unordered_list"
            | "upper"
            | "urlencode"
            | "urlize"
            | "urlizetrunc"
            | "utc"
            | "wordcount"
            | "wordwrap"
            | "yesno"
    )
}
