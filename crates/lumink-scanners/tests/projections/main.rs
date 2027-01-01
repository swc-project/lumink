//! Compare exact syntax boundaries and names across languages.

use std::cmp::Reverse;

use lumink_core::{InvalidOutput, Language, Mode, SyntaxMode, TokenStreams, tokenize_with_syntax};

mod angular;
mod awk;
mod batch;
mod blade;
mod cfamily;
mod cmake;
mod components;
mod config;
mod csharp;
mod cypher;
mod dockerfile;
mod fish;
mod fsharp;
mod groovy;
mod haml;
mod handlebars;
mod html;
mod java;
mod jinja;
mod just;
mod kotlin;
mod kusto;
mod liquid;
mod make;
mod nushell;
mod percent;
mod powershell;
mod pug;
mod razor;
mod scala;
mod sed;
mod shader;
mod shell;
mod sparql;
mod sql;
mod stylesheet;
mod surrealql;
mod templ;
mod vb;
mod vue;
mod xml;

fn check_prefixes(language: impl Language<Error = InvalidOutput> + Copy, source: &str) {
    for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
        let prefix = &source[..end];
        captures(language, prefix);
        stacks(language, prefix);
    }
}

fn captures(
    mut language: impl Language<Error = InvalidOutput>,
    source: &str,
) -> Vec<(&str, &'static str)> {
    let TokenStreams::Zed { captures, semantic } =
        language.collect_tokens(source, Mode::SyntaxOnly).unwrap()
    else {
        panic!("expected Zed captures");
    };
    assert!(semantic.is_empty());
    assert!(
        captures.is_sorted_by_key(|c| (c.range.start, Reverse(c.range.end))),
        "{source:?}"
    );
    let names = language.metadata().capture_names;
    captures
        .iter()
        .map(|capture| {
            let range = capture.range;
            let text = &source[range.start as usize..range.end as usize];
            assert!(!text.is_empty());
            (text, names[capture.kind.0 as usize])
        })
        .collect()
}

fn stacks(
    mut language: impl Language<Error = InvalidOutput>,
    source: &str,
) -> Vec<(&str, Vec<&'static str>)> {
    let doc = tokenize_with_syntax(&mut language, source, Mode::SyntaxOnly, SyntaxMode::Vscode)
        .unwrap_or_else(|error| panic!("{source:?} {error}"));
    let id = doc.metadata().language;
    let root = match id {
        "sh" | "bash" | "zsh" | "ksh" => "source.shell",
        "bats" => "source.shell.bats",
        "shellsession" => "text.shell-session",
        "html" => "text.html.basic",
        "bat" => "source.batchfile",
        "scss" => "source.css.scss",
        "less" => "source.css.less",
        "csharp" => "source.cs",
        "vb" => "source.asp.vb.net",
        "razor" => "text.html.cshtml",
        "plsql" => "source.plsql.oracle",
        "bigquery" => "source.sql-bigquery",
        "postgresql" | "mysql" | "sqlite" | "tsql" | "snowflake" | "duckdb" | "cql" => "source.sql",
        "liquid" => "text.html.liquid",
        "erb" => "text.html.erb",
        "ejs" => "text.html.ejs",
        "jinja" => "text.html.jinja",
        "twig" => "text.html.twig",
        "nunjucks" => "text.html.nunjucks",
        "django" => "text.html.django",
        "blade" => "text.html.php.blade",
        "pug" => "text.pug",
        "angular-html" => "text.html.derivative",
        "vue" => "text.html.vue",
        "wxml" => "text.html.wxml",
        "haml" => "text.haml",
        "slim" => "text.slim",
        "xml" | "svg" => "text.xml",
        "xhtml" => "text.html.derivative",
        "xslt" => "text.xml.xsl",
        "objective-c" => "source.objc",
        "objective-cpp" => "source.objcpp",
        "cuda" => "source.cuda-cpp",
        "handlebars" => "text.html.handlebars",
        _ => &format!("source.{id}"),
    };
    let mut runs = Vec::new();
    let mut end = 0;
    for (range, stack) in doc.vscode_syntax().unwrap().runs() {
        let mut names = Vec::new();
        stack.write_to(&mut names);
        assert_eq!(names.first(), Some(&root));
        let start = range.start as usize;
        assert!(source[end..start].trim_matches(['\r', '\n']).is_empty());
        end = range.end as usize;
        let text = &source[start..end];
        assert!(!text.is_empty() && !text.contains(['\r', '\n']));
        runs.push((text, names));
    }
    assert!(source[end..].trim_matches(['\r', '\n']).is_empty());
    runs
}
