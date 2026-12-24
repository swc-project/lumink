//! Breadth-first promoted-member lookup over the retained type graph.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::{Analysis, SymbolId, Type, TypeId};

// A direct lookup follows a single path through aliases, pointers and
// instantiated types. Reuse the visited slots across selectors in this file.
#[derive(Default)]
pub(super) struct MemberPath {
    seen: Vec<usize>,
    generation: usize,
}

impl MemberPath {
    fn begin(&mut self) {
        if self.generation == usize::MAX {
            self.seen.clear();
            self.generation = 0;
        }
        self.generation += 1;
    }

    fn visit(&mut self, id: TypeId) -> bool {
        if id >= self.seen.len() {
            self.seen.resize(id + 1, 0);
        }
        std::mem::replace(&mut self.seen[id], self.generation) != self.generation
    }
}

impl Analysis<'_> {
    pub(super) fn member(&mut self, typ: TypeId, name: &str) -> Option<(SymbolId, TypeId)> {
        // Most selectors resolve directly or have no known receiver. Only
        // allocate a search frontier when promotion can change the result.
        let (direct, children) = self.direct_member(typ, name);
        if direct.is_some() || children.is_empty() {
            return direct;
        }

        // Only the shallowest matching depth participates. Coalescing identical
        // nodes must retain multiplicity: two paths to one declaration are
        // ambiguous too. Counts above two cannot change that decision.
        let mut level = BTreeMap::new();
        add_children(&mut level, children, 1);
        // Interface embedding combines method sets. Repeating the same method
        // through compatible interfaces does not introduce struct promotion ambiguity.
        let base = self.underlying(typ);
        let is_interface = matches!(self.types[base], Type::Interface(_));
        let mut visited = HashSet::from([typ]);
        while !level.is_empty() {
            let mut next = BTreeMap::<TypeId, u8>::new();
            let mut found = None;
            for (typ, paths) in level {
                if !visited.insert(typ) {
                    continue;
                }
                let (candidate, children) = self.direct_member(typ, name);
                if let Some(candidate) = candidate {
                    if !is_interface && (paths > 1 || found.is_some()) {
                        return None;
                    }
                    found.get_or_insert(candidate);
                }
                add_children(&mut next, children, paths);
            }
            if found.is_some() {
                return found;
            }
            level = next;
        }
        None
    }

    fn direct_member(
        &mut self,
        typ: TypeId,
        name: &str,
    ) -> (Option<(SymbolId, TypeId)>, Vec<TypeId>) {
        let mut current = typ;
        let mut substitutions = HashMap::new();
        self.member_path.begin();
        let symbol = loop {
            current = self.base(current);
            if !self.member_path.visit(current) {
                return (None, Vec::new());
            }
            if let Some(&id) = self.methods.get(&current).and_then(|m| m.get(name)) {
                break id;
            }
            match &self.types[current] {
                Type::Instance { base, arguments } => {
                    let base = self.base(*base);
                    let arguments = arguments.clone();
                    if let Type::Named { params, .. } = &self.types[base] {
                        let params = params.clone();
                        for (param, arg) in params.into_iter().zip(arguments) {
                            let arg = self.substitute(arg, &substitutions);
                            substitutions.insert(param, arg);
                        }
                    }
                    current = base;
                }
                Type::Named { underlying, .. } => current = *underlying,
                Type::Pointer(t) => current = *t,
                Type::Struct(fields) | Type::Interface(fields) | Type::Namespace(fields) => {
                    if let Some(&id) = fields.get(name) {
                        break id;
                    }
                    let children = self.embedded.get(&current).cloned().unwrap_or_default();
                    let children = children
                        .into_iter()
                        .map(|t| self.substitute(t, &substitutions))
                        .collect();
                    return (None, children);
                }
                _ => return (None, Vec::new()),
            }
        };
        (
            Some((
                symbol,
                self.substitute(self.symbols[symbol].typ, &substitutions),
            )),
            Vec::new(),
        )
    }
}

fn add_children(level: &mut BTreeMap<TypeId, u8>, children: Vec<TypeId>, paths: u8) {
    for child in children {
        let count = level.entry(child).or_default();
        *count = (*count + paths).min(2);
    }
}
