//! Preserve the parser's context-sensitive tokens and lex the unconsumed tail.

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Comment, CommentKind, GetSpan, Span};
use swc_next_ecma_parser::{ParseReturn, TokenReader};

pub(super) fn aborted(parsed: &ParseReturn<'_>) -> bool {
    if parsed.diagnostics.is_empty() {
        return false;
    }
    // SWC still returns a program root when it discards the entire body.
    let ast = crate::ast::read(&parsed.ast);
    let program = ast.root_program();
    program.body(ast).is_empty() && program.directives(ast).is_empty()
}

pub(super) fn resume(allocator: &Allocator, parsed: &mut ParseReturn<'_>) -> Vec<Comment> {
    let ast = crate::ast::read(&parsed.ast);
    let source = ast.source();
    let mut comments = ast.comments().to_vec();
    let mut offset = parsed.tokens.last().map_or_else(
        || {
            ast.root_program()
                .hashbang(ast)
                .map_or(0, |h| h.span(ast).end)
        },
        |token| token.end(),
    );
    if let Some(last) = comments.last() {
        offset = offset.max(last.span.end);
    }
    let mut reader = TokenReader::new(allocator, source, ast.source_type());
    while offset < source.len() as u32 {
        let token = reader.read(offset);
        let end = token.map_or(source.len() as u32, |t| t.start());
        trivia(source, offset, end, &mut comments);
        let Some(token) = token else { break };
        offset = token.end();
        parsed.tokens.push(token);
    }
    comments
}

// TokenReader skips comments. Only inspect gaps so markers inside literals
// cannot be mistaken for comments.
fn trivia(source: &str, start: u32, end: u32, comments: &mut Vec<Comment>) {
    let mut gap = &source[start as usize..end as usize];
    loop {
        gap = gap.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        let (len, kind) = if gap.starts_with("//") {
            let end = gap.find(['\r', '\n', '\u{2028}', '\u{2029}']);
            (end.unwrap_or(gap.len()), CommentKind::Line)
        } else if let Some(rest) = gap.strip_prefix("/*") {
            let end = rest.find("*/").map_or(gap.len(), |i| i + 4);
            (end, CommentKind::Block)
        } else {
            return;
        };
        let start = end - gap.len() as u32;
        comments.push(Comment::new(Span::new(start, start + len as u32), kind));
        gap = &gap[len..];
    }
}
