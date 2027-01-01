//! HTML keeps ownership of the surrounding tags and quoted attributes.
//! Blade transitions only consume the spans belonging to the template.

mod php;
mod project;

use memchr::{memchr, memmem};

use crate::{
    ascii, code,
    markup::{self, NAMES, Place},
    projection::{Scopes, Sink},
};
use php::Stop;
use project::{vscode, zed};

crate::languages! {
    @host
    /// Laravel Blade views, including directives, echoes and component bindings.
    ///
    /// PHP fragments use lexical expression highlighting. Standalone PHP files
    /// retain their dedicated parser. Custom directives are never executed.
    struct Blade => "blade";
}

fn root(_: Blade) -> Scopes {
    &["text.html.php.blade"]
}

#[derive(Clone, Copy, PartialEq)]
enum Directive {
    Control,
    Method,
    Macro,
    Constant,
    Attribute,
    Inline,
    Custom,
}

#[derive(Clone, Copy)]
enum Part<'s> {
    Html(markup::Fragment<'s>),
    Comment,
    CommentStart,
    CommentEnd,
    Escape,
    Echo,
    EchoStart,
    EchoEnd,
    Directive(Directive),
    Name(Directive),
    Head(Directive),
    HeadName(Directive),
    Open,
    Close,
    Argument,
    Php,
    Block,
    BlockStart,
    BlockEnd,
    Tag { multiline: bool },
    TagStart,
    TagEnd,
    Binding,
    Attribute,
    Equals,
    Quote(u8, bool),
    Code(php::Token<'s>),
}

fn scan<'s>(_: Blade, source: &'s str, sink: &mut impl Sink<Part<'s>>) {
    let mut verbatim = false;
    markup::scan(source, sink, Part::Html, b"{@<", |at, place, sink| {
        let tail = &source[at..];
        if verbatim {
            // Keep the HTML scanner active while suppressing Blade transitions.
            if !tail.starts_with("@endverbatim") {
                return None;
            }
            verbatim = false;
            let end = at + "@endverbatim".len();
            sink.token(Part::Name(Directive::Method), at..end);
            return Some(end);
        }
        if let Place::Attribute { tag } = place
            && let Some(end) = binding(source, tag, at, sink)
        {
            return Some(end);
        }
        match tail.as_bytes().first()? {
            b'{' if tail.starts_with("{{--") => {
                let start = at + 4;
                let body = until(source, start, b"--}}");
                let end = (body + 4).min(source.len());
                sink.token(Part::Comment, at..end);
                sink.token(Part::CommentStart, at..start);
                sink.token(Part::CommentEnd, body..end);
                Some(end)
            }
            b'{' => {
                let close = echo_end(tail)?;
                let start = at + close.len();
                // Laravel's CompilesEchos handles the delimiter before PHP
                // tokenization, even when the body contains an open quote.
                let body = until(source, start, close);
                let end = (body + close.len()).min(source.len());
                sink.token(Part::Echo, at..end);
                sink.token(Part::EchoStart, at..start);
                php::scan(&source[..body], start, Stop::End, sink);
                sink.token(Part::EchoEnd, body..end);
                Some(end)
            }
            b'@' => directive(source, at, place, sink, &mut verbatim),
            b'<' if tail.starts_with("<?") => php_tag(source, at, sink),
            _ => None,
        }
    });
}

fn echo_end(tail: &str) -> Option<&'static [u8]> {
    if tail.starts_with("{{{") {
        Some(b"}}}")
    } else if tail.starts_with("{{") {
        Some(b"}}")
    } else if tail.starts_with("{!!") {
        Some(b"!!}")
    } else {
        None
    }
}

fn until(source: &str, at: usize, marker: &[u8]) -> usize {
    memmem::find(&source.as_bytes()[at..], marker).map_or(source.len(), |n| at + n)
}

