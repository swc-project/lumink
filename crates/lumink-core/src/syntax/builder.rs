//! Construct scope paths and merge exact runs with parser layers.

use std::{collections::HashMap, num::NonZeroU32};

use super::{Prefix, VscodeSyntax};
use crate::{ByteRange, InvalidOutput};

type LayerScopes = &'static [&'static str];

struct Layer {
    range: ByteRange,
    scopes: LayerScopes,
}

impl Layer {
    fn new(range: ByteRange, scopes: LayerScopes) -> Option<Self> {
        (range.start != range.end && !scopes.is_empty()).then_some(Self { range, scopes })
    }
}

// Even indices open a layer, odd indices close it. The dense schedule
// uses these indices as links without allocating two records per layer.
#[derive(Clone, Copy)]
struct Boundary(usize);

impl Boundary {
    fn start(layer: usize) -> Self {
        Self(2 * layer)
    }

    fn end(layer: usize) -> Self {
        Self(2 * layer + 1)
    }

    fn from_link(link: u32) -> Option<Self> {
        link.checked_sub(1).map(|i| Self(i as usize))
    }

    fn layer(self) -> usize {
        self.0 / 2
    }

    fn is_start(self) -> bool {
        self.0.is_multiple_of(2)
    }
}

// The heads and links of a dense schedule have the same lifetime. Small
// inputs fit on the stack, larger ones need only a single allocation.
#[derive(Default)]
struct BoundaryStorage {
    inline: [u32; 32],
    heap: Vec<u32>,
}

impl BoundaryStorage {
    fn links(&mut self, len: usize) -> &mut [u32] {
        if len <= self.inline.len() {
            &mut self.inline[..len]
        } else {
            self.heap = vec![0; len];
            &mut self.heap
        }
    }
}

// Dense source offsets allow a linear schedule without comparison sorting.
enum BoundaryOrder<'a> {
    Dense {
        heads: &'a [u32],
        next: &'a [u32],
    },
    Sorted {
        events: Vec<(u32, Boundary)>,
        cursor: usize,
    },
}

impl<'a> BoundaryOrder<'a> {
    fn new(layers: &[Layer], source_len: usize, storage: &'a mut BoundaryStorage) -> Self {
        let count = layers.len() * 2;
        // Only allocate per-byte indices for moderately sized, dense inputs.
        if source_len <= 4 * 1024 * 1024 && source_len / 8 <= count && count < u32::MAX as usize {
            let links = storage.links(source_len + 1 + count);
            let (heads, next) = links.split_at_mut(source_len + 1);
            let mut prepend = |offset: u32, event: Boundary| {
                next[event.0] = std::mem::replace(&mut heads[offset as usize], event.0 as u32 + 1);
            };
            // At a shared offset close children first, then open parents
            // first. Adjacent and nested spans need only pops and pushes.
            for (id, layer) in layers.iter().enumerate().rev() {
                prepend(layer.range.start, Boundary::start(id));
            }
            for (id, layer) in layers.iter().enumerate() {
                prepend(layer.range.end, Boundary::end(id));
            }
            Self::Dense { heads, next }
        } else {
            let mut events = Vec::with_capacity(count);
            for (id, layer) in layers.iter().enumerate() {
                events.push((layer.range.start, Boundary::start(id)));
                events.push((layer.range.end, Boundary::end(id)));
            }
            // Use the dense schedule's nesting order at coincident offsets.
            // Deep layers sharing an endpoint then use stack pushes and pops.
            events.sort_unstable_by_key(|&(offset, event)| {
                let layer = event.layer();
                if event.is_start() {
                    (offset, true, layer)
                } else {
                    (offset, false, !layer)
                }
            });
            Self::Sorted { events, cursor: 0 }
        }
    }

    /// Find the next layer boundary, line break or end of input.
    fn next_offset(&self, bytes: &[u8], from: usize) -> usize {
        match self {
            Self::Dense { heads, .. } => (from..bytes.len())
                .find(|&at| heads[at] != 0 || matches!(bytes[at], b'\r' | b'\n'))
                .unwrap_or(bytes.len()),
            Self::Sorted { events, cursor } => {
                // In a sparse gap only CR/LF can split a run.
                let end = events.get(*cursor).map_or(bytes.len(), |e| e.0 as usize);
                bytes[from..end]
                    .iter()
                    .position(|b| matches!(b, b'\r' | b'\n'))
                    .map_or(end, |n| from + n)
            }
        }
    }

