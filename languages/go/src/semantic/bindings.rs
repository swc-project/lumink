//! File-local name slots and the stack of declarations visible during replay.

use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::ops::Range;

use super::SymbolId;

// A one-byte UTF-8 name is ASCII. Give these common short names their own
// slots so that a use of i or x doesn't need a string hash.
const ASCII_SLOTS: usize = 128;

struct Binding {
    slot: usize,
    symbol: SymbolId,
    outer: Option<NonZeroUsize>,
}

pub(super) struct Bindings<'a> {
    names: HashMap<&'a str, usize>,
    // One-based indices into the active stack. A slot stays assigned to
    // its spelling even when no declaration is currently visible.
    visible: Vec<Option<NonZeroUsize>>,
    active: Vec<Binding>,
    starts: Vec<usize>,
    parameters: Vec<(usize, SymbolId)>,
}

impl<'a> Bindings<'a> {
    pub(super) fn new(capacity: usize) -> Self {
        let mut visible = Vec::with_capacity(ASCII_SLOTS + capacity);
        visible.resize(ASCII_SLOTS, None);
        Self {
            names: HashMap::with_capacity(capacity),
            visible,
            active: Vec::with_capacity(capacity),
            starts: Vec::new(),
            parameters: Vec::new(),
        }
    }

    /// Return whether this declaration hides a visible name.
    pub(super) fn bind(&mut self, name: &'a str, symbol: SymbolId) -> bool {
        let slot = match name.as_bytes() {
            b"_" => return false,
            &[byte] => byte as usize,
            _ => *self.names.entry(name).or_insert_with(|| {
                let slot = self.visible.len();
                self.visible.push(None);
                slot
            }),
        };
        self.push(slot, symbol)
    }

    fn push(&mut self, slot: usize, symbol: SymbolId) -> bool {
        let outer = self.visible[slot];
        // A duplicate declaration while editing replaces the current entry.
        // Keep the chain to at most one binding per scope.
        if let Some(index) = outer
            && self.starts.last().is_some_and(|&start| index.get() > start)
        {
            self.active[index.get() - 1].symbol = symbol;
            return true;
        }
        self.active.push(Binding {
            slot,
            symbol,
            outer,
        });
        self.visible[slot] = NonZeroUsize::new(self.active.len());
        outer.is_some()
    }

    fn index(&self, name: &str) -> Option<usize> {
        let slot = match name.as_bytes() {
            &[byte] => byte as usize,
            _ => *self.names.get(name)?,
        };
        Some(self.visible[slot]?.get() - 1)
    }

    pub(super) fn lookup(&self, name: &str) -> Option<SymbolId> {
        self.index(name).map(|i| self.active[i].symbol)
    }

    /// A short declaration can reuse a name only in its own block.
    pub(super) fn current(&self, name: &str) -> Option<SymbolId> {
        let index = self.index(name)?;
        (index >= *self.starts.last()?).then(|| self.active[index].symbol)
    }

    /// Documentation links select package declarations or imports explicitly.
    pub(super) fn in_scope(&self, name: &str, scope: usize) -> Option<SymbolId> {
        let mut index = self.index(name)?;
        if let Some(&end) = self.starts.get(scope + 1) {
            while index >= end {
                index = self.active[index].outer?.get() - 1;
            }
        }
        (index >= self.starts[scope]).then(|| self.active[index].symbol)
    }

    pub(super) fn enter(&mut self) {
        self.starts.push(self.active.len());
    }

    pub(super) fn leave(&mut self) {
        let start = self.starts.pop().expect("a matching scope was entered");
        for binding in self.active.drain(start..) {
            self.visible[binding.slot] = binding.outer;
        }
    }

    /// Keep signature bindings together until the body pass. The enclosing
    /// scope when a binding is restored determines what it shadows.
    pub(super) fn save_signature(&mut self) -> Range<usize> {
        let start = self.parameters.len();
        let scope = *self.starts.last().expect("signature scope");
        self.parameters
            .extend(self.active[scope..].iter().map(|b| (b.slot, b.symbol)));
        self.leave();
        start..self.parameters.len()
    }

    pub(super) fn enter_body(&mut self, parameters: Range<usize>) {
        self.enter();
        for i in parameters {
            let (slot, symbol) = self.parameters[i];
            self.push(slot, symbol);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Bindings;

    #[test]
    fn shadowed_names_survive_growth_and_repeated_declarations() {
        let names: Vec<_> = (0..512).map(|i| format!("值{i}")).collect();
        let mut bindings = Bindings::new(0);
        bindings.enter();
        bindings.bind("x", 1);
        bindings.bind("值", 2);
        bindings.enter();
        assert_eq!(bindings.current("x"), None);
        assert!(!bindings.bind("_", 3));
        assert!(bindings.bind("x", 4));
        assert!(bindings.bind("值", 5));
        for (i, name) in names.iter().enumerate() {
            assert!(!bindings.bind(name, i + 6));
        }
        assert!(bindings.bind("值", 6));
        assert_eq!(bindings.lookup("_"), None);
        assert_eq!(bindings.in_scope("值", 0), Some(2));
        assert_eq!(bindings.current("值"), Some(6));
        bindings.leave();
        assert_eq!(bindings.lookup("x"), Some(1));
        assert_eq!(bindings.lookup("值"), Some(2));
        assert!(names.iter().all(|name| bindings.lookup(name).is_none()));
    }
}
