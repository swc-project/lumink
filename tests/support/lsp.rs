//! Decode original UTF-16 LSP tuples over the sample's unmodified UTF-8 bytes.
use lumink_core::{LanguageMetadata, SemanticToken, TokenTypeId};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq)]
pub enum Lengths {
    SingleLine,
    ClampToLine,
    Multiline,
}

pub struct Response {
    pub data: Vec<u32>,
    pub tokens: Vec<SemanticToken>,
}

pub fn decode(
    source: &str,
    record: &Value,
    metadata: &LanguageMetadata,
    lengths: Lengths,
) -> Response {
    assert_eq!(record["sourceHash"], crate::fixtures::sha256(source));
    let legend = &record["legend"];
    assert_eq!(
        legend["tokenTypes"],
        serde_json::json!(metadata.legend.token_types)
    );
    assert_eq!(
        legend["tokenModifiers"],
        serde_json::json!(metadata.legend.token_modifiers)
    );

    let mut boundaries = vec![Some(0)];
    let mut lines = vec![0];
    let mut ends = Vec::new();
    let mut chars = source.char_indices().peekable();
    while let Some((offset, ch)) = chars.next() {
        if matches!(ch, '\r' | '\n') {
            ends.push(boundaries.len() - 1);
            boundaries.push(Some(offset + 1));
            if ch == '\r' && chars.next_if(|(_, ch)| *ch == '\n').is_some() {
                boundaries.push(Some(offset + 2));
            }
            lines.push(boundaries.len() - 1);
        } else {
            if ch.len_utf16() == 2 {
                boundaries.push(None);
            }
            boundaries.push(Some(offset + ch.len_utf8()));
        }
    }
    ends.push(boundaries.len() - 1);
    let data: Vec<u32> = match record.get("result").expect("missing semantic result") {
        Value::Null => Vec::new(),
        result => serde_json::from_value(result["data"].clone()).unwrap(),
    };
    let (rows, remainder) = data.as_chunks::<5>();
    assert!(remainder.is_empty());
    let (mut line, mut column) = (0, 0);
    let mut tokens = Vec::with_capacity(rows.len());
    for &[dl, dc, len, kind, modifiers] in rows {
        line += dl as usize;
        column = if dl == 0 { column } else { 0 } + dc as usize;
        let start = lines[line] + column;
        let mut end = start + len as usize;
        assert!(start <= ends[line]);
        match lengths {
            Lengths::SingleLine => assert!(end <= ends[line]),
            Lengths::ClampToLine => end = end.min(ends[line]),
            Lengths::Multiline => {}
        }
        assert!((kind as usize) < metadata.legend.token_types.len());
        assert_eq!(
            u64::from(modifiers) >> metadata.legend.token_modifiers.len(),
            0
        );
        let start = boundaries[start].expect("start splits a surrogate pair");
        let end = boundaries[end].expect("end splits a surrogate pair");
        tokens.push(SemanticToken {
            range: (start as u32..end as u32).into(),
            kind: TokenTypeId(kind),
            modifiers,
        });
    }
    Response { data, tokens }
}

pub fn compare<L: lumink_core::Language>(
    language: &mut L,
    input: &crate::fixtures::Input,
    producer: &str,
    lengths: Lengths,
) where
    L::Error: std::fmt::Debug,
{
    use lumink_core::{
        Mode, PositionEncoding, encode_semantic_tokens, tokenize, tokenize_semantic,
    };
    let record = serde_json::from_str(&input.read(producer, "json")).unwrap();
    let expected = decode(&input.source, &record, language.metadata(), lengths);
    assert_eq!(
        language.collect_semantic_tokens(&input.source).unwrap(),
        expected.tokens,
        "{}",
        input.name
    );
    let semantic = tokenize_semantic(language, &input.source).unwrap();
    assert!(semantic.captures().is_none() && semantic.vscode_syntax().is_none());
    let encoded = encode_semantic_tokens(&semantic, PositionEncoding::Utf16);
    if lengths == Lengths::SingleLine {
        assert_eq!(encoded.as_ref().unwrap(), &expected.data, "{}", input.name);
    }
    for &mode in language.metadata().modes {
        let document = tokenize(language, &input.source, mode).unwrap();
        if mode == Mode::SyntaxOnly {
            assert!(document.semantic_tokens().is_empty(), "{}", input.name);
            assert!(document.captures().is_some());
            continue;
        }
        assert_eq!(
            document.semantic_tokens(),
            expected.tokens,
            "{} {mode:?}",
            input.name
        );
        assert_eq!(document.semantic_tokens(), semantic.semantic_tokens());
        if mode == Mode::SemanticOnly {
            assert!(document.captures().is_none());
        }
        for encoding in [
            PositionEncoding::Utf8,
            PositionEncoding::Utf16,
            PositionEncoding::Utf32,
        ] {
            assert_eq!(
                encode_semantic_tokens(&document, encoding),
                encode_semantic_tokens(&semantic, encoding)
            );
        }
    }
}
