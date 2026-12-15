//! Compare full TextMate stacks over the original UTF-8 source.

use std::{error::Error, ops::Range};

use lumink_core::{ByteRange, ScopeStack, TokenizedDocument};

pub struct Run<'a> {
    pub range: ByteRange,
    pub scopes: Vec<&'a str>,
}

pub fn parse<'a>(source: &str, reference: &'a str) -> Result<Vec<Run<'a>>, Box<dyn Error>> {
    let mut runs = Vec::new();
    for (index, row) in reference.lines().enumerate() {
        if row.starts_with('#') {
            continue;
        }
        let mut fields = row.split('\t');
        let mut offset = || {
            fields
                .next()
                .and_then(|field| field.parse::<u32>().ok())
                .ok_or_else(|| format!("invalid byte offset on TSV line {}", index + 1))
        };
        let range = ByteRange {
            start: offset()?,
            end: offset()?,
        };
        let scopes: Vec<_> = fields.collect();
        if scopes.is_empty() || scopes.contains(&"") {
            return Err(format!("missing scope on TSV line {}", index + 1).into());
        }
        runs.push(Run { range, scopes });
    }
    validate_ranges(source, runs.iter().map(|run| run.range))?;
    Ok(runs)
}

/// Adapt a line-content reference to the same source with CRLF line endings.
pub fn with_crlf(source: &str, reference: &str) -> (String, String) {
    use std::fmt::Write;

    let mut adjusted = String::new();
    let mut previous_end = 0;
    let mut added = 0;
    for run in parse(source, reference).unwrap() {
        let start = run.range.start as usize;
        let end = run.range.end as usize;
        added += source.as_bytes()[previous_end..start]
            .iter()
            .filter(|&&byte| byte == b'\n')
            .count();
        writeln!(
            adjusted,
            "{}\t{}\t{}",
            start + added,
            end + added,
            run.scopes.join("\t")
        )
        .unwrap();
        previous_end = end;
    }
    (source.replace('\n', "\r\n"), adjusted)
}

pub fn validate_ranges(
    source: &str,
    ranges: impl IntoIterator<Item = ByteRange>,
) -> Result<(), Box<dyn Error>> {
    let mut cursor = 0;
    for range in ranges {
        while matches!(source.as_bytes().get(cursor), Some(b'\r' | b'\n')) {
            cursor += 1;
        }
        let range = range.start as usize..range.end as usize;
        let text = source
            .get(range.clone())
            .ok_or_else(|| format!("invalid UTF-8 byte range {range:?}"))?;
        if range.start != cursor || text.is_empty() || text.contains(['\r', '\n']) {
            return Err(
                format!("expected a line-content run at byte {cursor}, got {range:?}").into(),
            );
        }
        cursor = range.end;
    }
    if source.as_bytes()[cursor..]
        .iter()
        .any(|byte| !matches!(byte, b'\r' | b'\n'))
    {
        return Err(format!("scope runs omit source bytes after {cursor}").into());
    }
    Ok(())
}

#[derive(Debug)]
pub struct Difference<'a> {
    pub range: Range<usize>,
    pub expected: &'a [&'a str],
    pub actual: ScopeStack<'a>,
}

/// Compare a document with runs parsed from the same source. Adjacent equal
/// differences share one range even when the two tokenizers split runs differently.
pub fn differences<'a>(
    document: &'a TokenizedDocument<'_>,
    reference: &'a [Run<'_>],
) -> Vec<Difference<'a>> {
    let syntax = document.vscode_syntax().expect("missing VS Code syntax");
    validate_ranges(document.source(), syntax.runs().map(|(range, _)| range))
        .expect("invalid native scope runs");
    let mut native = syntax.runs().peekable();
    let mut differences: Vec<Difference<'_>> = Vec::new();
    for run in reference {
        let mut start = run.range.start;
        while start < run.range.end {
            let (range, scopes) = native.peek().expect("missing native scope run");
            let end = range.end.min(run.range.end);
            if *scopes != run.scopes.as_slice() {
                if let Some(last) = differences.last_mut()
                    && last.range.end == start as usize
                    && last.expected == run.scopes
                    && last.actual == *scopes
                {
                    last.range.end = end as usize;
                } else {
                    differences.push(Difference {
                        range: start as usize..end as usize,
                        expected: &run.scopes,
                        actual: *scopes,
                    });
                }
            }
            if end == range.end {
                native.next();
            }
            start = end;
        }
    }
    differences
}

#[track_caller]
pub fn assert_scopes(case: &str, document: &TokenizedDocument<'_>, reference: &str) {
    let runs =
        parse(document.source(), reference).unwrap_or_else(|error| panic!("{case}: {error}"));
    if let Some(diff) = differences(document, &runs).first() {
        let range = &diff.range;
        assert_eq!(
            diff.actual,
            diff.expected,
            "{case} at bytes {range:?}, {:?}",
            &document.source()[range.clone()]
        );
    }
}

/// Compare every non-newline byte. Save a report only for an actual scope difference.
pub fn compare_input<L: lumink_core::Language>(input: &crate::fixtures::Input, language: &mut L)
where
    L::Error: std::fmt::Debug,
{
    use std::fmt::Write;
    let reference = input.read("textmate", "tsv");
    let metadata: serde_json::Value = serde_json::from_str(
        reference
            .lines()
            .next()
            .unwrap()
            .strip_prefix("# ")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        metadata["source"]["sha256"],
        crate::fixtures::sha256(&input.source),
        "{}",
        input.name
    );
    let runs = parse(&input.source, &reference).unwrap();
    let document = lumink_core::tokenize_with_syntax(
        language,
        &input.source,
        lumink_core::Mode::Combined,
        lumink_core::SyntaxMode::Vscode,
    )
    .unwrap();
    let mut report = String::new();
    for diff in differences(&document, &runs) {
        writeln!(
            report,
            "{}\t{}\t{:?}\t{}\t{}",
            diff.range.start,
            diff.range.end,
            &input.source[diff.range.clone()],
            diff.expected.join(" "),
            diff.actual.to_vec().join(" ")
        )
        .unwrap();
    }
    crate::fixtures::assert_report(
        input.tests.parent().unwrap(),
        &format!("{}.textmate.tsv", input.name),
        &report,
    );
}

#[cfg(test)]
mod tests {
    use super::{parse, validate_ranges};

    #[test]
    fn requires_both_offsets_and_a_complete_scope_stack_on_each_row() {
        for reference in ["0", "0\tx\tsource", "0\t1", "0\t1\tsource\t"] {
            assert!(parse("a", reference).is_err(), "{reference:?}");
        }
    }

    #[test]
    fn accepts_complete_unicode_and_line_content_coverage() {
        for (source, ranges) in [
            ("", vec![]),
            ("\r\n", vec![]),
            (
                "名 \r\nx\n",
                vec![(0..3).into(), (3..4).into(), (6..7).into()],
            ),
        ] {
            assert!(validate_ranges(source, ranges).is_ok());
        }
    }

    #[test]
    fn rejects_missing_overlapping_out_of_bounds_and_noncharacter_ranges() {
        for range in [(0..3).into(), (0..5).into()] {
            assert!(validate_ranges("名 ", std::iter::once(range)).is_err());
        }
        for ranges in [
            vec![(0..4).into(), (3..4).into()],
            vec![(0..1).into(), (1..4).into()],
        ] {
            assert!(validate_ranges("名 ", ranges).is_err());
        }
        assert!(validate_ranges("a\nb", std::iter::once((0..3).into())).is_err());
        assert!(validate_ranges("a", [(0..0).into(), (0..1).into()]).is_err());
    }
}
