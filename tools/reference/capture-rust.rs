use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use lumink_reference::{
    files::{self, Result},
    lsp::Client,
    semantic,
};
use serde_json::{Value, json};

const TYPES: &str = "comment decorator enumMember enum function interface keyword macro method namespace number operator parameter property string struct typeParameter variable type label angle arithmetic attributeBracket attribute bitwise boolean brace bracket builtinAttribute builtinType character colon comma comparison constParameter const deriveHelper derive dot escapeSequence formatSpecifier generic invalidEscapeSequence lifetime logical macroBang negation parenthesis procMacro punctuation selfKeyword selfTypeKeyword semicolon static toolModule typeAlias union unresolvedReference";
const MODIFIERS: &str = "async documentation declaration static defaultLibrary deprecated associated attribute callable constant consuming controlFlow crateRoot injected intraDocLink library macro mutable procMacro public reference trait unsafe";

fn command(binary: impl AsRef<Path>, args: &[&str]) -> Result<String> {
    let output = Command::new(binary.as_ref()).args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn cfg_overrides() -> Result<Vec<String>> {
    let host = command("rustc", &["--print", "cfg", "-O"])?;
    let mut flags: BTreeSet<String> = [
        "debug_assertions",
        "miri",
        "rust_analyzer",
        "target_thread_local",
        "target_has_atomic",
        "target_has_atomic_load_store",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    for key in [
        "target_has_atomic_equal_alignment",
        "target_has_atomic_load_store",
    ] {
        for width in ["8", "16", "32", "64", "128", "ptr"] {
            flags.insert(format!("{key}={width}"));
        }
    }
    for line in host.lines() {
        flags.insert(if let Some((key, value)) = line.split_once('=') {
            format!("{key}={}", serde_json::from_str::<String>(value)?)
        } else {
            line.to_owned()
        });
    }
    Ok(flags.into_iter().map(|flag| format!("!{flag}")).collect())
}

fn settings(project: &Path, cfgs: &[String]) -> Value {
    json!({
        "linkedProjects": [project],
        "cargo": { "sysroot": null, "cfgs": cfgs, "buildScripts": { "enable": false } },
        "checkOnSave": false, "diagnostics": { "enable": false }, "procMacro": { "enable": false },
        "semanticHighlighting": {
            "strings": { "enable": true }, "comments": { "enable": true },
            "operator": { "enable": true, "specialization": { "enable": true } },
            "punctuation": { "enable": true, "specialization": { "enable": true }, "separate": { "macro": { "bang": true } } },
            "doc": { "comment": { "inject": { "enable": true } } }, "nonStandardTokens": true,
        },
    })
}

fn capture(binary: &Path, source_path: &Path, output: &Path, cfgs: &[String]) -> Result<()> {
    let source = fs::read_to_string(source_path)?;
    let temporary = tempfile::Builder::new()
        .prefix("lumink-rust-oracle-")
        .tempdir()?;
    let root = temporary.path().canonicalize()?;
    let main = root.join("main.rs");
    files::write(&main, &source)?;
    let project = json!({ "sysroot": null, "sysroot_src": null, "crates": [{
        "root_module": main, "edition": "2024", "deps": [], "cfg": ["test"], "env": {},
        "is_workspace_member": true, "is_proc_macro": false, "source": { "include_dirs": [&root], "exclude_dirs": [] },
    }] });
    let project_path = root.join("rust-project.json");
    files::write_json(&project_path, &project)?;
    let configuration = settings(&project_path, cfgs);
    let uri = format!("file://{}", main.display());
    let root_uri = format!("file://{}", root.display());
    let mut client = Client::new(binary, &root)?;
    let initialization = client.request("initialize", json!({
        "processId": std::process::id(), "clientInfo": { "name": "Lumink offline-baseline capture", "version": "1" },
        "rootUri": root_uri, "workspaceFolders": [{ "uri": root_uri, "name": "oracle" }],
        "initializationOptions": configuration,
        "capabilities": {
            "general": { "positionEncodings": ["utf-16"] }, "window": { "workDoneProgress": true },
            "workspace": { "configuration": false, "workspaceFolders": true },
            "textDocument": { "semanticTokens": {
                "requests": { "full": true, "range": false }, "tokenTypes": TYPES.split_whitespace().collect::<Vec<_>>(),
                "tokenModifiers": MODIFIERS.split_whitespace().collect::<Vec<_>>(), "formats": ["relative"],
                "augmentsSyntaxTokens": true, "overlappingTokenSupport": false, "multilineTokenSupport": false,
            } }, "experimental": { "serverStatusNotification": true },
        },
    }))?;
    let provider = &initialization["capabilities"]["semanticTokensProvider"];
    if provider["full"] != true && !provider["full"].is_object() {
        return Err("server did not advertise semanticTokens/full".into());
    }
    let legend = &provider["legend"];
    let encoding = initialization["capabilities"]["positionEncoding"]
        .as_str()
        .unwrap_or("utf-16");
    client.notify("initialized", json!({}))?;
    client.notify("textDocument/didOpen", json!({ "textDocument": { "uri": uri, "languageId": "rust", "version": 1, "text": source } }))?;
    client.ready()?;
    let document = json!({ "textDocument": { "uri": uri } });
    let status = client.request("rust-analyzer/analyzerStatus", document.clone())?;
    let status_text = status.as_str().ok_or("analyzer status is not text")?;
    let cfgs = status_text
        .split_once("Enabled cfgs: CfgOptions(")
        .and_then(|(_, rest)| rest.split_once(')').map(|(cfg, _)| cfg))
        .ok_or("analyzer status omits effective cfgs")?;
    if serde_json::from_str::<Value>(cfgs)? != json!(["test", "true"]) {
        return Err("effective server cfgs differ from the native single-file environment".into());
    }
    let first = client.request("textDocument/semanticTokens/full", document.clone())?;
    let second = client.request("textDocument/semanticTokens/full", document)?;
    if first["data"] != second["data"] {
        return Err("ready full-document replies differ".into());
    }
    let tokens = semantic::decode(&source, &first["data"], legend, encoding)?;
    client.close()?;
    let filename = source_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or("invalid fixture name")?;
    files::write_json(
        &output.join(format!("{filename}.json")),
        &json!({
            "sourceHash": files::sha256(source.as_bytes()), "positionEncoding": encoding, "legend": legend, "result": { "data": first["data"] }
        }),
    )?;
    println!("{filename}: {} tokens", tokens.len());
    Ok(())
}

fn main() -> Result<()> {
    let mut server = None;
    let mut fixtures = None;
    let mut output = None;
    let mut args = env::args_os().skip(1);
    while let Some(option) = args.next() {
        let value = PathBuf::from(args.next().ok_or("expected a path after option")?);
        match option.to_str() {
            Some("--server") => server = Some(value),
            Some("--fixtures") => fixtures = Some(value),
            Some("--output") => output = Some(value),
            _ => {
                return Err(
                    "usage: capture-rust --server BINARY --fixtures DIR --output DIR".into(),
                );
            }
        }
    }
    let binary = server.ok_or("--server is required")?.canonicalize()?;
    let fixtures = fixtures.ok_or("--fixtures is required")?;
    let output = output.ok_or("--output is required")?;
    let sources: Value = serde_json::from_str(include_str!("sources.json"))?;
    let lock: Value = serde_json::from_str(include_str!("sources.lock"))?;
    if lock["rust-analyzer"] != files::sha256(&fs::read(&binary)?)
        || sources["external"]["rust-analyzer"]["version"]
            != command(&binary, &["--version"])?.trim()
    {
        return Err("server does not match the pinned official release".into());
    }
    let mut sources = fs::read_dir(&fixtures)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    sources.retain(|path| path.extension().is_some_and(|extension| extension == "rs"));
    sources.sort();
    if sources.is_empty() {
        return Err("no Rust fixtures".into());
    }
    let overrides = cfg_overrides()?;
    for source in sources {
        capture(&binary, &source, &output, &overrides)?;
    }
    Ok(())
}
