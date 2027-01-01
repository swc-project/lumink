//! Construct scope paths and merge exact runs with parser layers.

use std::{collections::HashMap, num::NonZeroU32};

use memchr::memchr2_iter;

use super::{Prefix, VscodeSyntax};
use crate::{ByteRange, InvalidOutput};

mod ids;
mod strings;

pub use ids::{ScopeSequence, ScopeVocabulary};

type LayerScopes = &'static [&'static str];

/// A [`LayerBuilder`] for static slices of TextMate scope names.
pub type VscodeSyntaxBuilder = LayerBuilder<LayerScopes>;

// Keep the vocabulary in the builder's type. Erase it on insertion so every
// integer adapter shares the same layer storage and assembly loop.
trait LayerKey: Copy + 'static {
    type Key: Copy + 'static;

    fn key(self) -> Option<Self::Key>;

    fn finish(
        layers: &[Layer<Self::Key>],
        source: &str,
        exact: Option<Box<ExactRuns>>,
    ) -> Result<VscodeSyntax, InvalidOutput>;
}

trait Lookup<K> {
    fn resolve(&mut self, table: &mut StackTable, parent: usize, key: K) -> usize;
}

// Both caches keep occupied slots in place. A key that overflows a probe
// must keep using the sibling table for the rest of the layer walk.
const EDGE_LIMIT: usize = 2048;
const EDGE_PROBES: usize = 6;

fn edge_capacity(layer_count: usize) -> usize {
    if layer_count < 64 {
        0
    } else {
        (layer_count / 2).min(EDGE_LIMIT).next_power_of_two()
    }
}

struct Layer<K> {
    range: ByteRange,
    scopes: K,
}

impl<K> Layer<K> {
    fn new(range: ByteRange, scopes: impl LayerKey<Key = K>) -> Option<Self> {
        if range.start == range.end {
            return None;
        }
        scopes.key().map(|scopes| Self { range, scopes })
    }
}

/// Build TextMate stacks from nested layers and exact runs. Use
/// [`VscodeSyntaxBuilder`] for strings or [`ScopeSequence`] for typed IDs.
///
/// List scopes from outermost to innermost. Include a root layer for
/// full coverage. Layers and exact runs have independent ordering, so
/// you can interleave [`Self::push_layer`] and [`Self::push_run`] calls.
#[expect(
    private_bounds,
    reason = "only static slices and typed scope IDs are valid layer keys"
)]
pub struct LayerBuilder<S: LayerKey> {
    layers: Vec<Layer<S::Key>>,
    // Only streaming frontends need to remember the parents whose ends
    // are still unknown. Empty scope lists still consume a matching close.
    open: Vec<Option<usize>>,
    // Keep the context cache out of builders that only register layers.
    exact: Option<Box<ExactRuns>>,
}

impl<S: LayerKey> Default for LayerBuilder<S> {
    fn default() -> Self {
        Self {
            layers: Vec::new(),
            open: Vec::new(),
            exact: None,
        }
    }
}

impl<S: LayerKey> FromIterator<(ByteRange, S)> for LayerBuilder<S> {
    fn from_iter<T: IntoIterator<Item = (ByteRange, S)>>(layers: T) -> Self {
        // An owned layer buffer can be filtered and collected in place.
        Self {
            layers: layers
                .into_iter()
                .filter_map(|(range, scopes)| Layer::new(range, scopes))
                .collect(),
            ..Self::default()
        }
    }
}

