//! A successful host callback consumes a whole tag (or a pair of raw tags).
//! Inside expressions only the frame owning a delimiter can close it.

mod expression;
mod raw;

use super::*;
use crate::{ascii, code, markup::Place};
use memchr::memmem;

pub(super) fn scan<'s>(lang: JinjaFamily, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    markup::scan(source, sink, Part::Html, b"{", |at, place, sink| {
        if matches!(place, Place::Tag { .. }) || source.as_bytes().get(at) != Some(&b'{') {
            return None;
        }
        let mut scanner = Scanner {
            source,
            lang,
            at,
            sink,
        };
        match source.as_bytes().get(at + 1)? {
            b'#' => scanner.comment(),
            b'%' => scanner.statement(),
            b'{' => scanner.delimited(Section::Value, ""),
            _ => return None,
        }
        Some(scanner.at)
    });
}

struct Scanner<'s, 'out, S> {
    source: &'s str,
    lang: JinjaFamily,
    at: usize,
    sink: &'out mut S,
}

impl Section {
    fn closer(self) -> &'static [u8; 2] {
        match self {
            Self::Value => b"}}",
            Self::Comment => b"#}",
            _ => b"%}",
        }
    }
}

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    fn bytes(&self) -> &'s [u8] {
        self.source.as_bytes()
    }

    fn rest(&self) -> &'s [u8] {
        &self.bytes()[self.at..]
    }

    fn spaces(&self, mut at: usize) -> usize {
        while self.bytes().get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        at
    }

    fn emit(&mut self, part: Part<'s>, end: usize) {
        self.sink.token(part, self.at..end);
        self.at = end;
    }

    fn trim(&self, at: usize, section: Section, opening: bool) -> bool {
        match self.bytes().get(at) {
            Some(b'-') => self.lang != Django,
            Some(b'~') => self.lang == Twig,
            Some(b'+') => self.lang == Jinja && (opening || section != Section::Value),
            _ => false,
        }
    }

    fn at_end(&self, section: Section) -> bool {
        let offset = usize::from(self.trim(self.at, section, false));
        self.rest()[offset..].starts_with(section.closer())
    }

    fn marker(&mut self, section: Section, opening: bool) {
        let trim = self.trim(self.at + if opening { 2 } else { 0 }, section, opening);
        let end = self.at + 2 + usize::from(trim);
        let marker = Part::Marker(section, opening);
        if trim && self.lang == Nunjucks && matches!(section, Section::Statement | Section::Value) {
            // The Zed delimiter includes the dash. TextMate addresses it separately.
            self.sink.token(Part::TrimmedMarker, self.at..end);
            let marker = Part::SplitMarker(section, opening);
            if opening {
                self.emit(marker, self.at + 2);
                self.emit(Part::Trim, end);
            } else {
                self.emit(Part::Trim, self.at + 1);
                self.emit(marker, end);
            }
        } else {
            self.emit(marker, end);
        }
    }

    fn comment(&mut self) {
        let section = Section::Comment;
        let start = self.at;
        self.sink.open(Part::Section(section), start);
        self.marker(section, true);
        let close = memmem::find(self.rest(), section.closer()).map(|n| self.at + n);
        let mut end = close.unwrap_or(self.source.len());
        if close.is_some() && end > self.at && self.trim(end - 1, section, false) {
            end -= 1;
        }
        self.emit(Part::CommentText, end);
        if close.is_some() {
            self.marker(section, false);
        }
        self.sink.close(self.at);
        if !S::SCOPES && self.lang == Nunjucks {
            self.sink.token(Part::Spell, start..self.at);
        }
    }

    fn statement(&mut self) {
        let after = self.at + 2 + usize::from(self.trim(self.at + 2, Section::Statement, true));
        let start = self.spaces(after);
        let end = code::ident_end(self.source, start, b"");
        let name = &self.source[start..end];
        if self.raw(start, name) {
            return;
        }
        let section = if self.lang == Django && !django_tag(name) {
            Section::Custom
        } else {
            Section::Statement
        };
        self.delimited(section, name);
    }

    fn delimited(&mut self, section: Section, name: &'s str) {
        self.sink.open(Part::Section(section), self.at);
        self.marker(section, true);
        if !name.is_empty() {
            self.at = self.spaces(self.at);
            self.emit(Part::Tag(name), self.at + name.len());
        }
        self.expression(section, name, None, 0);
        if self.at < self.source.len() {
            self.marker(section, false);
        }
        self.sink.close(self.at);
    }
}

// Built-in template tags from batisteo.vscode-django, including contrib tags.
pub(super) fn django_tag(word: &str) -> bool {
    matches!(
        word,
        "autoescape"
            | "block"
            | "blocktrans"
            | "blocktranslate"
            | "cache"
            | "comment"
            | "csp_nonce_attr"
            | "csrf_token"
            | "cycle"
            | "debug"
            | "elif"
            | "else"
            | "empty"
            | "endautoescape"
            | "endblock"
            | "endblocktrans"
            | "endblocktranslate"
            | "endcache"
            | "endcomment"
            | "endfilter"
            | "endfor"
            | "endif"
            | "endifchanged"
            | "endifequal"
            | "endifnotequal"
            | "endlanguage"
            | "endlocalize"
            | "endlocaltime"
            | "endpartialdef"
            | "endspaceless"
            | "endthumbnail"
            | "endtimezone"
            | "endverbatim"
            | "endwith"
            | "extends"
            | "filter"
            | "firstof"
            | "for"
            | "from"
            | "get_available_languages"
            | "get_current_language"
            | "get_current_language_bidi"
            | "get_current_timezone"
            | "get_flatpages"
            | "get_language_info"
            | "get_language_info_list"
            | "get_media_prefix"
            | "get_static_prefix"
            | "if"
            | "ifchanged"
            | "ifequal"
            | "ifnotequal"
            | "include"
            | "language"
            | "load"
            | "localize"
            | "localtime"
            | "lorem"
            | "now"
            | "partial"
            | "partialdef"
            | "plural"
            | "querystring"
            | "regroup"
            | "resetcycle"
            | "spaceless"
            | "ssi"
            | "static"
            | "templatetag"
            | "thumbnail"
            | "timezone"
            | "trans"
            | "translate"
            | "url"
            | "verbatim"
            | "widthratio"
            | "with"
    )
}
