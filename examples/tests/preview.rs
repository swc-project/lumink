use std::{fs, process::Command};

use lumink::{ColorPatch, Selector, StylePatch, Theme, VscodeSelector};

fn source_bytes(ansi: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    let mut cursor = 0;
    while cursor < ansi.len() {
        if ansi[cursor..].starts_with(b"\x1b[") {
            cursor += ansi[cursor..]
                .iter()
                .position(|&byte| byte == b'm')
                .unwrap()
                + 1;
        } else {
            output.push(ansi[cursor]);
            cursor += 1;
        }
    }
    output
}

#[test]
fn php_preview_uses_default_zed_syntax_and_preserves_template_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let source = "<main><?php echo 'café😀'; ?></main>\r\n";
    for extension in ["php", "phtml", "phpt"] {
        let path = directory.path().join(format!("sample.{extension}"));
        fs::write(&path, source).unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_lumink-preview"))
            .arg(&path)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(source_bytes(&output.stdout), source.as_bytes());
        assert!(output.stdout.windows(2).any(|bytes| bytes == b"\x1b["));
    }
    let path = directory.path().join("sample.txt");
    fs::write(&path, source).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_lumink-preview"))
        .args(["--language", "php"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(source_bytes(&output.stdout), source.as_bytes());
}

#[test]
fn ansi_preview_preserves_unicode_and_crlf_for_every_supported_language() {
    let directory = tempfile::tempdir().unwrap();
    let vscode_theme = directory.path().join("syntax.lumink");
    let theme = Theme {
        document_style: StylePatch {
            foreground: ColorPatch::Set([90, 91, 92, 255]),
            ..StylePatch::default()
        },
        vscode_syntax: Some(
            ["source", "text"]
                .into_iter()
                .map(|selector| {
                    (
                        VscodeSelector::parse(selector).unwrap(),
                        StylePatch {
                            foreground: ColorPatch::Set([110, 111, 112, 255]),
                            ..StylePatch::default()
                        },
                    )
                })
                .collect(),
        ),
        ..Theme::default()
    };
    fs::write(&vscode_theme, theme.encode().unwrap()).unwrap();
    for (name, source) in [
        (".env", "export HOST=\"😀${A}${B}\"\r\n"),
        (".env.local", "NAME='👋'\r\n"),
        ("sample.env", "ROOT=$HOME/目录\r\n"),
        ("sample.ini", "[服务]\r\nport=8080 ; 😀\r\n"),
        ("style.css", ".标签 { color: var(--c); } /* 😀 */\r\n"),
        ("style.scss", "$c: blue; .标签 { color: $c; }\r\n"),
        ("style.less", "@c: blue; .标签 { color: @c; }\r\n"),
        ("style.sass", ".标签\r\n  color: red\r\n"),
        ("style.styl", ".标签\r\n  color red\r\n"),
        ("script.sh", "printf '%s' \"$HOME/示例\"\r\n"),
        (".bashrc", "export PATH=\"$HOME/示例:$PATH\"\r\n"),
        (".zshrc", "print -r -- \"$HOME/示例\"\r\n"),
        ("config.fish", "set -l greeting '你好'\r\n"),
        ("script.nu", "let name = '你好'\r\n"),
        ("script.PS1", "Write-Host \"你好 $env:USERNAME\"\r\n"),
        ("script.cmd", "@echo 你好 %USERNAME%\r\n"),
        ("Demo.java", "record 记录(String 名字) {} // 👋\r\n"),
        (
            "Demo.cls",
            "public class Demo { String title = '你好'; }\r\n",
        ),
        ("build.gradle.kts", "val title = \"你好\"\r\n"),
        ("build.gradle", "println '你好'\r\n"),
        ("Jenkinsfile", "node { echo '你好' }\r\n"),
        ("build.sbt", "name := \"你好\"\r\n"),
        ("Demo.scala", "val title = \"你好\"\r\n"),
        ("Demo.cs", "var title = $\"你好 {user.Name}\";\r\n"),
        ("Demo.fsx", "let title = \"你好\"\r\n"),
        ("Demo.vb", "Dim title As String = \"你好\"\r\n"),
        ("Demo.razor", "<b>你好 @User.Name</b>\r\n"),
        ("Demo.cshtml", "<b>你好 @Model.Name</b>\r\n"),
        (
            "sample.go",
            "package main\r\nfunc main() { println(\"😀\") }\r\n",
        ),
        (
            "sample.ts",
            "export function 名称(值: number) { return 值 + 1; }\r\n",
        ),
        (
            "sample.js",
            "export function greet(value) { return '😀' + value; }\r\n",
        ),
        (
            "sample.jsx",
            "const view = <div title=\"😀\">hello</div>;\r\n",
        ),
        (
            "sample.tsx",
            "const view: unknown = <div title=\"😀\">hello</div>;\r\n",
        ),
        ("sample.json", "{\"title\":\"😀\",\"value\":42}\r\n"),
        ("sample.jsonc", "// 😀\r\n{\"value\":42,}\r\n"),
        ("sample.php", "<?php echo 'café😀'; ?>\r\n"),
        (
            "sample.graphql",
            "query Q { item(title: \"café😀\") { id } }\r\n",
        ),
        ("sample.gql", "{ item { id } }\r\n"),
        ("sample.graphqls", "type Item { id: ID! }\r\n"),
        (
            "sample.rs",
            "fn main() { let 名称 = \"😀\"; println!(\"{名称}\"); }\r\n",
        ),
        (
            "sample.py",
            "def 名称(值: str):\r\n    return f\"😀{值}\"\r\n",
        ),
        (
            "sample.lua",
            "-- 😀\r\nlocal value = 42\r\nprint(value)\r\n",
        ),
        ("sample.toml", "title = \"😀\"\r\n[table]\r\nvalue = 42\r\n"),
        ("sample.yaml", "标题: \"😀\"\r\nitems: [true, 42]\r\n"),
        ("sample.yml", "标题: |\r\n  😀\r\n"),
        ("profile.ksh", "print -r -- \"你好 $HOME\"\r\n"),
        ("run.bats", "@test \"你好\" { run echo ok; }\r\n"),
        ("sample.shellsession", "$ echo \"你好\"\r\n"),
        ("scan.awk", "BEGIN { print \"你好\" }\r\n"),
        ("fix.sed", "s/hello/你好/g\r\n"),
        ("Makefile", "all:\r\n\t@echo \"你好 $$USER\"\r\n"),
        ("Justfile", "hello name:\r\n  echo \"你好 {{name}}\"\r\n"),
        (
            "Dockerfile.dev",
            "FROM alpine\r\nRUN echo \"你好 $HOME\"\r\n",
        ),
        (
            "index.html",
            "<script type=\"module\">const message = \"你好\";</script>\r\n",
        ),
        ("book.xml", "<p lang=\"zh\">你好</p>\r\n"),
        ("icon.svg", "<svg><text>你好</text></svg>\r\n"),
        ("page.xhtml", "<html><body>你好</body></html>\r\n"),
        (
            "style.xsl",
            "<xsl:template match=\"/\">你好</xsl:template>\r\n",
        ),
        (
            "page.vue",
            "<script setup lang=\"ts\">let 值: number = 1</script><template>{{ 值 }}</template>\r\n",
        ),
        ("view.wxml", "<view wx:if=\"{{ok}}\">你好</view>\r\n"),
        (
            "app.component.html",
            "<h1 [title]=\"user.name\">你好 {{ user }}</h1>\r\n",
        ),
        (
            "page.astro",
            "---\r\nconst name = \"你好\";\r\n---\r\n<h1>{name}</h1>\r\n",
        ),
        ("page.svelte", "{#if ok}<h1>你好 {name}</h1>{/if}\r\n"),
        ("page.hbs", "{{#each people}}你好 {{name}}{{/each}}\r\n"),
        ("page.mustache", "{{#person}}你好 {{name}}{{/person}}\r\n"),
        ("page.jinja2", "{% if ok %}你好 {{ user }}{% endif %}\r\n"),
        ("page.njk", "<p>你好 {{ name | upper }}</p>\r\n"),
        ("view.twig", "你好 {{ user.name|e }}\r\n"),
        ("page.django.html", "{% trans \"你好\" %}\r\n"),
        ("product.liquid", "你好 {{ product.title | escape }}\r\n"),
        ("page.html.erb", "你好 <%= @user.name %>\r\n"),
        ("page.ejs", "你好 <%= user.name %>\r\n"),
        ("page.blade.php", "你好 {{ $user->name }}\r\n"),
        ("page.pug", "p 你好 #{name}\r\n"),
        ("page.haml", "%p 你好 #{name}\r\n"),
        ("page.slim", "p 你好 #{name}\r\n"),
        (
            "page.templ",
            "package main\r\ntempl Hello() { <p>你好</p> }\r\n",
        ),
        ("query.sql", "SELECT '你好';\r\n"),
        ("query.pg.sql", "SELECT $$你好$$::text;\r\n"),
        ("query.mysql.sql", "SELECT '你好' AS `text`;\r\n"),
        ("query.sqlite.sql", "SELECT '你好', ?1;\r\n"),
        ("query.tsql", "SELECT N'你好' AS [hello];\r\n"),
        (
            "query.plsql",
            "BEGIN DBMS_OUTPUT.PUT_LINE('你好'); END;\r\n",
        ),
        ("query.bqsql", "SELECT '你好' FROM `a.b.c`;\r\n"),
        ("query.snowflake.sql", "SELECT $$你好$$;\r\n"),
        ("query.duckdb.sql", "SELECT '你好' AS title;\r\n"),
        ("query.cql", "SELECT * FROM messages WHERE id = '你好';\r\n"),
        ("query.cypher", "MATCH (n:Message) RETURN n.名;\r\n"),
        ("query.kql", "T | where name == \"你好\"\r\n"),
        ("query.surql", "SELECT * FROM 你好:1;\r\n"),
        ("query.rq", "SELECT ?名 WHERE { ?名 ?p ?o }\r\n"),
        ("data.ttl", "<urn:s> <urn:p> \"你好\" .\r\n"),
        ("main.c", "int main(void){return 0;} // 你好\r\n"),
        ("main.cpp", "auto label = u8\"你好\";\r\n"),
        ("main.m", "NSString *label = @\"你好\";\r\n"),
        ("main.mm", "auto label = @\"你好\";\r\n"),
        ("kernel.cu", "__global__ void hello() {} // 你好\r\n"),
        ("kernel.cl", "__kernel void hello() {} // 你好\r\n"),
        ("CMakeLists.txt", "message(STATUS \"你好\")\r\n"),
        (
            "sample.vert",
            "void main() { gl_Position = vec4(1.0); } // 你好\r\n",
        ),
        (
            "sample.hlsl",
            "float4 main() : SV_Target { return 1; } // 你好\r\n",
        ),
        ("sample.md", "# Héllo 😀\r\n\r\n*word*\r\n"),
        ("scanners.md", include_str!("inputs/scanners.md")),
    ] {
        let path = directory.path().join(name);
        fs::write(&path, source).unwrap();
        for selected_theme in [None, Some(vscode_theme.as_path())] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_lumink-preview"));
            if let Some(theme) = selected_theme {
                command.arg("--theme").arg(theme);
            }
            let output = command.arg(&path).output().unwrap();
            assert!(
                output.status.success(),
                "{name}, theme {selected_theme:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(
                output.stdout.starts_with(b"\x1b["),
                "{name}: missing ANSI styles"
            );
            assert!(
                output.stdout.ends_with(b"\x1b[0m"),
                "{name}: missing final reset"
            );
            assert_eq!(source_bytes(&output.stdout), source.as_bytes(), "{name}");
            if selected_theme.is_some() {
                let foreground = b"38;2;110;111;112m";
                assert!(
                    output
                        .stdout
                        .windows(foreground.len())
                        .any(|bytes| bytes == foreground)
                );
            }
        }
    }
}

