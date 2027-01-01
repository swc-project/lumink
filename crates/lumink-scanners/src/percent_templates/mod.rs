//! Percent-delimited tags in HTML. Keep the HTML attribute and quote levels
//! open while the selected expression language writes its inner scopes.

use memchr::{memchr2, memmem};

use crate::{
    markup::{self, Kind, NAMES},
    projection::{Scopes, Sink},
    ruby_expr,
};

crate::languages! {
    @host
    /// HTML templates with percent-delimited statements, output and comments.
    ///
    /// The standard delimiters are recognized in text, attribute lists and
    /// values. Script and style bodies retain the HTML host's language.
    enum PercentTemplate {
        /// Embedded Ruby, including Rails raw output and trimming.
        erb::Erb,
        /// Embedded JavaScript using the default percent delimiter.
        ejs::Ejs,
    }
}

use PercentTemplate::{Ejs, Erb};

#[derive(Clone, Copy)]
enum Layout {
    Line,
    Block,
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Markup(markup::Fragment<'s>),
    Ruby(ruby_expr::Fragment),
    Comment,
    CommentBegin,
    CommentEnd,
    Code(Layout),
    Begin(Layout),
    Body(Layout),
    End,
}

fn scan<'s, S: Sink<Part<'s>>>(lang: PercentTemplate, source: &'s str, sink: &mut S) {
    let bytes = source.as_bytes();
    markup::scan(source, sink, Part::Markup, b"<", |at, _, sink| {
        let rest = bytes[at..].strip_prefix(b"<%")?;
        // A doubled percent produces literal text in both template engines.
        let prefix = match rest {
            [b'%', ..] => return None,
            [b'=', b'=', ..] if lang == Erb => 4,
            [b'_', ..] if lang == Ejs => 3,
            [b'#' | b'=' | b'-', ..] => 3,
            _ => 2,
        };
        let start = at + prefix;
        let (close, end) = lang.boundary(bytes, start);
        if rest.starts_with(b"#") {
            sink.token(Part::Comment, at..end);
            sink.token(Part::CommentBegin, at..start);
            sink.token(Part::CommentEnd, close..end);
        } else {
            let layout = if S::SCOPES
                && (close == end || memchr2(b'\r', b'\n', &bytes[start..close]).is_some())
            {
                Layout::Block
            } else {
                Layout::Line
            };
            if S::SCOPES {
                sink.token(Part::Code(layout), at..end);
            }
            sink.token(Part::Begin(layout), at..start);
            if S::SCOPES {
                sink.token(Part::Body(layout), start..close);
            }
            match lang {
                Erb => ruby_expr::scan(source, start..close, sink, Part::Ruby),
                Ejs if matches!(rest.first(), Some(b'=' | b'-')) => {
                    markup::expression(source, start..close, sink, Part::Markup)
                }
                Ejs => markup::js_statements(source, start..close, sink, Part::Markup),
            }
            sink.token(Part::End, close..end);
        }
        Some(end)
    });
}

impl PercentTemplate {
    // Template delimiters are recognized before parsing the expression.
    // Ruby ERB escapes a closing marker as %%>. Rails' Erubi accepts =%>.
    // EJS uses _%> for stripping whitespace.
    fn boundary(self, bytes: &[u8], start: usize) -> (usize, usize) {
        let mut at = start;
        while let Some(delta) = memmem::find(&bytes[at..], b"%>") {
            let mark = at + delta;
            let end = mark + 2;
            let prefix = bytes[start..mark].last();
            if prefix == Some(&b'%') {
                at = end;
                continue;
            }
            let trimmed = matches!(
                (self, prefix),
                (_, Some(b'-')) | (Erb, Some(b'=')) | (Ejs, Some(b'_'))
            );
            return (mark - usize::from(trimmed), end);
        }
        (bytes.len(), bytes.len())
    }
}

fn root(lang: PercentTemplate) -> Scopes {
    match lang {
        Erb => &["text.html.erb"],
        Ejs => &["text.html.ejs"],
    }
}

// zed-extensions/ruby languages/html-erb and dangh/zed-ejs languages/ejs.
// Both queries also capture the delimiters inside a comment directive.
fn zed(lang: PercentTemplate, part: Part<'_>) -> Option<Kind> {
    match part {
        Part::Markup(fragment) => fragment.zed(),
        Part::Ruby(fragment) => fragment.zed(),
        Part::Comment => Some(Kind::Comment),
        Part::Begin(_) | Part::End | Part::CommentBegin | Part::CommentEnd => Some(match lang {
            Erb => Kind::Keyword,
            Ejs => Kind::Tag,
        }),
        Part::Code(_) | Part::Body(_) => None,
    }
}

// Shopify/ruby-lsp vscode/grammars/erb.cson.json and DigitalBrainstem's
// EJS language support 1.3.1 syntaxes/ejs.json.
fn vscode(lang: PercentTemplate, part: Part<'_>) -> Scopes {
    use Layout::*;
    use Part::*;
    match (lang, part) {
        (_, Markup(fragment)) => fragment.vscode(),
        (_, Ruby(ruby_expr::Fragment::Comment)) => &["comment.line.number-sign.erb"],
        (_, Ruby(ruby_expr::Fragment::CommentMark)) => &["punctuation.definition.comment.erb"],
        (_, Ruby(fragment)) => fragment.vscode(),
        (Erb, Comment) => &["comment.block.erb"],
        (Erb, CommentBegin) => &["punctuation.definition.comment.begin.erb"],
        (Erb, CommentEnd) => &["punctuation.definition.comment.end.erb"],
        (Erb, Code(Line)) => &["meta.embedded.line.erb"],
        (Erb, Code(Block)) => &["meta.embedded.block.erb"],
        (Erb, Begin(_)) => &["punctuation.section.embedded.begin.erb"],
        (Erb, End) => &["punctuation.section.embedded.end.erb"],
        (Erb, Body(_)) => &["source.ruby.embedded.erb"],
        (Ejs, Comment) => &["comment.block.ejs"],
        (Ejs, CommentBegin | CommentEnd) => &["punctuation.definition.comment.ejs"],
        (Ejs, Code(Line)) => &["meta.tag.metadata.script.ejs"],
        (Ejs, Code(Block)) => &["meta.block.ejs"],
        (Ejs, Begin(Line)) => &["meta.embedded.*", "keyword.operator.relational.js"],
        (Ejs, Begin(Block) | End) => &["keyword.operator.relational.js"],
        (Ejs, Body(Line)) => &["meta.embedded.ejs", "source.js"],
        (Ejs, Body(Block)) => &["source.js"],
    }
}
