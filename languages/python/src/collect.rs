//! Select collection, resolve file-local evidence, then project token streams.

use lumink_core::{Mode, SyntaxMode, TokenStreams};
use ruff_python_ast::PythonVersion;
use ruff_python_parser::{ParseOptions, parse_unchecked};

use crate::{PythonError, semantic, syntax, vscode};

pub(super) fn collect(
    source: &str,
    mode: Mode,
    syntax: SyntaxMode,
) -> Result<TokenStreams, PythonError> {
    u32::try_from(source.len()).map_err(|_| PythonError::SourceTooLarge)?;
    let options = ParseOptions::from(ruff_python_parser::Mode::Module)
        .with_target_version(PythonVersion::PY315);
    let parsed = parse_unchecked(source, options);
    let module = parsed.syntax().as_module();
    match (mode, syntax) {
        (Mode::SemanticOnly, _) => {
            let facts = semantic::collect(module, &mut ()).resolve();
            drop(parsed);
            Ok(TokenStreams::SemanticOnly {
                semantic: semantic::project(source, facts),
            })
        }
        (_, SyntaxMode::Zed) => {
            let mut syntax = syntax::Collector::new(module, parsed.tokens(), source);
            let analysis = if mode == Mode::Combined {
                Some(semantic::collect(module, &mut syntax))
            } else {
                if let Some(module) = module {
                    crate::walk::syntax_body(&mut syntax, &module.body);
                }
                None
            };
            let syntax = syntax.into_projection();
            let facts = analysis.map(|analysis| analysis.resolve());
            let captures = syntax.finish();
            drop(parsed);
            Ok(TokenStreams::Zed {
                captures,
                semantic: facts.map_or_else(Vec::new, |facts| semantic::project(source, facts)),
            })
        }
        (_, SyntaxMode::Vscode) => {
            let facts =
                (mode == Mode::Combined).then(|| semantic::collect(module, &mut ()).resolve());
            // Native scopes require their own parent-first traversal, including
            // syntax-only call chains, decorators, and template-string recovery.
            // Release binding state before this walk, and syntax token indices
            // before materializing scope stacks.
            let syntax = vscode::collect(module, parsed.tokens(), source);
            drop(parsed);
            Ok(TokenStreams::Vscode {
                syntax: syntax.finish().map_err(PythonError::Syntax)?,
                semantic: facts.map_or_else(Vec::new, |facts| semantic::project(source, facts)),
            })
        }
    }
}

#[cfg(test)]
thread_local! {
    static SYNTAX_COLLECTORS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn syntax_started() {
    SYNTAX_COLLECTORS.set(SYNTAX_COLLECTORS.get() + 1);
}

#[cfg(test)]
mod tests {
    use lumink_core::{Language, Mode};

    use super::*;
    use crate::Python;

    #[test]
    fn semantic_only_skips_both_syntax_collectors() {
        SYNTAX_COLLECTORS.set(0);
        let source = "def café(value: str):\n    return f'{value!r}'\n";
        let semantic = Python.collect_semantic_tokens(source).unwrap();
        assert_eq!(SYNTAX_COLLECTORS.get(), 0);
        let TokenStreams::Zed { semantic: zed, .. } =
            Python.collect_tokens(source, Mode::Combined).unwrap()
        else {
            panic!("expected combined Zed output");
        };
        assert_eq!(SYNTAX_COLLECTORS.get(), 1);
        let TokenStreams::Vscode {
            semantic: vscode, ..
        } = Python
            .collect_vscode_tokens(source, Mode::Combined)
            .unwrap()
            .unwrap()
        else {
            panic!("expected combined native scopes");
        };
        assert_eq!(SYNTAX_COLLECTORS.get(), 2);
        assert_eq!(semantic, zed);
        assert_eq!(semantic, vscode);
    }

    #[test]
    fn shared_roles_match_independent_syntax_through_reachability_and_recovery() {
        let source = concat!(
            "@decorate(option=configure())\n",
            "class Box[T: Bound](Base[Item], metaclass=Meta):\n",
            "    'class doc'\n",
            "    field = value\n",
            "    'field doc'\n",
            "    def read(self, value: 'Item' = default()) -> list[T]:\n",
            "        return [f'{item!r:{width}}' for item in values if check(item)]\n",
            "type Alias[T] = tuple[T, 'Item']\n",
            "if False:\n",
            "    @disabled()\n",
            "    def hidden(value: Item): return t'{value}'\n",
            "elif condition():\n",
            "    target.member = call(keyword=value)\n",
            "else:\n",
            "    match value:\n",
            "        case [first, *_]: use(first)\n",
            "while False:\n",
            "    value = [item for item in source]\n",
        );
        for end in source
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([source.len()])
        {
            let source = &source[..end];
            let parsed = parse_unchecked(
                source,
                ParseOptions::from(ruff_python_parser::Mode::Module)
                    .with_target_version(PythonVersion::PY315),
            );
            let module = parsed.syntax().as_module();
            let mut independent = syntax::Collector::new(module, parsed.tokens(), source);
            if let Some(module) = module {
                crate::walk::syntax_body(&mut independent, &module.body);
            }
            let expected = independent.into_projection().finish();
            let TokenStreams::Zed { captures, .. } =
                collect(source, Mode::Combined, SyntaxMode::Zed).unwrap()
            else {
                panic!("expected combined Zed output");
            };
            let normalized = |captures: Vec<lumink_core::Capture>| {
                let mut captures = captures;
                // Preserve multiplicity and equal-range emission priority using
                // the same stable ordering as production document validation.
                captures.sort_by_key(|capture| {
                    (capture.range.start, std::cmp::Reverse(capture.range.end))
                });
                captures
            };
            assert_eq!(normalized(captures), normalized(expected), "prefix {end}");
        }
    }
}