#[test]
fn markdown_extensions_and_explicit_language_select_both_syntax_modes() {
    let directory = tempfile::tempdir().unwrap();
    let source = "# Héllo **world** 😀\r\n";
    let color = StylePatch {
        foreground: ColorPatch::Set([110, 111, 112, 255]),
        ..StylePatch::default()
    };
    let themes = [
        Theme {
            styles: [("title.markup", color)].into_iter().collect(),
            ..Theme::default()
        },
        Theme {
            vscode_syntax: Some(vec![(
                VscodeSelector::parse("text.html.markdown").unwrap(),
                color,
            )]),
            ..Theme::default()
        },
    ];
    let extensionless = directory.path().join("document");
    fs::write(&extensionless, source).unwrap();
    for (index, theme) in themes.into_iter().enumerate() {
        let theme_path = directory.path().join(format!("theme-{index}.lumink"));
        fs::write(&theme_path, theme.encode().unwrap()).unwrap();
        let run = |path: &std::path::Path, explicit: bool| {
            let mut command = Command::new(env!("CARGO_BIN_EXE_lumink-preview"));
            command.arg("--theme").arg(&theme_path);
            if explicit {
                command.args(["--language", "markdown"]);
            }
            command.arg(path).output().unwrap()
        };
        let explicit = run(&extensionless, true);
        assert!(
            explicit.status.success(),
            "{}",
            String::from_utf8_lossy(&explicit.stderr)
        );
        assert_eq!(source_bytes(&explicit.stdout), source.as_bytes());
        assert!(
            explicit
                .stdout
                .windows(b"38;2;110;111;112m".len())
                .any(|bytes| bytes == b"38;2;110;111;112m")
        );
        for extension in ["md", "markdown", "mdown", "mkd"] {
            let path = directory.path().join(format!("document.{extension}"));
            fs::write(&path, source).unwrap();
            let inferred = run(&path, false);
            assert!(
                inferred.status.success(),
                "{extension}: {}",
                String::from_utf8_lossy(&inferred.stderr)
            );
            assert_eq!(inferred.stdout, explicit.stdout, "{extension}");
        }
    }
}

