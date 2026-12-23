//! Decode original UTF-16 LSP tuples over the sample's unmodified UTF-8 bytes.
use lumink_core::{
    PositionEncoding, SemanticToken, TokenTypeId, TokenizedDocument, encode_semantic_tokens,
};
use serde::Deserialize;

#[derive(Clone, Copy, PartialEq)]
enum Lengths {
    SingleLine,
    LuaLs,
    Multiline,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Reference {
    source_hash: String,
    position_encoding: String,
    legend: Legend,
    result: Output,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Output {
    Tokens { data: Vec<u32> },
    Null,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Legend {
    token_types: Vec<String>,
    token_modifiers: Vec<String>,
}

struct Decoded {
    tokens: Vec<SemanticToken>,
    overlong: Vec<(usize, u32)>,
}

fn decode(source: &str, data: &[u32], legend: &Legend, lengths: Lengths) -> Decoded {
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
    let (rows, remainder) = data.as_chunks::<5>();
    assert!(remainder.is_empty());
    let (mut line, mut column) = (0, 0);
    let mut tokens = Vec::with_capacity(rows.len());
    let mut overlong = Vec::new();
    for &[dl, dc, len, kind, modifiers] in rows {
        line += dl as usize;
        column = if dl == 0 { column } else { 0 } + dc as usize;
        let start = lines[line] + column;
        let mut end = start + len as usize;
        assert!(start <= ends[line]);
        match lengths {
            Lengths::SingleLine => assert!(end <= ends[line]),
            Lengths::LuaLs if end > ends[line] => {
                // Keep the original length observable even when it has no byte offset.
                overlong.push((tokens.len(), len));
                end = ends[line];
            }
            Lengths::LuaLs | Lengths::Multiline => {}
        }
        assert!((kind as usize) < legend.token_types.len());
        assert_eq!(u64::from(modifiers) >> legend.token_modifiers.len(), 0);
        let start = boundaries[start].expect("start splits a surrogate pair");
        let end = boundaries[end].expect("end splits a surrogate pair");
        tokens.push(SemanticToken {
            range: (start as u32..end as u32).into(),
            kind: TokenTypeId(kind),
            modifiers,
        });
    }
    Decoded { tokens, overlong }
}

fn describe(
    tokens: &[SemanticToken],
    types: &[impl AsRef<str>],
    modifiers: &[impl AsRef<str>],
) -> Vec<String> {
    tokens
        .iter()
        .map(|token| {
            let mut row = format!(
                "{}..{} {}",
                token.range.start,
                token.range.end,
                types[token.kind.0 as usize].as_ref()
            );
            let mut flags = Vec::new();
            for (bit, name) in modifiers.iter().enumerate() {
                if token.modifiers & (1 << bit) != 0 {
                    flags.push(name.as_ref());
                }
            }
            flags.sort_unstable();
            for name in flags {
                row.push('.');
                row.push_str(name);
            }
            row
        })
        .collect()
}

pub fn compare(
    doc: &TokenizedDocument<'_>,
    digest: &str,
    producer: &str,
    data: &str,
) -> crate::deviations::Changes {
    let record: Reference = serde_json::from_str(data).unwrap();
    assert_eq!(record.position_encoding, "utf-16");
    assert_eq!(record.source_hash, digest, "stale semantic reference");
    let legend = record.legend;
    assert!(!legend.token_types.is_empty());
    assert!(legend.token_modifiers.len() <= u32::BITS as usize);
    let metadata = doc.metadata();
    if matches!(metadata.language, "json" | "jsonc") {
        assert_eq!(producer, "tsgo");
        assert!(metadata.legend.token_types.is_empty());
        assert!(matches!(record.result, Output::Null));
        assert!(doc.semantic_tokens().is_empty());
        return Default::default();
    }
    let lengths = match producer {
        "luals" => Lengths::LuaLs,
        "tombi" | "dart" => Lengths::Multiline,
        "tsgo" | "gopls" | "rust-analyzer" | "pyrefly" => Lengths::SingleLine,
        _ => panic!("unknown producer {producer}"),
    };
    let native = &metadata.legend;
    if producer != "dart" {
        assert_eq!(legend.token_types, native.token_types);
        assert_eq!(legend.token_modifiers, native.token_modifiers);
    }
    let data = match record.result {
        Output::Tokens { data } => data,
        Output::Null => Vec::new(),
    };
    let expected = decode(doc.source(), &data, &legend, lengths);
    let mut upstream = describe(
        &expected.tokens,
        &legend.token_types,
        &legend.token_modifiers,
    );
    for (index, length) in expected.overlong {
        upstream[index].push_str(&format!(" utf16-length={length}"));
    }
    let changes = crate::deviations::compare(
        &upstream,
        &describe(
            doc.semantic_tokens(),
            native.token_types,
            native.token_modifiers,
        ),
    );
    if changes.is_empty() && lengths != Lengths::Multiline {
        assert_eq!(
            encode_semantic_tokens(doc, PositionEncoding::Utf16).unwrap(),
            data
        );
    }
    changes
}

#[test]
fn decodes_utf16_over_crlf_and_preserves_ties_and_duplicates() {
    let legend = Legend {
        token_types: vec!["variable".into()],
        token_modifiers: vec!["readonly".into(), "declaration".into()],
    };
    let data = [0, 2, 1, 0, 3, 1, 0, 1, 0, 0, 0, 0, 1, 0, 0];
    let decoded = decode("😀名\r\nx", &data, &legend, Lengths::SingleLine);
    assert_eq!(
        describe(
            &decoded.tokens,
            &legend.token_types,
            &legend.token_modifiers
        ),
        [
            "4..7 variable.declaration.readonly",
            "9..10 variable",
            "9..10 variable"
        ]
    );
}

#[test]
#[should_panic(expected = "splits a surrogate pair")]
fn rejects_a_partial_surrogate_pair() {
    let legend = Legend {
        token_types: vec!["string".into()],
        token_modifiers: vec![],
    };
    decode("😀", &[0, 0, 1, 0, 0], &legend, Lengths::SingleLine);
}
