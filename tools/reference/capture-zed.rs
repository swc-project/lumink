use std::{
    collections::BTreeMap,
    env,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use lumink_reference::files::{self, Result};
use serde_json::{Value, json};
use streaming_iterator::StreamingIterator;
use tree_sitter::{Language, Parser, Query, QueryCursor};
use tree_sitter_loader::Loader;

mod coverage;

struct Grammar {
    language: Language,
    query: Query,
    injections: Option<Query>,
}

fn load(root: &Path, name: &str, manifest: &Value) -> Result<Grammar> {
    let info = &manifest["languages"][name];
    let directory = root.join(name);
    let file_hashes = info["files"]
        .as_object()
        .ok_or("missing source hashes; run prepare-zed.cjs")?;
    for (file, hash) in file_hashes {
        if files::sha256(&fs::read(directory.join(file))?)
            != hash.as_str().ok_or("invalid source hash")?
        {
            return Err(format!("pinned source checksum mismatch: {name}/{file}").into());
        }
    }
    let src = info["src"]
        .as_str()
        .ok_or("missing grammar source directory")?;
    let source = directory.join(src);
    let binary = directory.join(format!("reference.{}", env::consts::DLL_EXTENSION));
    // Compile into the explicit reference cache. The pinned loader's build
    // helper otherwise creates global cache/lock files outside that directory.
    let mut objects = Vec::new();
    for filename in ["parser.c", "scanner.c"] {
        // A previous grammar revision may have left an unused scanner in the cache.
        if !file_hashes.contains_key(&format!("{src}/{filename}")) {
            continue;
        }
        let input = source.join(filename);
        let object = directory.join(format!("{filename}.o"));
        let result = Command::new("cc")
            .args(["-std=c11", "-O2", "-fPIC", "-I"])
            .arg(&source)
            .arg("-c")
            .arg(&input)
            .arg("-o")
            .arg(&object)
            .output()?;
        if !result.status.success() {
            return Err(String::from_utf8_lossy(&result.stderr).into_owned().into());
        }
        objects.push(object);
    }
    let result = Command::new("cc")
        .arg(if cfg!(target_os = "macos") {
            "-dynamiclib"
        } else {
            "-shared"
        })
        .args(&objects)
        .arg("-o")
        .arg(&binary)
        .output()?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned().into());
    }
    let symbol = info["symbol"].as_str().unwrap_or(name);
    let language = Loader::load_language(&binary, &format!("tree_sitter_{symbol}"))?;
    let read_query = |file: &str| -> Result<Query> {
        let source = fs::read_to_string(directory.join(file))?;
        Ok(Query::new(&language, &source)?)
    };
    let query = read_query("queries/highlights.scm")?;
    let injections_path = "queries/injections.scm";
    let injections = file_hashes
        .contains_key(injections_path)
        .then(|| read_query(injections_path))
        .transpose()?;
    Ok(Grammar {
        language,
        query,
        injections,
    })
}

fn captures(query: &Query, tree: &tree_sitter::Tree, source: &str) -> Result<Vec<Value>> {
    let mut cursor = QueryCursor::new();
    let mut stream = cursor.captures(query, tree.root_node(), source.as_bytes());
    let mut output = Vec::new();
    while let Some((matched, index)) = stream.next() {
        let capture = matched.captures()[*index];
        let range = capture.node.byte_range();
        output.push(json!({
            "start": range.start, "end": range.end,
            "capture": query.capture_names()[capture.index as usize],
        }));
    }
    if cursor.did_exceed_match_limit() {
        return Err("highlight query match limit exceeded".into());
    }
    Ok(output)
}

fn visit_trees(
    grammar: &Grammar,
    children: &BTreeMap<&str, Grammar>,
    source: &str,
    mut visit: impl FnMut(&str, &Query, &tree_sitter::Tree, &str) -> Result<()>,
) -> Result<()> {
    let mut parser = Parser::new();
    parser.set_language(&grammar.language)?;
    let tree = parser
        .parse(source, None)
        .ok_or("reference parser returned no tree")?;
    visit("", &grammar.query, &tree, source)?;
    if children.is_empty() {
        return Ok(());
    }
    let query = grammar
        .injections
        .as_ref()
        .ok_or("missing injection query")?;
    let content = query
        .capture_index_for_name("injection.content")
        .ok_or("missing injection.content")?;
    let language = query.capture_index_for_name("injection.language");
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(query, tree.root_node(), source.as_bytes());
    let mut combined = BTreeMap::<&str, Vec<tree_sitter::Range>>::new();
    let mut layers = Vec::new();
    while let Some(matched) = matches.next() {
        let settings = query.property_settings(matched.pattern_index);
        let name = settings
            .iter()
            .find(|s| s.key.as_ref() == "injection.language")
            .and_then(|s| s.value.as_deref())
            .or_else(|| {
                matched
                    .captures()
                    .iter()
                    .find(|c| Some(c.index) == language)
                    .map(|c| &source[c.node.byte_range()])
            });
        let Some((name, _)) =
            name.and_then(|name| children.get_key_value(name.to_ascii_lowercase().as_str()))
        else {
            continue;
        };
        let ranges = matched
            .captures()
            .iter()
            .filter(|c| c.index == content)
            .map(|c| c.node.range())
            .filter(|r| r.start_byte < r.end_byte);
        if settings
            .iter()
            .any(|s| s.key.as_ref() == "injection.combined")
        {
            combined.entry(name).or_default().extend(ranges);
        } else {
            layers.push((*name, ranges.collect()));
        }
    }
    if cursor.did_exceed_match_limit() {
        return Err("injection query match limit exceeded".into());
    }
    // A single HTML tree spans disjoint PHP text nodes. Keep absolute positions
    // and the original input, including the line after Markdown inline ranges.
    for (name, mut ranges) in layers.into_iter().chain(combined) {
        if ranges.is_empty() {
            continue;
        }
        ranges.sort_by_key(|r| (r.start_byte, r.end_byte));
        ranges.dedup();
        let child = &children[name];
        parser.set_language(&child.language)?;
        parser.set_included_ranges(&ranges)?;
        let tree = parser
            .parse(source, None)
            .ok_or("injected parser returned no tree")?;
        visit(name, &child.query, &tree, source)?;
    }
    Ok(())
}