#[test]
fn yaml_uses_the_same_key_style_for_explicit_language_and_markdown_fences() {
    let directory = tempfile::tempdir().unwrap();
    let yaml = "flavor: café\r\n";
    let markdown = format!("```yaml\r\n{yaml}```\r\n");
    let key = StylePatch {
        foreground: ColorPatch::Set([10, 20, 30, 255]),
        ..StylePatch::default()
    };
    let themes = [
        Theme {
            styles: [("property", key)].into_iter().collect(),
            ..Theme::default()
        },
        Theme {
            vscode_syntax: Some(vec![(
                VscodeSelector::parse("entity.name.tag.yaml").unwrap(),
                key,
            )]),
            ..Theme::default()
        },
    ];
    for theme in themes {
        let path = directory.path().join("keys.lumink");
        fs::write(&path, theme.encode().unwrap()).unwrap();
        for (name, source) in [("config", yaml), ("example.md", markdown.as_str())] {
            let input = directory.path().join(name);
            fs::write(&input, source).unwrap();
            let mut command = Command::new(env!("CARGO_BIN_EXE_lumink-preview"));
            if name == "config" {
                command.args(["--language", "yaml"]);
            }
            let output = command
                .arg("--theme")
                .arg(&path)
                .arg(input)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(source_bytes(&output.stdout), source.as_bytes());
            assert!(String::from_utf8_lossy(&output.stdout).contains("\x1b[38;2;10;20;30mflavor"));
        }
    }
}

