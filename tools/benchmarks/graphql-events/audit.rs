//! Compare recovery on arbitrary local .graphql files. Continue past every
//! mismatch so a single changed span does not hide later differences.

use super::{adapter::Adapter, apollo::Apollo, inputs, parse_events, parse_tree};
use lumink::graphql::Graphql;
use lumink::{ByteRange, Mode, SyntaxMode, tokenize_with_syntax};
use std::{fmt::Debug, path::Path};

fn diff<T: Debug + PartialEq>(
    name: &str,
    syntax: SyntaxMode,
    baseline: impl Iterator<Item = (ByteRange, T)>,
    events: impl Iterator<Item = (ByteRange, T)>,
) -> usize {
    let mut a = baseline.peekable();
    let mut b = events.peekable();
    let mut count = 0;
    while a.peek().is_some() || b.peek().is_some() {
        let left = a.peek().map_or(u32::MAX, |r| r.0.start);
        let right = b.peek().map_or(u32::MAX, |r| r.0.start);
        let expected = a.next_if(|_| left <= right);
        let actual = b.next_if(|_| right <= left);
        if expected != actual {
            println!("{name}\t{syntax:?}\t{expected:?}\t{actual:?}");
            count += 1;
        }
    }
    count
}

pub fn audit(path: &Path) {
    let docs = inputs(path);
    assert!(!docs.is_empty(), "no .graphql files in {}", path.display());
    let mut diagnostics = 0;
    let mut changed = [0; 2];
    let mut differences = [0; 2];
    let mut total = [0; 2];
    println!("file\tkind\tapollo\tevents");
    for (name, source) in &docs {
        let a = parse_tree(source);
        let b = parse_events(source);
        if (a == 0) != (b == 0) {
            println!("{name}\terrors\t{a}\t{b}");
            diagnostics += 1;
        }
        for (i, syntax) in [SyntaxMode::Zed, SyntaxMode::Vscode]
            .into_iter()
            .enumerate()
        {
            let a =
                tokenize_with_syntax(&mut Adapter(Apollo), source, Mode::Combined, syntax).unwrap();
            let b = tokenize_with_syntax(&mut Graphql, source, Mode::Combined, syntax).unwrap();
            let n = if let Some(captures) = a.captures() {
                let kind =
                    |c: &lumink::Capture| (c.range, a.metadata().capture_names[c.kind.0 as usize]);
                total[i] += captures.len();
                diff(
                    name,
                    syntax,
                    captures.iter().map(kind),
                    b.captures().unwrap().iter().map(kind),
                )
            } else {
                let runs = a.vscode_syntax().unwrap();
                total[i] += runs.runs().count();
                diff(name, syntax, runs.runs(), b.vscode_syntax().unwrap().runs())
            };
            changed[i] += usize::from(n != 0);
            differences[i] += n;
        }
    }
    eprintln!(
        "{} docs, {diagnostics} differ on error presence",
        docs.len()
    );
    for (i, syntax) in ["Zed", "VS Code"].iter().enumerate() {
        eprintln!(
            "{syntax}: {} reference spans, {} changed files, {} differences",
            total[i], changed[i], differences[i]
        );
    }
}