fn directive<'s>(
    source: &'s str,
    at: usize,
    place: Place<'s>,
    sink: &mut impl Sink<Part<'s>>,
    verbatim: &mut bool,
) -> Option<usize> {
    let bytes = source.as_bytes();
    let tail = &source[at + 1..];
    if let Some(close) = echo_end(tail) {
        let end = at + 1 + close.len();
        sink.token(Part::Escape, at..end);
        return Some(end);
    }
    if tail.starts_with('@') {
        sink.token(Part::Escape, at..at + 2);
        return Some(at + 2);
    }
    if at > 0 && (bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
        return None;
    }
    let mut end = at + 1 + ascii::word_len(tail.as_bytes());
    if end == at + 1 {
        return None;
    }
    if bytes[end..].starts_with(b"::") {
        end += 2 + ascii::word_len(&bytes[end + 2..]);
    }
    let name = &source[at + 1..end];
    let open = end + ascii::skip_spaces(&bytes[end..]);
    let args = bytes.get(open) == Some(&b'(');
    let attr = matches!(place, Place::Attribute { .. });
    let mut lower = [0; 32];
    let key = ascii::lowercase(name, &mut lower).unwrap_or("");
    let kind = classify(key, attr);
    if !args && attr && kind == Directive::Custom {
        // Event names such as @click belong to the tag.
        return None;
    }
    if args {
        sink.open(Part::Directive(kind), at);
        // TextMate includes spacing before the opening parenthesis. Zed
        // captures the directive name alone, even when spaces are present.
        sink.token(Part::Head(kind), at..open);
        sink.token(Part::HeadName(kind), at..end);
        sink.token(Part::Open, open..open + 1);
        sink.open(Part::Argument, open + 1);
        let body = php::scan(source, open + 1, Stop::Argument, sink);
        sink.close(body);
        let after = (body + 1).min(source.len());
        sink.token(Part::Close, body..after);
        sink.close(after);
        return Some(after);
    }
    if matches!(key, "php" | "setup") {
        let close: &[u8] = if key == "php" {
            b"@endphp"
        } else {
            b"@endsetup"
        };
        let body = until(source, end, close);
        sink.token(Part::Block, at..body);
        sink.token(Part::BlockStart, at..end);
        php::scan(&source[..body], end, Stop::End, sink);
        let after = (body + close.len()).min(source.len());
        sink.token(Part::BlockEnd, body..after);
        return Some(after);
    }
    *verbatim = key == "verbatim";
    sink.token(Part::Name(kind), at..end);
    Some(end)
}

// Blade directive groups from zed-laravel-blade 0.2.9 and the official
// Laravel extension. Attribute directives change roles inside a tag.
fn classify(name: &str, attr: bool) -> Directive {
    use Directive::*;
    match name {
        "if" | "elseif" | "else" | "endif" | "unless" | "endunless" | "isset" | "endisset"
        | "empty" | "endempty" | "auth" | "elseauth" | "endauth" | "guest" | "elseguest"
        | "endguest" | "can" | "cannot" | "canany" | "elsecan" | "elsecannot" | "elsecanany"
        | "endcan" | "endcannot" | "endcanany" | "error" | "enderror" | "hassection"
        | "sectionmissing" | "env" | "endenv" | "production" | "endproduction" | "feature"
        | "endfeature" | "for" | "endfor" | "foreach" | "endforeach" | "forelse" | "endforelse"
        | "while" | "endwhile" | "switch" | "case" | "default" | "endswitch" | "break"
        | "continue" | "session" | "endsession" | "context" | "endcontext" => Control,
        "section" | "endsection" | "show" | "stop" | "append" | "overwrite" | "once"
        | "endonce" | "push" | "pushif" | "pushonce" | "endpush" | "endpushif" | "endpushonce"
        | "prepend" | "prependonce" | "endprepend" | "endprependonce" | "fragment"
        | "endfragment" | "verbatim" | "endverbatim" => Method,
        "php" | "endphp" | "setup" | "endsetup" | "script" | "endscript" | "assets"
        | "endassets" | "persist" | "endpersist" | "teleport" | "endteleport" | "volt"
        | "endvolt" | "task" | "endtask" | "story" | "endstory" | "before" | "endbefore"
        | "after" | "endafter" | "finished" | "endfinished" | "success" | "endsuccess"
        | "slack" | "discord" | "telegram" | "microsoftteams" => Macro,
        "csrf"
        | "parent"
        | "inertia"
        | "inertiahead"
        | "vitereactrefresh"
        | "livewirestyles"
        | "livewirescripts"
        | "livewirescriptconfig"
        | "routes"
        | "wireuiscripts" => Constant,
        "class" | "style" | "checked" | "selected" | "disabled" | "readonly" | "required"
            if attr =>
        {
            Attribute
        }
        "include" | "includeif" | "includewhen" | "includeunless" | "includefirst" | "extends"
        | "yield" | "method" | "inject" | "each" | "vite" | "livewire" | "aware" | "servers"
        | "import" | "js" | "svg" | "props" | "use" | "stack" | "asset" | "json" | "unset"
        | "lang" | "endlang" | "choice" | "dump" | "dd" | "slot" | "endslot" | "component"
        | "endcomponent" | "class" | "style" | "checked" | "selected" | "disabled" | "readonly"
        | "required" => Inline,
        _ => Custom,
    }
}