fn collect(
    grammar: &Grammar,
    children: &BTreeMap<&str, Grammar>,
    source: &str,
) -> Result<Vec<Value>> {
    let mut rows = Vec::new();
    visit_trees(grammar, children, source, |_, query, tree, input| {
        rows.extend(captures(query, tree, input)?);
        Ok(())
    })?;
    if !children.is_empty() {
        // Merge the layers in source order, keeping query order for equal ranges.
        rows.sort_by_key(|r| (r["start"].as_u64(), std::cmp::Reverse(r["end"].as_u64())));
    }
    Ok(rows)
}

fn capture_tsv(rows: &[Value], source: &str) -> Result<String> {
    let mut text = String::new();
    writeln!(
        text,
        r#"# {{"source":{{"sha256":"{}","byteLength":{}}}}}"#,
        files::sha256(source.as_bytes()),
        source.len()
    )?;
    // A key can be both a string and a property at the same byte range.
    // Preserve the query cursor's order, including ties and overlaps.
    for row in rows {
        writeln!(
            text,
            "{}\t{}\t{}",
            row["start"],
            row["end"],
            row["capture"].as_str().ok_or("missing capture name")?
        )?;
    }
    Ok(text)
}

fn main() -> Result<()> {
    let mut name = None;
    let mut grammars = None;
    let mut inputs = None;
    let mut output = None;
    let mut coverage = false;
    let mut sources = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--language" => name = Some(args.next().ok_or("missing language")?),
            "--coverage" => coverage = true,
            "--inputs" => {
                inputs = Some(PathBuf::from(
                    args.next().ok_or("missing inputs directory")?,
                ))
            }
            "--grammars" => {
                grammars = Some(PathBuf::from(
                    args.next().ok_or("missing grammars directory")?,
                ))
            }
            "--output" => {
                output = Some(PathBuf::from(
                    args.next().ok_or("missing output directory")?,
                ))
            }
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}").into()),
            _ => sources.push(PathBuf::from(arg)),
        }
    }
    let name =
        name.ok_or("usage: capture-zed --language NAME --grammars DIR --output DIR SOURCE ...")?;
    let pins: Value = serde_json::from_str(include_str!("pins/zed.json"))?;
    if pins.get(&name).is_none()
        || matches!(name.as_str(), "emmyluadoc" | "markdown_inline" | "phpdoc")
    {
        return Err("unsupported reference language".into());
    }
    let root = grammars.ok_or("--grammars is required; run prepare-zed.cjs first")?;
    if sources.is_empty() {
        return Err("at least one source is required".into());
    }
    let manifest: Value = serde_json::from_slice(&fs::read(root.join("manifest.json"))?)?;
    let runtime = manifest["runtime"]
        .as_str()
        .ok_or("missing runtime identity")?;
    let runtime_source =
        format!("source = \"git+https://github.com/tree-sitter/tree-sitter#{runtime}\"");
    if !include_str!("Cargo.lock")
        .lines()
        .any(|line| line == runtime_source)
    {
        return Err("source manifest uses a different Tree-sitter runtime pin".into());
    }
    let grammar = load(&root, &name, &manifest)?;
    let mut children = BTreeMap::new();
    if let Some(injections) = pins[&name]["injections"].as_object() {
        for (scope, pin) in injections {
            let pin = pin.as_str().ok_or("invalid injected grammar")?;
            children.insert(scope.as_str(), load(&root, pin, &manifest)?);
        }
    }
    if coverage {
        return coverage::report(&grammar, &children, &sources);
    }
    let output = output.ok_or("--output is required")?;
    for path in sources {
        let source = fs::read_to_string(&path)?;
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("invalid filename")?;
        let mut destination = output.clone();
        if let Some(inputs) = &inputs {
            let relative = path.strip_prefix(inputs)?;
            if !relative
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                return Err("invalid relative source path".into());
            }
            destination.push(relative.parent().ok_or("missing source directory")?);
        }
        let rows = collect(&grammar, &children, &source)?;
        files::write(
            &destination.join(format!("{filename}.tsv")),
            capture_tsv(&rows, &source)?,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_utf8_byte_offsets_and_equal_range_capture_order() {
        let rows = [
            json!({ "start": 0, "end": 2, "capture": "string" }),
            json!({ "start": 0, "end": 2, "capture": "property" }),
            json!({ "start": 2, "end": 3, "capture": "punctuation.delimiter" }),
            json!({ "start": 4, "end": 5, "capture": "number" }),
        ];
        let snapshot = capture_tsv(&rows, "é: 1\r\n").unwrap();
        let (header, captures) = snapshot.split_once('\n').unwrap();
        assert_eq!(
            header,
            r#"# {"source":{"sha256":"fcbba9134d6773083da210e6651363380cbfa3c9df3c2e3416661d918431511e","byteLength":7}}"#
        );
        assert_eq!(
            captures,
            "0\t2\tstring\n0\t2\tproperty\n2\t3\tpunctuation.delimiter\n4\t5\tnumber\n"
        );
    }
}
