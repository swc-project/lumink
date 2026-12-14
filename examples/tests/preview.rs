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
            ["source", "text.html.markdown"]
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
        ("sample.md", "# Héllo 😀\r\n\r\n*word*\r\n"),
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