fn php_tag<'s>(source: &'s str, at: usize, sink: &mut impl Sink<Part<'s>>) -> Option<usize> {
    let bytes = source.as_bytes();
    let tail = &bytes[at + 2..];
    let start = if tail.starts_with(b"=") {
        at + 3
    } else if tail
        .get(..3)
        .is_some_and(|s| s.eq_ignore_ascii_case(b"php"))
        && tail.get(3).is_none_or(u8::is_ascii_whitespace)
    {
        at + 5
    } else if tail.first().is_none_or(u8::is_ascii_whitespace) {
        at + 2
    } else {
        return None;
    };
    let multiline = bytes[start..]
        .iter()
        .find(|&&b| matches!(b, b'?' | b'\r' | b'\n'))
        != Some(&b'?');
    sink.open(Part::Tag { multiline }, at);
    sink.token(Part::TagStart, at..start);
    let end = php::scan(source, start, Stop::Tag, sink);
    let after = (end + 2).min(source.len());
    sink.token(Part::TagEnd, end..after);
    if end < after {
        sink.token(Part::Php, end..end + 1);
    }
    sink.close(after);
    Some(after)
}

// A single colon binds a PHP expression only on Blade components. A
// doubled colon escapes the binding and leaves the value for Alpine.
fn binding<'s>(
    source: &'s str,
    tag: &str,
    at: usize,
    sink: &mut impl Sink<Part<'s>>,
) -> Option<usize> {
    let bytes = source.as_bytes();
    let tail = &bytes[at..];
    let component = tag.starts_with("x-") || tag.starts_with("x:") || tag.starts_with("livewire:");
    let php = component && tail.starts_with(b":") && !tail.starts_with(b"::");
    if php && tail.starts_with(b":$") {
        let end = code::ident_end(source, at + 2, b"");
        sink.token(Part::Attribute, at..end);
        php::scan(&source[..end], at + 1, Stop::End, sink);
        return Some(end);
    }
    if !php
        && !matches!(tail.first(), Some(b':' | b'@'))
        && !tail.starts_with(b"x-")
        && !tail.starts_with(b"wire:")
    {
        return None;
    }
    let end = code::ident_end(source, at + 1, b":.-");
    let name = source[at..end].split('.').next()?;
    if matches!(name, "x-ref" | "x-teleport" | "x-transition")
        || name.starts_with("wire:")
            && !matches!(
                name,
                "wire:model" | "wire:click" | "wire:stream" | "wire:text" | "wire:show"
            )
    {
        return None;
    }
    let eq = end + ascii::skip_spaces(&bytes[end..]);
    if bytes.get(eq) != Some(&b'=') {
        return None;
    }
    let open = eq + 1 + ascii::skip_spaces(&bytes[eq + 1..]);
    let &quote @ (b'\'' | b'"') = bytes.get(open)? else {
        return None;
    };
    let start = open + 1;
    let value = &bytes[start..];
    let close = start + memchr(quote, value).unwrap_or(value.len());
    let content = &bytes[start..close];
    if !php
        && (memmem::find(content, b"{{").is_some()
            || memmem::find(content, b"{!!").is_some()
            || content.contains(&b'@'))
    {
        // Let the HTML value scanner split the attribute around Blade.
        return None;
    }
    sink.token(Part::Binding, at..open + 1);
    sink.token(Part::Attribute, at..end);
    sink.token(Part::Equals, eq..eq + 1);
    sink.token(Part::Quote(quote, false), open..start);
    if php {
        php::scan(&source[..close], start, Stop::End, sink);
    } else {
        markup::body(source, "script", None, start..close, sink, Part::Html);
    }
    let after = (close + 1).min(source.len());
    sink.token(Part::Quote(quote, true), close..after);
    Some(after)
}
