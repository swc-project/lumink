use lumink_core::TokenizedDocument;

use crate::deviations::{self, Changes};

pub fn compare(document: &TokenizedDocument<'_>, reference: &str) -> Changes {
    let names = document.metadata().capture_names;
    let actual: Vec<_> = document
        .captures()
        .unwrap()
        .iter()
        .map(|capture| {
            let name = names[capture.kind.0 as usize];
            format!("{}..{} {name}", capture.range.start, capture.range.end)
        })
        .collect();
    let expected: Vec<_> = reference
        .lines()
        .map(|line| {
            let mut fields = line.split('\t');
            let mut offset = || fields.next().unwrap().parse::<usize>().unwrap();
            let (start, end) = (offset(), offset());
            assert!(
                document.source().get(start..end).is_some(),
                "invalid reference range {line}"
            );
            let name = fields.next().unwrap();
            assert!(
                !name.is_empty() && fields.next().is_none(),
                "invalid capture {line}"
            );
            format!("{start}..{end} {name}")
        })
        .collect();
    deviations::compare(&expected, &actual)
}