#[test]
fn markdown_preview_opts_into_typescript_semantics_for_both_vocabularies() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("embedded.md");
    let source = "# Example\r\n\r\n```typescript\r\nfunction greet(name: string) { return name; }\r\ngreet(\"😀\");\r\n```\r\n";
    fs::write(&path, source).unwrap();
    for vscode in [false, true] {
        let theme = Theme {
            vscode_syntax: vscode.then(Vec::new),
            semantic_rules: vec![(
                Selector::parse("function:typescript").unwrap(),
                StylePatch {
                    foreground: ColorPatch::Set([10, 20, 30, 255]),
                    ..StylePatch::default()
                },
            )],
            ..Theme::default()
        };
        let theme_path = directory.path().join("embedded.lumink");
        fs::write(&theme_path, theme.encode().unwrap()).unwrap();
        for semantic in [false, true] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_lumink-preview"));
            if semantic {
                cmd.arg("--semantic");
            }
            let output = cmd
                .arg("--theme")
                .arg(&theme_path)
                .arg(&path)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(source_bytes(&output.stdout), source.as_bytes());
            assert_eq!(
                String::from_utf8_lossy(&output.stdout).contains("\x1b[38;2;10;20;30mgreet"),
                semantic
            );
        }
    }
}

#[test]
fn default_and_external_themes_match_the_selected_builtin() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source");
    fs::write(&source, "let value = 42;\n").unwrap();
    let theme = directory.path().join("custom.lumink");
    fs::write(&theme, lumink_themes::github_dark_default()).unwrap();
    let preview = |theme: &std::ffi::OsStr| {
        Command::new(env!("CARGO_BIN_EXE_lumink-preview"))
            .args(["--language", "typescript", "--theme"])
            .arg(theme)
            .arg(&source)
            .output()
            .unwrap()
    };
    let builtin = preview(std::ffi::OsStr::new("github-dark-default"));
    let external = preview(theme.as_os_str());
    let default = Command::new(env!("CARGO_BIN_EXE_lumink-preview"))
        .args(["--language", "typescript"])
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        builtin.status.success(),
        "{}",
        String::from_utf8_lossy(&builtin.stderr)
    );
    assert!(
        external.status.success(),
        "{}",
        String::from_utf8_lossy(&external.stderr)
    );
    assert_eq!(external.stdout, builtin.stdout);
    assert!(
        default.status.success(),
        "{}",
        String::from_utf8_lossy(&default.stderr)
    );
    assert_eq!(default.stdout, builtin.stdout);

    fs::write(&theme, lumink_themes::tokyo_night()).unwrap();
    let tokyo_builtin = preview(std::ffi::OsStr::new("tokyo-night"));
    let tokyo_external = preview(theme.as_os_str());
    assert!(tokyo_builtin.status.success());
    assert!(tokyo_external.status.success());
    assert_eq!(tokyo_builtin.stdout, tokyo_external.stdout);
    assert_ne!(tokyo_builtin.stdout, builtin.stdout);
}

#[test]
fn theme_listing_preserves_sorted_ids_and_display_names() {
    let output = Command::new(env!("CARGO_BIN_EXE_lumink-preview"))
        .arg("--list-themes")
        .output()
        .unwrap();
    assert!(output.status.success());
    let listing = String::from_utf8(output.stdout).unwrap();
    let rows: Vec<_> = listing.lines().collect();
    assert_eq!(rows.len(), 99);
    assert!(rows.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(rows.contains(&"github-dark-default\tGitHub Dark Default"));
    assert!(rows.contains(&"tokyo-night\tTokyo Night"));
}
