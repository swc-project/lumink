//! Resolve layers supplied as static slices of scope names.

use super::{
    BuildPrefix, EDGE_LIMIT, EDGE_PROBES, ExactRuns, InvalidOutput, Layer, LayerKey, LayerScopes,
    Lookup, StackTable, VscodeSyntax, edge_capacity,
};

impl LayerKey for LayerScopes {
    type Key = Self;

    fn key(self) -> Option<Self> {
        (!self.is_empty()).then_some(self)
    }

    fn finish(
        layers: &[Layer<Self>],
        source: &str,
        exact: Option<Box<ExactRuns>>,
    ) -> Result<VscodeSyntax, InvalidOutput> {
        Layer::finish(layers, source, exact, EdgeCache::new)
    }
}

/// A transition from a parent path through one or more static scope names.
#[derive(Clone, Copy)]
struct Edge {
    parent: usize,
    scopes: LayerScopes,
    path: usize,
}

struct EdgeCache {
    slots: Vec<Edge>,
    layer_only: bool,
}

impl EdgeCache {
    fn new(layer_count: usize, table: &StackTable) -> Self {
        let empty = Edge {
            parent: 0,
            scopes: &[],
            path: 0,
        };
        let slots = vec![empty; edge_capacity(layer_count)];
        Self {
            slots,
            layer_only: table.nodes.is_empty(),
        }
    }

    // Scope names tend to share both a long category prefix and a language
    // suffix. Sample four bytes near the end of the innermost name. The
    // sample selects a slot. A hit requires equality of the complete key.
    #[inline]
    fn hash(parent: usize, scopes: LayerScopes) -> usize {
        let name = scopes.last().expect("nonempty layer");
        let sample = name
            .as_bytes()
            .last_chunk::<10>()
            .map_or(0, |&[a, b, c, d, ..]| u32::from_le_bytes([a, b, c, d]));
        let key = sample ^ name.len() as u32 ^ ((parent as u32) << 8);
        (key.wrapping_mul(0x9e37_79b9) >> (u32::BITS - EDGE_LIMIT.ilog2())) as usize
    }
}

impl Lookup<LayerScopes> for EdgeCache {
    #[inline]
    fn resolve(&mut self, table: &mut StackTable, parent: usize, scopes: LayerScopes) -> usize {
        if self.slots.is_empty() {
            return table.descend(parent, scopes);
        }
        let first = Self::hash(parent, scopes) & (self.slots.len() - 1);
        // Pointer equality short-circuits the common case. The probe also
        // checks equal values stored separately.
        let edge = self.slots[first];
        if edge.parent == parent && std::ptr::eq(edge.scopes, scopes) {
            return edge.path;
        }
        self.probe(table, parent, scopes, first)
    }
}

impl EdgeCache {
    #[inline(never)]
    fn probe(
        &mut self,
        table: &mut StackTable,
        parent: usize,
        scopes: LayerScopes,
        first: usize,
    ) -> usize {
        let mask = self.slots.len() - 1;
        let mut vacant = None;
        for offset in 0..EDGE_PROBES {
            let index = (first + offset) & mask;
            let edge = self.slots[index];
            if edge.path == 0 {
                vacant = Some(index);
                break;
            }
            if edge.parent == parent && (std::ptr::eq(edge.scopes, scopes) || edge.scopes == scopes)
            {
                return edge.path;
            }
        }

        // Exact runs may have interned any prefix before the layer walk.
        // With layers alone, a vacant slot proves a single edge is new.
        let path = match scopes {
            _ if !self.layer_only => table.descend(parent, scopes),
            [name] if vacant.is_some() => {
                table
                    .nodes
                    .push(BuildPrefix::new(&table.nodes, parent, name, 0));
                table.nodes.len()
            }
            [name] => table.child(parent, name),
            // Intern each prefix through the same single-edge lookup, so
            // [a, b] and two nested layers [a], [b] share the same nodes.
            _ => scopes.iter().fold(parent, |path, name| {
                self.resolve(table, path, std::slice::from_ref(name))
            }),
        };
        if let Some(index) = vacant
            && self.slots[index].path == 0
        {
            // A prefix of a multi-name layer can have taken this slot.
            self.slots[index] = Edge {
                parent,
                scopes,
                path,
            };
        }
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_slices_at_distinct_addresses_occupy_one_slot() {
        static SCOPES: [[&str; 1]; 64] = [["variable.other.readwrite.js"]; 64];
        let mut table = StackTable::default();
        let mut cache = EdgeCache::new(SCOPES.len(), &table);
        for layer in &SCOPES {
            assert_eq!(cache.resolve(&mut table, 0, layer), 1);
        }
        assert_eq!(cache.slots.iter().filter(|edge| edge.path != 0).count(), 1);
    }
}