#[expect(
    private_bounds,
    reason = "the layer key controls private stack assembly"
)]
impl<S: LayerKey> LayerBuilder<S> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reserve space for `additional` layers when the parser knows the token count.
    pub fn reserve_layers(&mut self, additional: usize) {
        self.layers.reserve_exact(additional);
    }

    /// Add layers in source order, parents first. Overlapping ranges must
    /// nest. Equal ranges nest in insertion order. Empty ranges and empty
    /// scope lists have no effect.
    #[inline]
    pub fn push_layer(&mut self, range: ByteRange, scopes: S) {
        if let Some(layer) = Layer::new(range, scopes) {
            self.layers.push(layer);
        }
    }

    /// Start a parent before its end is known. Children may use either
    /// [`Self::push_layer`] or nested opens. Each open, including one with
    /// no scopes, must be paired with [`Self::close_layer`] before finishing.
    pub fn open_layer(&mut self, start: u32, scopes: S) {
        let index = scopes.key().map(|scopes| {
            let index = self.layers.len();
            self.layers.push(Layer {
                range: (start..start).into(),
                scopes,
            });
            index
        });
        self.open.push(index);
    }

    /// Set the exclusive end of the innermost open layer in place. The
    /// completed ranges must obey the same ordering as [`Self::push_layer`].
    ///
    /// # Panics
    ///
    /// Panics if no layer is open or an empty layer contains children.
    pub fn close_layer(&mut self, end: u32) {
        let Some(index) = self.open.pop().expect("no open layer") else {
            return;
        };
        let range = &mut self.layers[index].range;
        if range.start == end {
            assert_eq!(self.layers.len(), index + 1, "empty layer with children");
            self.layers.pop();
        } else {
            range.end = end;
        }
    }

    /// Supply a complete stack that replaces all layers over this range.
    /// Exact runs must be nonempty, disjoint and in source order. They may
    /// cross layer boundaries but must not include line breaks.
    pub fn push_run(&mut self, range: ByteRange, scopes: &[&'static str]) {
        self.exact
            .get_or_insert_default()
            .table
            .push(0, range, scopes);
    }

    /// Extend the common prefix used by [`Self::push_scoped_run`].
    /// The prefix starts empty. [`Self::push_run`], [`Self::push_run_in_context`]
    /// and [`Self::push_layer`] are independent of it.
    #[inline]
    pub fn enter_scopes(&mut self, scopes: &[&'static str]) {
        let runs = self.exact.get_or_insert_default();
        runs.prefix = runs.table.descend(runs.prefix, scopes);
    }

    /// Remove the innermost `count` scopes from the common prefix.
    ///
    /// # Panics
    /// Panics if `count` exceeds the current prefix depth.
    #[inline]
    pub fn leave_scopes(&mut self, count: usize) {
        let runs = self.exact.get_or_insert_default();
        for _ in 0..count {
            runs.prefix = runs.table.nodes[runs.prefix - 1].path.parent;
        }
    }

    /// Supply a run relative to the current prefix, leaving it unchanged.
    /// The combined stack must be nonempty. The range requirements are
    /// the same as for [`Self::push_run`].
    #[inline]
    pub fn push_scoped_run(&mut self, range: ByteRange, suffix: &[&'static str]) {
        let runs = self.exact.get_or_insert_default();
        runs.table.push(runs.prefix, range, suffix);
    }

    /// Reuse an exact stack for a recurring parser context. Each pair of
    /// `depth` and `key` must identify one stack. A sibling can evict the
    /// entry at its depth, so `scopes` may run again for the same key.
    /// The range must satisfy [`Self::push_run`].
    #[inline]
    pub fn push_run_in_context<'a>(
        &mut self,
        range: ByteRange,
        depth: usize,
        key: usize,
        scopes: impl FnOnce() -> &'a [&'static str],
    ) {
        let runs = self.exact.get_or_insert_default();
        let cached = if depth < INLINE_LEVELS {
            runs.levels[depth]
        } else {
            runs.deeper.get(depth - INLINE_LEVELS).copied().flatten()
        };
        let id = match cached {
            Some(entry) if entry.key as usize == key => (entry.stack.get() - 1) as usize,
            _ => runs.resolve(depth, key, scopes()),
        };
        runs.table.ranges.push((range, id));
    }

    #[cfg(debug_assertions)]
    fn validate(&self, source: &str) -> Result<(), InvalidOutput> {
        u32::try_from(source.len()).map_err(|_| InvalidOutput::SourceTooLarge)?;
        if let Some(runs) = &self.exact {
            runs.validate(source)?;
        }
        for (index, layer) in self.layers.iter().enumerate() {
            let range = layer.range;
            if range.start > range.end
                || !source.is_char_boundary(range.start as usize)
                || !source.is_char_boundary(range.end as usize)
                || (index > 0 && range.start < self.layers[index - 1].range.start)
            {
                return Err(InvalidOutput::VscodeLayer(index));
            }
        }
        Ok(())
    }

    /// Emit disjoint runs that exclude carriage returns and line feeds.
    /// The source length must fit in `u32` and all offsets must fall on UTF-8
    /// boundaries. Debug builds check these and the ordering requirements.
    pub fn finish(self, source: &str) -> Result<VscodeSyntax, InvalidOutput> {
        if let Some(index) = self.open.first() {
            return Err(InvalidOutput::VscodeLayer(
                index.unwrap_or(self.layers.len()),
            ));
        }
        #[cfg(debug_assertions)]
        self.validate(source)?;
        S::finish(&self.layers, source, self.exact)
    }
}

