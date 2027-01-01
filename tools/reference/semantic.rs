use std::collections::HashMap;

use serde_json::{Value, json};

use crate::files::Result;

/// Decode ordered server tuples. No Lumink classification or filtering is used.
pub fn decode(source: &str, data: &Value, legend: &Value, encoding: &str) -> Result<Vec<Value>> {
    let mut lines = Vec::new();
    let mut bytes = 0;
    for line in source.split_inclusive('\n') {
        let mut offsets = HashMap::from([(0, bytes)]);
        let mut units = 0;
        for character in line.chars() {
            bytes += character.len_utf8();
            units += match encoding {
                "utf-8" => character.len_utf8(),
                "utf-16" => character.len_utf16(),
                "utf-32" => 1,
                _ => return Err(format!("unsupported encoding {encoding}").into()),
            };
            offsets.insert(units, bytes);
        }
        lines.push(offsets);
    }
    if lines.is_empty() || source.ends_with('\n') {
        lines.push(HashMap::from([(0, bytes)]));
    }
    let data = data.as_array().ok_or("semantic data is not an array")?;
    let (tuples, remainder) = data.as_chunks::<5>();
    if !remainder.is_empty() {
        return Err("incomplete semantic tuple".into());
    }
    let types = legend["tokenTypes"]
        .as_array()
        .ok_or("missing token types")?;
    let modifiers = legend["tokenModifiers"]
        .as_array()
        .ok_or("missing modifiers")?;
    let mut line = 0;
    let mut column = 0;
    let mut tokens = Vec::with_capacity(tuples.len());
    for tuple in tuples {
        let values = tuple
            .each_ref()
            .map(|value| value.as_u64().and_then(|n| u32::try_from(n).ok()));
        let [
            Some(delta_line),
            Some(delta_column),
            Some(length),
            Some(kind),
            Some(bits),
        ] = values
        else {
            return Err("invalid unsigned semantic tuple".into());
        };
        line += delta_line as usize;
        column = if delta_line == 0 {
            column + delta_column as usize
        } else {
            delta_column as usize
        };
        let row = lines.get(line).ok_or("token line exceeds source")?;
        let start = *row.get(&column).ok_or("invalid token start")?;
        let end = *row
            .get(&(column + length as usize))
            .ok_or("invalid token end")?;
        if end <= start || (modifiers.len() < 32 && (bits >> modifiers.len()) != 0) {
            return Err("empty token or modifiers outside legend".into());
        }
        let kind = types
            .get(kind as usize)
            .ok_or("token type outside legend")?;
        let names: Vec<_> = modifiers
            .iter()
            .take(32)
            .enumerate()
            .filter(|(bit, _)| bits & (1 << bit) != 0)
            .map(|(_, name)| name)
            .collect();
        tokens.push(json!({ "start": start, "end": end, "type": kind, "modifiers": names, "text": &source[start..end] }));
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_unicode_crlf_and_duplicate_ranges_without_reordering() {
        let legend = json!({ "tokenTypes": ["variable"], "tokenModifiers": ["readonly"] });
        for (encoding, length) in [("utf-8", 10), ("utf-16", 4), ("utf-32", 3)] {
            let data = json!([0, 0, length, 0, 1, 0, 0, length, 0, 1, 1, 0, 1, 0, 0]);
            let tokens = decode("名称😀\r\nx", &data, &legend, encoding).unwrap();
            assert_eq!(tokens[0], tokens[1]);
            assert_eq!(tokens[0]["end"], 10);
            assert_eq!(tokens[2]["start"], 12);
        }
    }
}