    fn first(&self, offset: usize) -> Option<Boundary> {
        match self {
            Self::Dense { heads, .. } => Boundary::from_link(heads[offset]),
            Self::Sorted { events, cursor } => events
                .get(*cursor)
                .filter(|(at, _)| *at as usize == offset)
                .map(|&(_, event)| event),
        }
    }

    fn advance(&mut self, event: Boundary, offset: usize) -> Option<Boundary> {
        match self {
            Self::Dense { next, .. } => Boundary::from_link(next[event.0]),
            Self::Sorted { cursor, .. } => {
                *cursor += 1;
                self.first(offset)
            }
        }
    }
}

/// One successful transition from a parent path through a static layer.
/// Equal pointers and lengths are sufficient to reuse the result. Misses
/// always go through the same value-based interner, even for equal slices.
#[derive(Clone, Copy)]
struct Edge {
    parent: usize,
    scopes: LayerScopes,
    path: usize,
}

impl Edge {
    const EMPTY: Self = Self {
        parent: 0,
        scopes: &[],
        path: 0,
    };

    #[inline]
    fn resolve(
        entries: &mut [Self],
        table: &mut StackTable,
        parent: usize,
        scopes: LayerScopes,
    ) -> usize {
        if entries.is_empty() {
            return table.descend(parent, scopes);
        }
        let address = scopes.as_ptr().addr() / size_of::<&str>();
        let mixed = address ^ (address >> 8) ^ parent.wrapping_mul(0x9e37_79b9);
        let mask = entries.len() - 1;
        let first = mixed & mask;
        let alternate = (first + 1) & mask;
        for index in [first, alternate] {
            let entry = entries[index];
            if entry.parent == parent && std::ptr::eq(entry.scopes, scopes) {
                return entry.path;
            }
        }
        let path = table.descend(parent, scopes);
        let index = if entries[first].path != 0 && entries[alternate].path == 0 {
            alternate
        } else {
            first
        };
        entries[index] = Self {
            parent,
            scopes,
            path,
        };
        path
    }
}

/// A layer's path is stable until the first change to one of its ancestors.
/// Resolve only the suffix that survives to the next nonempty interval.
struct ActiveLayers<'a> {
    layers: &'a [Layer],
    active: Vec<(usize, usize)>,
    resolved: usize,
    edges: Vec<Edge>,
}

impl<'a> ActiveLayers<'a> {
    fn new(layers: &'a [Layer]) -> Self {
        Self {
            layers,
            active: Vec::new(),
            resolved: 0,
            edges: if layers.len() < 64 {
                Vec::new()
            } else {
                vec![Edge::EMPTY; (layers.len() / 2).min(256).next_power_of_two()]
            },
        }
    }

    fn apply(&mut self, event: Boundary) {
        let layer = event.layer();
        if event.is_start() {
            if self.active.last().is_none_or(|last| last.0 < layer) {
                self.active.push((layer, 0));
                return;
            }
            let pos = self.active.partition_point(|item| item.0 < layer);
            self.active.insert(pos, (layer, 0));
            self.resolved = self.resolved.min(pos);
        } else if self.active.last().is_some_and(|last| last.0 == layer) {
            self.active.pop();
            self.resolved = self.resolved.min(self.active.len());
        } else {
            let pos = self.active.partition_point(|item| item.0 < layer);
            self.active.remove(pos);
            self.resolved = self.resolved.min(pos);
        }
    }

    #[inline]
    fn emit(&mut self, table: &mut StackTable, range: ByteRange) {
        let (prefix, suffix) = self.active.split_at_mut(self.resolved);
        let mut id = prefix.last().map_or(0, |last| last.1);
        for (layer, path) in suffix {
            id = Edge::resolve(&mut self.edges, table, id, self.layers[*layer].scopes);
            *path = id;
        }
        self.resolved = self.active.len();
        if id != 0 {
            table.ranges.push((range, id));
        }
    }
}