impl<K: Copy + 'static> Layer<K> {
    fn finish<C: Lookup<K>>(
        layers: &[Self],
        source: &str,
        exact: Option<Box<ExactRuns>>,
        cache: impl FnOnce(usize, &StackTable) -> C,
    ) -> Result<VscodeSyntax, InvalidOutput> {
        let mut table = exact.map(|runs| runs.table).unwrap_or_default();
        if layers.is_empty() {
            return Ok(table.finish());
        }
        let edges = cache(layers.len(), &table);
        let runs = std::mem::take(&mut table.ranges);
        if runs.is_empty() {
            // Allow for gaps between siblings, but cap the estimate because
            // many nested layers can collapse to a single run.
            let count = layers.len().min(32 * 1024);
            table
                .ranges
                .reserve_exact((count + count / 4).min(source.len()));
            // Repeated syntax reuses paths even as the run count grows.
            table.nodes.reserve_exact(count.min(256));
            Layer::assemble(layers, source, edges, &mut table, std::iter::empty())?;
        } else {
            Layer::assemble(layers, source, edges, &mut table, runs.into_iter())?;
        }
        Ok(table.finish())
    }

    // The empty iterator removes exact-run merging from the layer-only path.
    fn assemble(
        layers: &[Self],
        source: &str,
        edges: impl Lookup<K>,
        table: &mut StackTable,
        mut runs: impl Iterator<Item = (ByteRange, usize)>,
    ) -> Result<(), InvalidOutput> {
        let mut breaks = memchr2_iter(b'\r', b'\n', source.as_bytes());
        let mut next_break = || breaks.next().map_or(u32::MAX, |at| at as u32);
        let mut newline = next_break();
        let mut gap = |table: &mut StackTable, mut start: u32, end: u32, path: usize| {
            if path == 0 {
                while newline < end {
                    newline = next_break();
                }
                return;
            }
            if end <= newline {
                table.ranges.push(((start..end).into(), path));
                return;
            }
            while newline < end {
                if start < newline {
                    table.ranges.push(((start..newline).into(), path));
                }
                start = newline + 1;
                newline = next_break();
            }
            if start < end {
                table.ranges.push(((start..end).into(), path));
            }
        };

        // An exact run can cover several layers. Clip their output without
        // changing the boundaries visited by the layer walk.
        let mut next_run = runs.next();
        let mut covered = 0;
        let emit = |table: &mut StackTable, start: u32, end: u32, path: usize| {
            let mut start = start.max(covered);
            while let Some((range, id)) = next_run
                && range.start < end
            {
                if start < range.start {
                    gap(table, start, range.start, path);
                }
                table.ranges.push((range, id));
                covered = range.end;
                start = covered;
                next_run = runs.next();
            }
            if start < end {
                gap(table, start, end, path);
            }
        };
        Self::walk_layers(layers, source.len() as u32, edges, table, emit)?;
        table.ranges.extend(next_run);
        table.ranges.extend(runs);
        Ok(())
    }

    fn walk_layers(
        layers: &[Self],
        mut end: u32,
        mut edges: impl Lookup<K>,
        table: &mut StackTable,
        mut emit: impl FnMut(&mut StackTable, u32, u32, usize),
    ) -> Result<(), InvalidOutput> {
        // The implicit root leaves gaps unstyled. Only save ancestors when
        // the following layer starts inside this one.
        let mut parents = Vec::new();
        let mut cursor = 0;
        let mut path = 0;
        for (index, layer) in layers.iter().enumerate() {
            let range = layer.range;
            while end <= range.start {
                if cursor < end {
                    emit(table, cursor, end, path);
                    cursor = end;
                }
                (end, path) = parents.pop().expect("nonempty layers start before EOF");
            }
            #[cfg(debug_assertions)]
            if range.end > end {
                return Err(InvalidOutput::VscodeLayer(index));
            }
            if cursor < range.start {
                emit(table, cursor, range.start, path);
            }
            let id = edges.resolve(table, path, layer.scopes);
            if layers
                .get(index + 1)
                .is_some_and(|next| next.range.start < range.end)
            {
                parents.push((end, path));
                (end, path) = (range.end, id);
                cursor = range.start;
            } else {
                emit(table, range.start, range.end, id);
                cursor = range.end;
            }
        }
        while let Some(parent) = parents.pop() {
            if cursor < end {
                emit(table, cursor, end, path);
                cursor = end;
            }
            (end, path) = parent;
        }
        Ok(())
    }
}

// A cache entry fits in eight bytes, including the empty state. Indices
// outside this representation still go through the full stack interner.
#[derive(Clone, Copy)]
struct ContextStack {
    key: u32,
    stack: NonZeroU32,
}

const INLINE_LEVELS: usize = 32;

