//! Recognize prompts at the start of a transcript line. A command gets
//! only that line as input so unfinished shell syntax cannot eat the next
//! prompt or give output lines shell highlighting.

use super::{Part, ShellDialect, Sink, ascii, commands};

pub(super) fn scan(source: &str, mut start: usize, sink: &mut impl Sink<Part>) {
    let bytes = source.as_bytes();
    while start < bytes.len() {
        let end = start + ascii::line_end(&bytes[start..]);
        let column = start + ascii::skip_spaces(&bytes[start..end]);
        if let Some((offset, mark, shell)) = prompt(&source[column..end]) {
            let pos = column + offset;
            let tail = pos + mark.len_utf8();
            let body = tail + ascii::skip_spaces(&bytes[tail..end]);
            let prefix = source[column..pos].trim_end_matches([' ', '\t']);
            if !prefix.is_empty() {
                sink.token(Part::PromptPrefix, column..column + prefix.len());
            }
            sink.token(Part::Prompt, pos..tail);
            if body < end {
                sink.open(Part::Input, body);
                commands(shell, &source[..end], body, sink);
                sink.close(end);
            }
        } else if start < end {
            sink.token(Part::Output, start..end);
        }
        if end == bytes.len() {
            break;
        }
        start = end
            + if bytes[end..].starts_with(b"\r\n") {
                2
            } else {
                1
            };
    }
}

fn prompt(line: &str) -> Option<(usize, char, ShellDialect)> {
    for (at, mark) in line.char_indices() {
        if !matches!(mark, '$' | '#' | '%' | '>' | '❯' | '➜' | 'λ') {
            continue;
        }
        if !matches!(
            line.as_bytes().get(at + mark.len_utf8()),
            None | Some(b' ' | b'\t')
        ) {
            continue;
        }
        let prefix = line[..at].trim_end_matches([' ', '\t']);
        let shell = dialect(prefix, mark)?;
        return Some((at, mark, shell));
    }
    None
}

fn dialect(mut prefix: &str, mark: char) -> Option<ShellDialect> {
    // An active virtual environment may precede either a hostname or a
    // bare prompt. Only accept familiar shapes so ordinary output such as
    // "total: 5 > 4" does not introduce a command.
    if let Some(env) = prefix.strip_prefix('(') {
        let (name, tail) = env.split_once(')')?;
        if name.is_empty() || name.contains([' ', '\t']) {
            return None;
        }
        prefix = tail.trim_start_matches([' ', '\t']);
    }
    let default = if mark == '%' {
        ShellDialect::Zsh
    } else {
        ShellDialect::Bash
    };
    if prefix.is_empty() {
        return Some(default);
    }
    if prefix.starts_with('[') && prefix.ends_with(']') && prefix.contains(['@', ':']) {
        return Some(default);
    }
    let mut words = prefix.split_ascii_whitespace();
    let host = words.next()?;
    if let Some(path) = words.next()
        && (!path.starts_with(['~', '/', '.']) || words.next().is_some())
    {
        return None;
    }
    if host.starts_with(['~', '/'])
        || host.contains('@')
        || host
            .split_once(':')
            .is_some_and(|(_, path)| path.starts_with(['/', '~']) && !path.starts_with("//"))
    {
        return Some(default);
    }
    let shell = host.split_once('-').map_or(host, |(name, _)| name);
    match shell {
        "sh" | "dash" => Some(ShellDialect::Sh),
        "bash" => Some(ShellDialect::Bash),
        "ksh" | "ksh93" => Some(ShellDialect::Ksh),
        "zsh" => Some(ShellDialect::Zsh),
        _ => None,
    }
}