/// Assemble parser-owned context and token layers into complete scope stacks.
/// Register parents before children and supply scope names outermost first
/// within each layer or exact run. Include a root layer over the source for
/// full coverage, or supply only exact runs to keep gaps unstyled.
/// Exact runs can be supplied before, between or after the layers.
#[derive(Default)]
pub struct VscodeSyntaxBuilder {
    layers: Vec<Layer>,
    // Keep the context cache out of builders that only register layers.
    exact: Option<Box<ExactRuns>>,
}

impl FromIterator<(ByteRange, LayerScopes)> for VscodeSyntaxBuilder {
    fn from_iter<T: IntoIterator<Item = (ByteRange, LayerScopes)>>(layers: T) -> Self {
        // An owned layer buffer can be filtered and collected in place.
        Self {
            layers: layers
                .into_iter()
                .filter_map(|(range, scopes)| Layer::new(range, scopes))
                .collect(),
            exact: None,
        }
    }
}

impl VscodeSyntaxBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register one region. Empty ranges and scope lists have no effect.
    /// The start of each range must not exceed its end.
    #[inline]
    pub fn push_layer(&mut self, range: ByteRange, scopes: LayerScopes) {
        if let Some(layer) = Layer::new(range, scopes) {
            self.layers.push(layer);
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

    /// Supply an exact run for a recurring parser context.
    ///
    /// Each pair of zero-based depth and key (such as the opening node's
    /// index) must identify one stack within this builder. A sibling replaces
    /// the cached entry at its depth. The closure runs only on a cache miss.
    /// The same range requirements apply as for [`Self::push_run`].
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
        if let Some(index) = self.layers.iter().position(|layer| {
            let range = layer.range;
            range.start > range.end
                || !source.is_char_boundary(range.start as usize)
                || !source.is_char_boundary(range.end as usize)
        }) {
            return Err(InvalidOutput::VscodeLayer(index));
        }
        Ok(())
    }

    /// Emit disjoint runs, excluding physical CR/LF as TextMate does.
    /// The source length must fit u32 and all ranges must lie on UTF-8
    /// boundaries within it. With debug assertions enabled, this reports
    /// invalid layers, exact runs, and overlaps as [`InvalidOutput`].
    pub fn finish(self, source: &str) -> Result<VscodeSyntax, InvalidOutput> {
        #[cfg(debug_assertions)]
        self.validate(source)?;
        let mut table = self.exact.map(|runs| runs.table).unwrap_or_default();
        if self.layers.is_empty() {
            return Ok(table.finish());
        }
        if table.ranges.is_empty() {
            Self::sweep(&self.layers, source, &mut table, std::iter::empty());
        } else {
            // Every exact run survives the sweep. Keep its interned path and
            // start the output buffer at the capacity already needed for runs.
            let runs = std::mem::take(&mut table.ranges);
            table.ranges.reserve(runs.capacity());
            Self::sweep(&self.layers, source, &mut table, runs.into_iter());
        }
        Ok(table.finish())
    }

    // The empty iterator removes run merging from the layer-only path.
    fn sweep(
        layers: &[Layer],
        source: &str,
        table: &mut StackTable,
        runs: impl Iterator<Item = (ByteRange, usize)>,
    ) {
        let mut storage = BoundaryStorage::default();
        let mut order = BoundaryOrder::new(layers, source.len(), &mut storage);
        let mut active = ActiveLayers::new(layers);
        let mut runs = runs.peekable();
        let mut cursor = 0;
        let bytes = source.as_bytes();
        let mut offset = order.next_offset(bytes, 0);
        loop {
            let end = offset as u32;
            while let Some((range, id)) = runs.next_if(|(range, _)| range.start < end) {
                if cursor < range.start {
                    active.emit(table, (cursor..range.start).into());
                }
                cursor = range.end;
                table.ranges.push((range, id));
            }
            if cursor < end {
                active.emit(table, (cursor..end).into());
            }
            if offset == bytes.len() {
                break;
            }

            let mut next = order.first(offset);
            while let Some(event) = next {
                active.apply(event);
                next = order.advance(event, offset);
            }
            // An exact run may already have advanced past several boundaries.
            cursor = cursor.max(end + u32::from(matches!(bytes[offset], b'\r' | b'\n')));
            offset = order.next_offset(bytes, offset + 1);
        }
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