impl ContextStack {
    fn new(key: usize, id: usize) -> Option<Self> {
        Some(Self {
            key: u32::try_from(key).ok()?,
            stack: NonZeroU32::new(u32::try_from(id + 1).ok()?)?,
        })
    }
}

#[derive(Default)]
struct ExactRuns {
    table: StackTable,
    prefix: usize,
    levels: [Option<ContextStack>; INLINE_LEVELS],
    deeper: Vec<Option<ContextStack>>,
}

impl ExactRuns {
    fn resolve(&mut self, depth: usize, key: usize, scopes: &[&'static str]) -> usize {
        let id = self.table.descend(0, scopes);
        let entry = ContextStack::new(key, id);
        if depth < INLINE_LEVELS {
            self.levels[depth] = entry;
        } else {
            let index = depth - INLINE_LEVELS;
            // Grow in blocks as we descend. A sparse depth alone must not
            // force an allocation larger than the number of observed runs.
            if index >= self.deeper.len() {
                if index > self.table.ranges.len() {
                    return id;
                }
                self.deeper
                    .resize((index + 1).next_multiple_of(INLINE_LEVELS), None);
            }
            self.deeper[index] = entry;
        }
        id
    }

    #[cfg(debug_assertions)]
    fn validate(&self, source: &str) -> Result<(), InvalidOutput> {
        let mut previous = ByteRange::default();
        for (index, &(range, id)) in self.table.ranges.iter().enumerate() {
            if range.start < previous.start
                || range.start >= range.end
                || id == 0
                || !source.is_char_boundary(range.start as usize)
                || !source.is_char_boundary(range.end as usize)
                || source.as_bytes()[range.start as usize..range.end as usize]
                    .iter()
                    .any(|b| matches!(b, b'\r' | b'\n'))
            {
                return Err(InvalidOutput::VscodeRun(index));
            }
            if range.start < previous.end {
                return Err(InvalidOutput::VscodeOverlap(index));
            }
            previous = range;
        }
        Ok(())
    }
}

// Only construction needs child and sibling links. Keep their storage
// bounded and fall back to the wide index for paths that do not fit.
struct BuildPrefix {
    path: Prefix,
    first: u32,
    next: u32,
}

impl BuildPrefix {
    fn new(nodes: &[Self], parent: usize, scope: &'static str, next: u32) -> Self {
        let depth = if parent == 0 {
            1
        } else {
            nodes[parent - 1].path.depth + 1
        };
        Self {
            path: Prefix {
                parent,
                scope,
                depth,
            },
            first: 0,
            next,
        }
    }
}

#[derive(Default)]
struct StackTable {
    nodes: Vec<BuildPrefix>,
    ranges: Vec<(ByteRange, usize)>,
    root: u32,
    wide: HashMap<(usize, &'static str), usize>,
}

impl StackTable {
    fn finish(self) -> VscodeSyntax {
        VscodeSyntax {
            nodes: self.nodes.into_iter().map(|node| node.path).collect(),
            ranges: self.ranges,
        }
    }

    #[inline]
    fn child(&mut self, parent: usize, scope: &'static str) -> usize {
        let first = if parent == 0 {
            self.root
        } else {
            self.nodes[parent - 1].first
        };
        let mut at = first;
        // A short sibling list handles small vocabularies without a hash table.
        for _ in 0..8 {
            if at == 0 {
                let Ok(id) = u32::try_from(self.nodes.len() + 1) else {
                    break;
                };
                self.nodes
                    .push(BuildPrefix::new(&self.nodes, parent, scope, first));
                if parent == 0 {
                    self.root = id;
                } else {
                    self.nodes[parent - 1].first = id;
                }
                return id as usize;
            }
            let node = &self.nodes[at as usize - 1];
            if std::ptr::eq(node.path.scope, scope) || node.path.scope == scope {
                return at as usize;
            }
            at = node.next;
        }
        self.wide_child(parent, scope)
    }

    fn wide_child(&mut self, parent: usize, scope: &'static str) -> usize {
        *self.wide.entry((parent, scope)).or_insert_with(|| {
            self.nodes
                .push(BuildPrefix::new(&self.nodes, parent, scope, 0));
            self.nodes.len()
        })
    }

    fn descend(&mut self, parent: usize, scopes: &[&'static str]) -> usize {
        scopes.iter().fold(parent, |id, &name| self.child(id, name))
    }

    fn push(&mut self, prefix: usize, range: ByteRange, scopes: &[&'static str]) {
        let id = self.descend(prefix, scopes);
        self.ranges.push((range, id));
    }
}
