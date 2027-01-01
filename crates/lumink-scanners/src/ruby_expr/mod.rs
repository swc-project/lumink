//! Ruby expressions in markup templates. A host supplies a bounded slice and
//! the enclosing scope, so a truncated Ruby literal cannot eat a template end.

mod literal;
mod project;
mod scan;

use std::ops::Range;

use crate::projection::Sink;

#[derive(Clone, Copy)]
pub(crate) enum Fragment {
    Name,
    AssignmentName,
    Namespace,
    Constant,
    Uppercase,
    Instance,
    ClassVariable,
    Global,
    GlobalSpecial,
    Sigil,
    SelfRef,
    Super,
    Method,
    Command,
    Call,
    Definition,
    Kernel,
    SpecialMethod,
    Parameters,
    Parameter,
    Bar,
    ParameterSeparator,
    Conditional,
    Repeat,
    Jump,
    Do,
    End,
    Declare,
    Class,
    Module,
    Alias,
    Exception,
    Raise,
    Visibility,
    Include,
    Import,
    Defined,
    BuiltinConstant,
    Boolean,
    Nil,
    Number,
    Symbol,
    SymbolMark,
    Key,
    KeyName,
    KeyColon,
    Single,
    Double,
    CommandString,
    PercentString,
    PercentInterpolated,
    Words,
    WordsInterpolated,
    Symbols,
    StringStart,
    StringEnd,
    Regex,
    RegexMark,
    Interpolation,
    BeginInterpolation,
    EndInterpolation,
    EmbeddedRuby,
    Escape,
    Comment,
    CommentMark,
    Parenthesis,
    ArrayStart,
    ArrayEnd,
    BraceStart,
    BraceEnd,
    Dot,
    Path,
    Comma,
    Semicolon,
    Colon,
    Arithmetic,
    Compare,
    Logical,
    LogicalWord,
    Assign,
    Compound,
    Arrow,
    Other,
}

pub(crate) fn scan<P>(
    source: &str,
    range: Range<usize>,
    sink: &mut impl Sink<P>,
    wrap: impl Fn(Fragment) -> P,
) {
    let mut child = sink.region(range.start, wrap);
    scan::expression(&source[range], 0, None, &mut child);
}

/// Consume a Ruby group in a template attribute or interpolation. Use the
/// same literal and comment boundaries as highlighting, with no output list.
#[cfg(any(feature = "haml", test))]
pub(crate) fn balanced_end(source: &str, start: usize) -> usize {
    struct Ignore;
    impl Sink<Fragment> for Ignore {
        const SCOPES: bool = false;

        fn token(&mut self, _: Fragment, _: Range<usize>) {}
        fn open(&mut self, _: Fragment, _: usize) {}
        fn close(&mut self, _: usize) {}
    }

    let Some(&open) = source.as_bytes().get(start) else {
        return source.len();
    };
    let Some(close) = closer(open) else {
        return start;
    };
    let at = scan::expression(source, start + 1, Some(close), &mut Ignore);
    (at + 1).min(source.len())
}

fn closer(open: u8) -> Option<u8> {
    match open {
        b'(' => Some(b')'),
        b'[' => Some(b']'),
        b'{' => Some(b'}'),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::balanced_end;

    #[test]
    fn ruby_groups_skip_quoted_and_commented_delimiters() {
        for body in [
            r##"{id: "#{user.name}"}"##,
            r#"[user.fetch(%q[optional]), "]"]"#,
            r##"(fn("a#{")"}"), /[)]/, value / 2)"##,
            "{a: 1, # }\r\n b: {c: 2}}",
        ] {
            let input = format!("🦊{body} after");
            assert_eq!(balanced_end(&input, "🦊".len()), input.len() - 6);
        }
        let incomplete = r#"{a: "unterminated }"#;
        assert_eq!(balanced_end(incomplete, 0), incomplete.len());
    }
}
