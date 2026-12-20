//! Resolve typed scope IDs using a shared integer layer walk.

use std::marker::PhantomData;

use super::{
    BuildPrefix, EDGE_LIMIT, EDGE_PROBES, ExactRuns, InvalidOutput, Layer, LayerKey, Lookup,
    StackTable, VscodeSyntax, edge_capacity,
};

/// One language's canonical static names and ordered sequences.
///
/// The scope catalog macro generates these tables. Index zero denotes the
/// empty sequence. Nonempty names occupy `1..NAMES.len()`. The remaining
/// IDs index `GROUPS`, whose elements are nonzero name IDs. Constructing
/// a [`ScopeSequence`] checks the tables at compile time.
///
/// A group cannot refer to itself or another group.
///
/// ```compile_fail,E0080
/// use lumink_core::{ScopeSequence, ScopeVocabulary};
///
/// #[derive(Clone, Copy)]
/// struct Invalid;
/// impl ScopeVocabulary for Invalid {
///     const NAMES: &'static [&'static str] = &["", "leaf"];
///     const GROUPS: &'static [&'static [u16]] = &[&[2, 1]];
/// }
/// const BAD: ScopeSequence<Invalid> = ScopeSequence::new(2);
/// ```
pub trait ScopeVocabulary: Copy + 'static {
    /// Strictly increasing names in UTF-8 byte order, starting with "".
    const NAMES: &'static [&'static str];
    /// Sequences of at least two name IDs. Order and repetitions matter.
    const GROUPS: &'static [&'static [u16]];
}

// The cache treats every name ID as a distinct child. Checking adjacent
// names in the sorted catalog proves uniqueness in one pass.
const fn before(a: &[u8], b: &[u8]) -> bool {
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
        i += 1;
    }
    a.len() < b.len()
}

const fn vocabulary_len(names: &[&str], groups: &[&[u16]]) -> usize {
    assert!(
        !names.is_empty() && names[0].is_empty(),
        "scope ID zero must be empty"
    );
    assert!(names.len() - 1 <= u16::MAX as usize, "too many scope names");
    assert!(
        groups.len() <= u32::MAX as usize - names.len(),
        "too many scope sequences"
    );
    let mut i = 1;
    while i < names.len() {
        assert!(
            before(names[i - 1].as_bytes(), names[i].as_bytes()),
            "scope names must be nonempty, sorted and unique"
        );
        i += 1;
    }
    let mut rest = groups;
    while let [group, tail @ ..] = rest {
        assert!(group.len() >= 2, "scope groups require at least two names");
        let mut ids = *group;
        while let [id, more @ ..] = ids {
            assert!(
                *id != 0 && (*id as usize) < names.len(),
                "invalid scope name ID in group"
            );
            ids = more;
        }
        rest = tail;
    }
    names.len() + groups.len()
}

/// A checked index in a specific static vocabulary.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScopeSequence<V>(u32, PhantomData<V>);

impl<V: ScopeVocabulary> ScopeSequence<V> {
    const LEN: usize = vocabulary_len(V::NAMES, V::GROUPS);

    /// Construct a sequence from an ID assigned by this vocabulary.
    /// Panics if the ID is out of range. IDs can change between builds.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        assert!((id as usize) < Self::LEN, "invalid scope sequence ID");
        Self(id, PhantomData)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Yield the original names from the outermost to the innermost scope.
    pub fn iter(self) -> impl Iterator<Item = &'static str> {
        let i = self.0 as usize;
        let single = (i > 0 && i < V::NAMES.len()).then(|| V::NAMES[i]);
        let group = if i < V::NAMES.len() {
            &[][..]
        } else {
            V::GROUPS[i - V::NAMES.len()]
        };
        single
            .into_iter()
            .chain(group.iter().map(|&id| V::NAMES[usize::from(id)]))
    }
}

impl<V: ScopeVocabulary> LayerKey for ScopeSequence<V> {
    type Key = u32;

    fn key(self) -> Option<u32> {
        (!self.is_empty()).then_some(self.0)
    }

    fn finish(
        layers: &[Layer<u32>],
        source: &str,
        exact: Option<Box<ExactRuns>>,
    ) -> Result<VscodeSyntax, InvalidOutput> {
        finish_ids(layers, source, exact, V::NAMES, V::GROUPS)
    }
}

