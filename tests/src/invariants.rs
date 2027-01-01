use lumink_core::{
    ByteRange, InvalidOutput, Language, Mode, PositionEncoding, SyntaxMode, TokenizeError,
    TokenizedDocument, encode_semantic_tokens, tokenize_with_syntax,
};
use std::{cmp::Reverse, fmt::Debug};

const SYNTAX: [SyntaxMode; 2] = [SyntaxMode::Zed, SyntaxMode::Vscode];

pub struct Projection<'s> {
    pub plain: TokenizedDocument<'s>,
    pub combined: TokenizedDocument<'s>,
}

fn validate(document: &TokenizedDocument<'_>, source: &str) {
    assert_eq!(document.source(), source);
    let metadata = document.metadata();
    let valid = |range: ByteRange| {
        assert!(
            range.start < range.end
                && source
                    .get(range.start as usize..range.end as usize)
                    .is_some(),
            "invalid byte range: {range:?}"
        );
    };
    if let Some(captures) = document.captures() {
        assert!(captures.is_sorted_by_key(|c| (c.range.start, Reverse(c.range.end))));
        for c in captures {
            valid(c.range);
            assert!((c.kind.0 as usize) < metadata.capture_names.len());
        }
    }
    if let Some(syntax) = document.vscode_syntax() {
        crate::textmate::validate_ranges(source, syntax.runs().map(|(range, _)| range)).unwrap();
        assert!(syntax.runs().all(|(_, stack)| stack.leaf().is_some()));
    }
    assert!(
        document
            .semantic_tokens()
            .is_sorted_by_key(|t| t.range.start)
    );
    for t in document.semantic_tokens() {
        valid(t.range);
        assert!((t.kind.0 as usize) < metadata.legend.token_types.len());
        assert_eq!(
            u64::from(t.modifiers) >> metadata.legend.token_modifiers.len(),
            0
        );
    }
}

fn same_semantics(left: &TokenizedDocument<'_>, right: &TokenizedDocument<'_>) {
    assert_eq!(left.semantic_tokens(), right.semantic_tokens());
    for encoding in [
        PositionEncoding::Utf8,
        PositionEncoding::Utf16,
        PositionEncoding::Utf32,
    ] {
        assert_eq!(
            encode_semantic_tokens(left, encoding).unwrap(),
            encode_semantic_tokens(right, encoding).unwrap()
        );
    }
}

pub fn check<'s, L: Language>(
    language: &mut L,
    source: &'s str,
    export: Option<&TokenizedDocument<'_>>,
    semantic_only: bool,
) -> [Projection<'s>; 2]
where
    L::Error: Debug,
{
    let modes = language.metadata().modes;
    assert!(modes.contains(&Mode::SyntaxOnly) && modes.contains(&Mode::Combined));
    assert_eq!(modes.contains(&Mode::SemanticOnly), semantic_only);
    if let Some(doc) = export {
        validate(doc, source);
        assert_eq!(doc.mode(), Mode::SemanticOnly);
        assert_eq!(doc.syntax_mode(), None);
    }
    SYNTAX.map(|syntax| {
        let plain = tokenize_with_syntax(language, source, Mode::SyntaxOnly, syntax).unwrap();
        let combined = tokenize_with_syntax(language, source, Mode::Combined, syntax).unwrap();
        for (doc, mode) in [(&plain, Mode::SyntaxOnly), (&combined, Mode::Combined)] {
            validate(doc, source);
            assert_eq!(doc.mode(), mode);
            assert_eq!(doc.syntax_mode(), Some(syntax));
        }
        assert!(plain.semantic_tokens().is_empty());
        assert!(
            encode_semantic_tokens(&plain, PositionEncoding::Utf16)
                .unwrap()
                .is_empty()
        );
        if let Some(export) = export {
            same_semantics(export, &combined);
        } else {
            assert!(combined.semantic_tokens().is_empty());
        }
        let result = tokenize_with_syntax(language, source, Mode::SemanticOnly, syntax);
        if semantic_only {
            let doc = result.unwrap();
            assert_eq!(doc.syntax_mode(), None);
            assert_eq!(doc.mode(), Mode::SemanticOnly);
            same_semantics(&doc, &combined);
        } else {
            assert!(matches!(
                result,
                Err(TokenizeError::Invalid(InvalidOutput::UnsupportedMode(
                    Mode::SemanticOnly
                )))
            ));
        }
        Projection { plain, combined }
    })
}

fn compare_line_endings<T: Debug + PartialEq>(
    offsets: &[u32],
    lf: impl ExactSizeIterator<Item = (ByteRange, T)>,
    crlf: impl ExactSizeIterator<Item = (ByteRange, T)>,
) {
    assert_eq!(lf.len(), crlf.len());
    for ((range, expected), (shifted, actual)) in lf.zip(crlf) {
        let start = offsets[range.start as usize];
        let end = offsets[range.end as usize];
        assert_eq!(shifted, (start..end).into(), "LF range {range:?}");
        assert_eq!(actual, expected, "LF range {range:?}");
    }
}

pub fn scanner_edits(language: &mut dyn Language<Error = InvalidOutput>, source: &str) {
    let lf = source.replace("\r\n", "\n");
    let crlf = lf.replace('\n', "\r\n");
    // Capture ranges can nest. Map both endpoints independently in original byte order.
    let mut offsets = vec![0; lf.len() + 1];
    for (i, byte) in lf.bytes().enumerate() {
        offsets[i + 1] = offsets[i] + 1 + u32::from(byte == b'\n');
    }
    // A partial edit on the same scanner must not affect the next full document.
    let cut = lf.floor_char_boundary(lf.len() / 2);
    let edit = format!("{}\"未完🎨\r", &lf[..cut]);
    for syntax in SYNTAX {
        let before = tokenize_with_syntax(language, &lf, Mode::SyntaxOnly, syntax).unwrap();
        let partial = tokenize_with_syntax(language, &edit, Mode::SyntaxOnly, syntax).unwrap();
        validate(&partial, &edit);
        let after = tokenize_with_syntax(language, &crlf, Mode::SyntaxOnly, syntax).unwrap();
        validate(&after, &crlf);
        match syntax {
            SyntaxMode::Zed => compare_line_endings(
                &offsets,
                before.captures().unwrap().iter().map(|c| (c.range, c.kind)),
                after.captures().unwrap().iter().map(|c| (c.range, c.kind)),
            ),
            SyntaxMode::Vscode => compare_line_endings(
                &offsets,
                before.vscode_syntax().unwrap().runs(),
                after.vscode_syntax().unwrap().runs(),
            ),
        }
    }
}

pub fn recovery<L: Language>(language: &mut L, source: &str)
where
    L::Error: Debug,
{
    // Sample edits at character boundaries without making large files quadratic.
    let mut last = 0;
    for at in [source.len() / 2, source.len().saturating_sub(1)] {
        let end = source.floor_char_boundary(at);
        if end == last {
            continue;
        }
        last = end;
        let prefix = &source[..end];
        for syntax in SYNTAX {
            let doc = tokenize_with_syntax(language, prefix, Mode::Combined, syntax).unwrap();
            validate(&doc, prefix);
        }
    }
}
