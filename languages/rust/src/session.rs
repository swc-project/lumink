//! Single-file analysis with an optional caller-owned database.

use lumink_core::{Language, LanguageMetadata, Mode, SyntaxMode, TokenStreams};
use ra_ap_base_db::{
    AbsPathBuf, CrateOrigin, CrateWorkspaceData, Env, FileSet, TargetKind, VfsPath,
};
use ra_ap_hir::{CfgOptions, ChangeWithProcMacros, sym};
use ra_ap_ide::{Analysis, AnalysisHost, CrateGraphBuilder, Edition, FileId, SourceRoot};
use triomphe::Arc;

use crate::{METADATA, RustError, collect};

// Interned definitions can accumulate when successive snippets use unrelated
// names. Limit the history of each database while amortizing its setup.
const MAX_REVISIONS: usize = 128;

/// Rust highlighting for successive revisions of one virtual file.
///
/// Pass a session to [`Highlighter`](lumink_core::Highlighter) in place of
/// [`Rust`](crate::Rust). Each semantic request replaces the entire file.
/// Syntax-only requests bypass the database, which is initialized on first
/// semantic use and periodically rebuilt to limit retained history.
/// Scope a session to one editor document or one batch of embedded Rust blocks.
///
/// ```
/// use lumink_core::{Highlighter, Mode, Theme};
/// use lumink_language_rust::RustSession;
///
/// let mut session = RustSession::default();
/// let mut highlighter = Highlighter::with_mode(&mut session, &Theme::default(), Mode::Combined)?;
/// let first = highlighter.highlight_document("fn main() {}")?;
/// let edited = highlighter.highlight_document("fn main() { let x = 1; }")?;
/// session.reset();
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Default)]
pub struct RustSession {
    host: Option<AnalysisHost>,
    revisions: usize,
}

impl RustSession {
    /// Release the database and all cached revisions before the next request.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn update(&mut self, source: &str) -> Result<(Analysis, FileId), RustError> {
        if self.revisions == MAX_REVISIONS {
            self.reset();
        }
        let file = FileId::from_raw(0);
        let mut change = ChangeWithProcMacros::default();
        if self.host.is_none() {
            configure_file(&mut change, file)?;
        }
        change.change_file(file, Some(source.to_owned()));
        let host = self.host.get_or_insert_default();
        host.apply_change(change);
        self.revisions += 1;
        Ok((host.analysis(), file))
    }
}

impl Language for RustSession {
    type Error = RustError;

    fn metadata(&self) -> &'static LanguageMetadata {
        &METADATA
    }

    fn collect_tokens(&mut self, source: &str, mode: Mode) -> Result<TokenStreams, Self::Error> {
        collect::tokens(source, mode, SyntaxMode::Zed, Some(self))
    }

    fn collect_vscode_tokens(
        &mut self,
        source: &str,
        mode: Mode,
    ) -> Option<Result<TokenStreams, Self::Error>> {
        Some(collect::tokens(
            source,
            mode,
            SyntaxMode::Vscode,
            Some(self),
        ))
    }
}

pub(super) fn snapshot(
    source: &str,
    session: Option<&mut RustSession>,
) -> Result<(Analysis, FileId), RustError> {
    match session {
        Some(session) => session.update(source),
        None => Ok(Analysis::from_single_file(
            source.to_owned(),
            virtual_root()?,
        )),
    }
}

fn virtual_root() -> Result<Arc<AbsPathBuf>, RustError> {
    let root = if cfg!(windows) { "C:\\" } else { "/" };
    root.try_into()
        .map(Arc::new)
        .map_err(|_| RustError::InvalidVirtualRoot)
}

// Match Analysis::from_single_file, which exposes a read-only snapshot and
// drops its host. A session needs the host to apply subsequent text changes.
fn configure_file(change: &mut ChangeWithProcMacros, file: FileId) -> Result<(), RustError> {
    let mut files = FileSet::default();
    files.insert(file, VfsPath::new_virtual_path("/main.rs".to_owned()));
    change.set_roots(vec![SourceRoot::new_local(files)]);

    let mut cfg = CfgOptions::default();
    cfg.insert_atom(sym::test);
    let mut graph = CrateGraphBuilder::default();
    graph.add_crate_root(
        file,
        Edition::CURRENT,
        None,
        None,
        cfg,
        None,
        Env::default(),
        CrateOrigin::Local {
            repo: None,
            name: None,
        },
        vec![],
        TargetKind::Lib {
            is_proc_macro: false,
        },
        virtual_root()?,
        Arc::new(CrateWorkspaceData {
            target: Err("fixture has no layout".into()),
            toolchain: None,
        }),
    );
    change.set_crate_graph(graph);
    Ok(())
}

#[cfg(test)]
mod tests {
    use lumink_core::{tokenize_semantic, tokenize_with_syntax};

    use super::*;
    use crate::Rust;

    #[test]
    fn rebuilding_a_session_preserves_semantic_output() {
        let mut session = RustSession::default();
        assert!(session.host.is_none());
        for i in 0..MAX_REVISIONS {
            let source = format!("fn f{i}() {{}}");
            tokenize_semantic(&mut session, &source).unwrap();
        }
        assert_eq!(session.revisions, MAX_REVISIONS);
        let source = "fn main() { f0(); }";
        let actual = tokenize_semantic(&mut session, source).unwrap();
        let fresh = tokenize_semantic(&mut Rust, source).unwrap();
        assert_eq!(actual.semantic_tokens(), fresh.semantic_tokens());
        assert_eq!(session.revisions, 1);
        session.reset();
        assert!(session.host.is_none());
        assert_eq!(session.revisions, 0);
    }

    #[test]
    fn syntax_only_never_opens_or_updates_the_database() {
        let mut session = RustSession::default();
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            let doc =
                tokenize_with_syntax(&mut session, "fn f() {}", Mode::SyntaxOnly, syntax).unwrap();
            assert_eq!(doc.syntax_mode(), Some(syntax));
            assert!(session.host.is_none());
        }
        session.collect_tokens("fn g() {}", Mode::Combined).unwrap();
        session
            .collect_tokens("fn h() {}", Mode::SyntaxOnly)
            .unwrap();
        assert_eq!(session.revisions, 1);
    }
}
