//! Syntax representations emitted alongside a language's semantic stream.

mod builder;
#[cfg(test)]
mod tests;

use std::fmt;

pub use builder::{LayerBuilder, ScopeSequence, ScopeVocabulary, VscodeSyntaxBuilder};

use crate::ByteRange;

/// Select the syntax vocabulary for combined highlighting.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SyntaxMode {
    #[default]
    Zed,
    Vscode,
}

/// One node per distinct path. Parents precede their children, with zero
/// reserved for the empty path.
#[derive(Debug)]
struct Prefix {
    parent: usize,
    scope: &'static str,
    depth: usize,
}

/// A borrowed TextMate scope stack. The leaf is the innermost scope.
///
/// # Traversal and cost
///
/// [`Self::leaf`], [`Self::parent`] and [`Self::len`] take constant time.
/// [`Self::iter_rev`] follows parent links from innermost to outermost
/// without allocating. A search can stop as soon as it finds a match.
///
/// For outermost-first TextMate output, [`Self::write_to`] copies the
/// entire path into a reusable buffer. Exporting every run this way takes
/// time proportional to the sum of the stack depths, even when runs share
/// prefixes.
#[derive(Clone, Copy)]
pub struct ScopeStack<'a> {
    // Only the last node and its parent chain belong to this stack.
    nodes: &'a [Prefix],
}

impl ScopeStack<'_> {
    /// Number of scopes, including repeated names.
    #[inline]
    #[must_use]
    pub fn len(self) -> usize {
        self.nodes.last().map_or(0, |node| node.depth)
    }

    #[inline]
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.nodes.is_empty()
    }

    /// The innermost scope.
    #[inline]
    #[must_use]
    pub fn leaf(self) -> Option<&'static str> {
        self.nodes.last().map(|node| node.scope)
    }

    /// Drop the innermost scope. The outermost scope has no parent.
    #[must_use]
    pub fn parent(self) -> Option<Self> {
        let parent = self.nodes.last()?.parent;
        (parent != 0).then(|| Self {
            nodes: &self.nodes[..parent],
        })
    }

    /// Visit names from innermost to outermost without allocating.
    #[inline]
    pub fn iter_rev(self) -> impl Iterator<Item = &'static str> + Clone {
        // The virtual root (zero) maps to usize::MAX, outside the slice.
        std::iter::successors(self.nodes.last(), move |node| {
            self.nodes.get(node.parent.wrapping_sub(1))
        })
        .map(|node| node.scope)
    }

    /// Check for an exact scope name anywhere in the stack.
    #[must_use]
    pub fn contains(self, name: &str) -> bool {
        self.iter_rev().any(|scope| scope == name)
    }

    /// Replace `out` with the scopes in TextMate order (outermost first).
    /// Once the buffer has enough capacity, subsequent calls reuse its
    /// storage. Each call still writes every scope in the stack.
    #[inline]
    pub fn write_to(self, out: &mut Vec<&'static str>) {
        out.resize(self.len(), "");
        for (slot, name) in out.iter_mut().rev().zip(self.iter_rev()) {
            *slot = name;
        }
    }

    /// Copy this stack in TextMate order. For repeated use see [`Self::write_to`].
    #[must_use]
    pub fn to_vec(self) -> Vec<&'static str> {
        let mut scopes = Vec::new();
        self.write_to(&mut scopes);
        scopes
    }
}

impl PartialEq for ScopeStack<'_> {
    fn eq(&self, other: &Self) -> bool {
        if std::ptr::eq(self.nodes.as_ptr(), other.nodes.as_ptr()) {
            return self.nodes.len() == other.nodes.len();
        }
        self.len() == other.len() && self.iter_rev().eq(other.iter_rev())
    }
}

impl Eq for ScopeStack<'_> {}

impl PartialEq<&[&str]> for ScopeStack<'_> {
    fn eq(&self, other: &&[&str]) -> bool {
        self.len() == other.len() && self.iter_rev().eq(other.iter().rev().copied())
    }
}

impl fmt::Debug for ScopeStack<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.to_vec().fmt(f)
    }
}

/// Immutable, ordered, disjoint syntax runs built by [`VscodeSyntaxBuilder`].
/// Equal prefixes share storage throughout the document.
#[derive(Debug, Default)]
pub struct VscodeSyntax {
    nodes: Vec<Prefix>,
    ranges: Vec<(ByteRange, usize)>,
}

impl VscodeSyntax {
    #[inline]
    fn stack(&self, id: usize) -> ScopeStack<'_> {
        ScopeStack {
            nodes: &self.nodes[..id],
        }
    }

    /// Visit runs in source order. Borrowing each [`ScopeStack`] takes
    /// constant time and leaves its scope names in the shared prefix tree.
    ///
    /// ```
    /// use lumink_core::{ByteRange, VscodeSyntaxBuilder};
    ///
    /// let mut builder = VscodeSyntaxBuilder::new();
    /// let variable = ByteRange::from(0..1);
    /// builder.push_layer(ByteRange::from(0..3), &["source.test"]);
    /// builder.push_layer(variable, &["variable.test"]);
    /// let syntax = builder.finish("x y").unwrap();
    /// let (range, stack) = syntax.runs().next().unwrap();
    /// assert_eq!(range, variable);
    /// assert_eq!(stack.leaf(), Some("variable.test"));
    /// assert!(stack.iter_rev().eq(["variable.test", "source.test"]));
    ///
    /// let mut names = Vec::new();
    /// stack.write_to(&mut names);
    /// assert_eq!(names, ["source.test", "variable.test"]);
    /// ```
    #[inline]
    pub fn runs(&self) -> impl ExactSizeIterator<Item = (ByteRange, ScopeStack<'_>)> {
        self.ranges
            .iter()
            .map(|&(range, id)| (range, self.stack(id)))
    }

    pub(crate) fn indexed_runs(&self) -> &[(ByteRange, usize)] {
        &self.ranges
    }

    pub(crate) fn styles(
        &self,
        theme: &crate::PreparedTheme<'_>,
    ) -> Vec<Option<crate::StylePatch>> {
        let mut styles = Vec::with_capacity(self.nodes.len() + 1);
        styles.push(None);
        // Propagate styles from outer to inner once per distinct prefix.
        // Selectors inspect ancestors from the nearest parent outwards.
        // This keeps repeated runs from rebuilding the same outermost-first path.
        for node in &self.nodes {
            let inherited = styles[node.parent].unwrap_or_default();
            let style =
                theme.vscode_step(inherited, node.scope, self.stack(node.parent).iter_rev());
            styles.push((style != crate::StylePatch::default()).then_some(style));
        }
        styles
    }
}
