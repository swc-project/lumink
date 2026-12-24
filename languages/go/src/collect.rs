//! Project each source token into the selected streams using shared declaration facts.

use lumink_core::{Mode, SyntaxMode, TokenStreams};
use lumink_parser_go::{self as parser, ParseOptions};

use crate::{GoError, semantic, syntax, vscode};

pub(super) enum BuiltinType {
    Bool,
    Byte,
    Error,
    Rune,
    String,
    Uintptr,
    Any,
    Comparable,
    Numeric,
}

pub(super) fn builtin_type(name: &[u8]) -> Option<BuiltinType> {
    use BuiltinType::*;
    Some(match name {
        b"bool" => Bool,
        b"byte" => Byte,
        b"error" => Error,
        b"rune" => Rune,
        b"string" => String,
        b"uintptr" => Uintptr,
        b"any" => Any,
        b"comparable" => Comparable,
        b"complex64" | b"complex128" | b"float32" | b"float64" | b"int" | b"int8" | b"int16"
        | b"int32" | b"int64" | b"uint" | b"uint8" | b"uint16" | b"uint32" | b"uint64" => Numeric,
        _ => return None,
    })
}

pub(super) fn builtin_function(name: &[u8]) -> bool {
    matches!(
        name,
        b"append"
            | b"cap"
            | b"clear"
            | b"close"
            | b"complex"
            | b"copy"
            | b"delete"
            | b"imag"
            | b"len"
            | b"make"
            | b"max"
            | b"min"
            | b"new"
            | b"panic"
            | b"print"
            | b"println"
            | b"real"
            | b"recover"
    )
}

pub(super) fn collect(
    source: &str,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, GoError> {
    let parsed = parser::collect(
        source,
        ParseOptions {
            reductions: mode != Mode::SyntaxOnly,
        },
    )
    .map_err(|parser::ParseError::SourceTooLarge| GoError::SourceTooLarge)?;
    let (tokens, facts, semantic) = if mode == Mode::SyntaxOnly {
        (parsed.tokens, None, Vec::new())
    } else {
        let (tokens, facts) = semantic::resolve(source, parsed);
        let semantic = semantic::project(source, &tokens, &facts);
        if mode == Mode::SemanticOnly {
            return Ok(TokenStreams::SemanticOnly { semantic });
        }
        (tokens, Some(facts), semantic)
    };

    Ok(match syntax {
        SyntaxMode::Zed => TokenStreams::Zed {
            captures: syntax::project(source, &tokens, facts.as_ref()),
            semantic,
        },
        SyntaxMode::Vscode => TokenStreams::Vscode {
            syntax: vscode::project(source, tokens, facts).map_err(GoError::Syntax)?,
            semantic,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumink_core::ByteRange;

    #[test]
    fn import_names_and_format_verbs_use_utf8_ranges_after_unicode() {
        let source =
            "package 示例\r\nimport \"fmt\"\r\nvar 消息 = fmt.Sprintf(\"你好%s\", \"世界\")";
        let tokens = collect(source, Mode::SemanticOnly, SyntaxMode::Zed)
            .unwrap()
            .into_semantic_tokens();
        let classification = |text: &str| {
            let start = source.find(text).unwrap() as u32;
            let range = ByteRange {
                start,
                end: start + text.len() as u32,
            };
            let token = tokens.iter().find(|token| token.range == range).unwrap();
            (
                semantic::LEGEND.token_types[token.kind.0 as usize],
                token.modifiers,
            )
        };
        assert_eq!(classification("fmt"), ("namespace", 0));
        assert_eq!(classification("%s"), ("string", 1 << 7));
    }

    #[test]
    fn syntax_projects_binding_facts_without_emitting_semantic_tokens() {
        let source = r#"package p
import _ "fmt"
func size(s string) int { return len(s) }
func shadow(len func(string) int) int { return len("fmt") }
"#;
        let parsed = parser::collect(source, ParseOptions { reductions: true }).unwrap();
        let (tokens, facts) = semantic::resolve(source, parsed);
        let zed = syntax::project(source, &tokens, Some(&facts));
        let textmate = vscode::project(source, tokens, Some(facts)).unwrap();

        let first_range = |name: &str| {
            let start = source.find(name).unwrap() as u32;
            ByteRange {
                start,
                end: start + name.len() as u32,
            }
        };
        let builtins: Vec<_> = zed
            .into_iter()
            .filter(|capture| syntax::CAPTURE_NAMES[capture.kind.0 as usize] == "function.builtin")
            .map(|capture| capture.range)
            .collect();
        assert_eq!(builtins, [first_range("len")]);

        let imports: Vec<_> = textmate
            .runs()
            .filter(|(_, scopes)| scopes.contains("entity.name.import.go"))
            .map(|(range, _)| range)
            .collect();
        assert_eq!(imports, [first_range("fmt")]);
    }

    #[test]
    fn boolean_keys_respect_local_bindings() {
        let source = r#"package p
var _ = map[bool]int{true: 1}
func f(true bool) { _ = map[bool]int{true: 2} }"#;
        let keys: Vec<_> = source
            .match_indices("true:")
            .map(|(at, _)| at as u32)
            .collect();
        for (mode, expected) in [(Mode::SyntaxOnly, &keys[..]), (Mode::Combined, &keys[..1])] {
            let TokenStreams::Zed { captures, .. } =
                collect(source, mode, SyntaxMode::Zed).unwrap()
            else {
                unreachable!()
            };
            let booleans = captures
                .iter()
                .filter(|c| syntax::CAPTURE_NAMES[c.kind.0 as usize] == "boolean")
                .map(|c| c.range.start);
            assert_eq!(booleans.collect::<Vec<_>>(), expected);

            let TokenStreams::Vscode { syntax, .. } =
                collect(source, mode, SyntaxMode::Vscode).unwrap()
            else {
                unreachable!()
            };
            let booleans = syntax
                .runs()
                .filter(|(_, scopes)| scopes.contains("constant.language.boolean.go"))
                .map(|(range, _)| range.start);
            assert_eq!(booleans.collect::<Vec<_>>(), expected);
        }
    }

    #[test]
    fn type_arguments_distinguish_generic_calls_from_indexed_values() {
        let source = "package p\nfunc f() { t.handlers[i](); t.Build[[]int](); t.Build[T,]() }";
        let TokenStreams::Zed { captures, .. } =
            collect(source, Mode::SyntaxOnly, SyntaxMode::Zed).unwrap()
        else {
            unreachable!()
        };
        let calls: Vec<_> = captures
            .iter()
            .filter(|c| syntax::CAPTURE_NAMES[c.kind.0 as usize] == "function.method.call")
            .map(|c| &source[c.range.start as usize..c.range.end as usize])
            .collect();
        assert_eq!(calls, ["Build", "Build"]);
    }

    #[test]
    fn syntax_only_distinguishes_import_paths_from_ordinary_strings() {
        let source = "package 示例\nimport (\n _ \"fmt\"\n)\nvar s = \"fmt\"";
        let TokenStreams::Vscode { syntax, semantic } =
            collect(source, Mode::SyntaxOnly, SyntaxMode::Vscode).unwrap()
        else {
            panic!("expected native scopes")
        };
        assert!(semantic.is_empty());
        let ranges: Vec<_> = syntax
            .runs()
            .filter(|(_, s)| s.contains("entity.name.import.go"))
            .map(|(r, _)| r)
            .collect();
        let start = source.find("fmt").unwrap() as u32;
        assert_eq!(
            ranges,
            [ByteRange {
                start,
                end: start + 3
            }]
        );
    }
}