// Materialize the u32 walk once in the core crate. The name and sequence
// tables are ordinary references here, independent of the adapter's type.
#[inline(never)]
fn finish_ids(
    layers: &[Layer<u32>],
    source: &str,
    exact: Option<Box<ExactRuns>>,
    names: &'static [&'static str],
    groups: &'static [&'static [u16]],
) -> Result<VscodeSyntax, InvalidOutput> {
    Layer::finish(layers, source, exact, move |count, table| IdCache {
        slots: vec![IdEdge::default(); edge_capacity(count)],
        layer_only: table.nodes.is_empty(),
        names,
        groups,
    })
}

#[derive(Clone, Copy, Default)]
struct IdEdge {
    parent: u32,
    key: u32,
    path: u32,
}
const _: () = assert!(size_of::<IdEdge>() == 12);

struct IdCache {
    slots: Vec<IdEdge>,
    layer_only: bool,
    names: &'static [&'static str],
    groups: &'static [&'static [u16]],
}

impl Lookup<u32> for IdCache {
    #[inline]
    fn resolve(&mut self, table: &mut StackTable, parent: usize, key: u32) -> usize {
        if self.slots.is_empty() || parent > u32::MAX as usize {
            return self.descend(table, parent, key);
        }
        let parent = parent as u32;
        let hash = parent.wrapping_mul(0x9e37_79b9) ^ key.wrapping_mul(0x85eb_ca6b);
        let first = (hash >> (u32::BITS - EDGE_LIMIT.ilog2())) as usize & (self.slots.len() - 1);
        let edge = self.slots[first];
        if edge.parent == parent && edge.key == key {
            return edge.path as usize;
        }
        self.probe(table, parent, key, first)
    }
}

impl IdCache {
    fn descend(&self, table: &mut StackTable, parent: usize, key: u32) -> usize {
        if let Some(name) = self.names.get(key as usize) {
            return table.child(parent, name);
        }
        self.groups[key as usize - self.names.len()]
            .iter()
            .fold(parent, |path, &id| {
                table.child(path, self.names[usize::from(id)])
            })
    }

    #[inline(never)]
    fn probe(&mut self, table: &mut StackTable, parent: u32, key: u32, first: usize) -> usize {
        let mask = self.slots.len() - 1;
        let mut vacant = None;
        for offset in 0..EDGE_PROBES {
            let idx = (first + offset) & mask;
            let edge = self.slots[idx];
            if edge.path == 0 {
                vacant = Some(idx);
                break;
            }
            if edge.parent == parent && edge.key == key {
                return edge.path as usize;
            }
        }
        let start = parent as usize;
        let path = if !self.layer_only {
            self.descend(table, start, key)
        } else if let Some(name) = self.names.get(key as usize) {
            if vacant.is_some() && table.nodes.len() < u32::MAX as usize {
                table
                    .nodes
                    .push(BuildPrefix::new(&table.nodes, start, name, 0));
                table.nodes.len()
            } else {
                table.child(start, name)
            }
        } else {
            // Resolve prefixes through the same cache as individual names.
            let ids = self.groups[key as usize - self.names.len()];
            ids.iter()
                .fold(start, |path, &id| self.resolve(table, path, u32::from(id)))
        };
        // A prefix may have filled this slot, or the path may require a wide ID.
        if let Some(idx) = vacant
            && self.slots[idx].path == 0
            && let Ok(path) = u32::try_from(path)
        {
            self.slots[idx] = IdEdge { parent, key, path };
        }
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_single_and_repeated_names_round_trip() {
        #[derive(Clone, Copy)]
        struct Catalog;
        impl ScopeVocabulary for Catalog {
            const NAMES: &'static [&'static str] = &["", "a", "a.b", "λ"];
            const GROUPS: &'static [&'static [u16]] = &[&[3, 2, 3]];
        }
        type Seq = ScopeSequence<Catalog>;
        const GROUP: Seq = Seq::new(4);
        assert!(Seq::new(0).is_empty());
        assert!(Seq::new(0).iter().next().is_none());
        assert!(Seq::new(1).iter().eq(["a"]));
        assert!(GROUP.iter().eq(["λ", "a.b", "λ"]));
    }

    #[test]
    fn reject_malformed_names() {
        let invalid: &[&[&str]] = &[&[], &["a"], &["", ""], &["", "a", "a"], &["", "b", "a"]];
        for names in invalid {
            assert!(std::panic::catch_unwind(|| vocabulary_len(names, &[])).is_err());
        }
    }

    #[test]
    fn reject_empty_single_and_non_name_group_entries() {
        let invalid: &[&[u16]] = &[&[], &[1], &[1, 0], &[2, 1], &[3, 1]];
        for group in invalid {
            assert!(std::panic::catch_unwind(|| vocabulary_len(&["", "x"], &[group])).is_err());
        }
    }
}
