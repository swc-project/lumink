//! Small monotone facts used only for highlighting callable values and members.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

pub(super) type ValueId = usize;
type TableId = usize;

/// Runtime string and numeric keys occupy different Lua table entries.
#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum FieldKey {
    String(Vec<u8>),
    Number(String),
}

impl From<String> for FieldKey {
    fn from(value: String) -> Self {
        Self::String(value.into_bytes())
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Index {
    String,
    Number,
    Any,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum TableSlot {
    Field(usize, Index),
    Items,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Evidence {
    Table(TableId),
    Index(Index, ValueId),
    Function(ValueId),
    // An object with a call operator retains its variable or class role.
    Callable(ValueId),
}

#[derive(Clone, Copy)]
enum Use {
    Read(TableSlot, ValueId),
    Write(TableSlot, ValueId),
    Call(usize, ValueId),
    ClassCast(ValueId),
}

// Most values have zero or one fact and one consumer. Keep that first
// entry inline and retain ordered-set bounds for heavily shared values.
struct SparseSet<T> {
    first: Option<T>,
    others: BTreeSet<T>,
}

impl<T> Default for SparseSet<T> {
    fn default() -> Self {
        Self {
            first: None,
            others: BTreeSet::new(),
        }
    }
}

impl<T: Ord> SparseSet<T> {
    fn insert(&mut self, value: T) -> bool {
        match &self.first {
            None => {
                self.first = Some(value);
                true
            }
            Some(first) => first != &value && self.others.insert(value),
        }
    }

    fn iter(&self) -> impl Iterator<Item = &T> {
        self.first.iter().chain(&self.others)
    }
}

#[derive(Default)]
struct Value {
    evidence: SparseSet<Evidence>,
    users: SparseSet<ValueId>,
    uses: Vec<Use>,
}

struct AdditionalResults {
    fixed: Box<[ValueId]>,
    variadic: Option<ValueId>,
}

#[derive(Default)]
pub(super) struct Values {
    values: Vec<Value>,
    tables: Vec<BTreeMap<TableSlot, ValueId>>,
    strings: HashMap<Vec<u8>, usize>,
    numbers: BTreeMap<String, usize>,
    additional: BTreeMap<ValueId, AdditionalResults>,
    libraries: Vec<(ValueId, &'static str, ValueId)>,
    pending: VecDeque<(ValueId, Evidence)>,
}

impl Values {
    pub fn unknown(&mut self) -> ValueId {
        let id = self.values.len();
        self.values.push(Value::default());
        id
    }

    pub fn table(&mut self) -> ValueId {
        let id = self.unknown();
        let table = self.tables.len();
        self.tables.push(BTreeMap::new());
        self.add(id, Evidence::Table(table));
        id
    }

    pub fn function(&mut self, returns: ValueId) -> ValueId {
        let id = self.unknown();
        self.add(id, Evidence::Function(returns));
        id
    }

    pub fn callable(&mut self, object: ValueId, result: ValueId) {
        self.add(object, Evidence::Callable(result));
    }

    pub fn cast_class(&mut self, source: ValueId, object: ValueId) {
        self.values[source].uses.push(Use::ClassCast(object));
    }

    // Each signature owns its result node. A shared named first type must
    // not join the remaining results of unrelated functions.
    pub fn results(&mut self, first: ValueId, types: &[ValueId], variadic: bool) {
        if let Some((&ty, rest)) = types.split_first() {
            self.copy(ty, first);
            if !rest.is_empty() || variadic {
                self.additional.insert(
                    first,
                    AdditionalResults {
                        fixed: rest.into(),
                        variadic: variadic.then(|| types[types.len() - 1]),
                    },
                );
            }
        }
    }

    // The collector never queries evidence before solve. At this point
    // every fact is still in the queue, so only record the dependency.
    pub fn copy(&mut self, source: ValueId, target: ValueId) {
        if source != target {
            self.values[source].users.insert(target);
        }
    }

    // Reading a member or calling a function can discover a new edge
    // *during* propagation, after some source facts left the queue.
    fn link(&mut self, source: ValueId, target: ValueId) {
        if source == target || !self.values[source].users.insert(target) {
            return;
        }
        let (source_value, target_value) = if source < target {
            let (before, after) = self.values.split_at_mut(target);
            (&before[source], &mut after[0])
        } else {
            let (before, after) = self.values.split_at_mut(source);
            (&after[0], &mut before[target])
        };
        for &fact in source_value.evidence.iter() {
            target_value.add(target, fact, &mut self.pending);
        }
    }

    pub fn read(&mut self, base: ValueId, key: FieldKey) -> ValueId {
        let member = self.key(key);
        self.read_member(base, member)
    }

    pub fn read_items(&mut self, base: ValueId) -> ValueId {
        self.read_member(base, TableSlot::Items)
    }

    fn read_member(&mut self, base: ValueId, key: TableSlot) -> ValueId {
        let target = self.unknown();
        self.values[base].uses.push(Use::Read(key, target));
        target
    }

    pub fn write(&mut self, base: ValueId, key: FieldKey, value: ValueId) {
        let member = self.key(key);
        self.write_member(base, member, value);
    }

    pub fn write_items(&mut self, base: ValueId, value: ValueId) {
        self.write_member(base, TableSlot::Items, value);
    }

    pub fn write_index(&mut self, base: ValueId, key: Index, value: ValueId) {
        // Propagate the index signature only to aliases of this table.
        self.add(base, Evidence::Index(key, value));
        self.write_items(base, value);
    }

    fn write_member(&mut self, base: ValueId, key: TableSlot, value: ValueId) {
        self.values[base].uses.push(Use::Write(key, value));
    }

    fn key(&mut self, key: FieldKey) -> TableSlot {
        let next = self.strings.len() + self.numbers.len();
        match key {
            FieldKey::String(text) => {
                TableSlot::Field(*self.strings.entry(text).or_insert(next), Index::String)
            }
            FieldKey::Number(number) => {
                TableSlot::Field(*self.numbers.entry(number).or_insert(next), Index::Number)
            }
        }
    }

    // Keep iteration over a library table observable even when no named
    // fields are read. Named reads and writes intern all their keys before
    // solving, so only those fields need an individual value.
    pub fn library(&mut self, names: &'static str, function: ValueId) -> ValueId {
        let table = self.table();
        self.write_items(table, function);
        self.libraries.push((table, names, function));
        table
    }

    pub fn call(&mut self, base: ValueId, index: usize) -> ValueId {
        let target = self.unknown();
        self.values[base].uses.push(Use::Call(index, target));
        target
    }

    pub fn is_function(&self, value: ValueId) -> bool {
        self.values[value]
            .evidence
            .iter()
            .any(|fact| matches!(fact, Evidence::Function(_)))
    }

    fn add(&mut self, value: ValueId, fact: Evidence) {
        self.values[value].add(value, fact, &mut self.pending);
    }

    fn member(&mut self, table: TableId, key: TableSlot) -> ValueId {
        if let Some(&id) = self.tables[table].get(&key) {
            return id;
        }
        let id = self.unknown();
        self.tables[table].insert(key, id);
        id
    }

    // All static edges are registered. Replay each fact once per value
    // and use link for dependencies discovered as the graph is solved.
    pub fn solve(&mut self) {
        for (table, names, function) in std::mem::take(&mut self.libraries) {
            for name in names.split_ascii_whitespace() {
                if let Some(&index) = self.strings.get(name.as_bytes()) {
                    self.write_member(table, TableSlot::Field(index, Index::String), function);
                }
            }
        }
        while let Some((value, fact)) = self.pending.pop_front() {
            // Propagation mutates other nodes' facts, never this node's users.
            // Split the arena so neither an adjacency set nor its names need copying.
            let (before, after) = self.values.split_at_mut(value);
            let (current, after) = after.split_first_mut().expect("queued value exists");
            for &user in current.users.iter() {
                let target = if user < value {
                    &mut before[user]
                } else {
                    &mut after[user - value - 1]
                };
                target.add(user, fact, &mut self.pending);
            }
            for index in 0..self.values[value].uses.len() {
                match (fact, self.values[value].uses[index]) {
                    // An added call signature preserves the declared class.
                    (Evidence::Function(result), Use::ClassCast(target)) => {
                        self.callable(target, result)
                    }
                    (_, Use::ClassCast(target)) => self.add(target, fact),
                    (Evidence::Table(table), Use::Read(key, target)) => {
                        let member = self.member(table, key);
                        self.link(member, target);
                    }
                    (Evidence::Index(kind, value), Use::Read(TableSlot::Field(_, key), target))
                        if kind == Index::Any || kind == key =>
                    {
                        self.link(value, target)
                    }
                    (Evidence::Table(table), Use::Write(key, source)) => {
                        let member = self.member(table, key);
                        self.link(source, member);
                        if key != TableSlot::Items {
                            let items = self.member(table, TableSlot::Items);
                            self.link(source, items);
                        }
                    }
                    (
                        Evidence::Function(first) | Evidence::Callable(first),
                        Use::Call(index, target),
                    ) => {
                        if index == 0 {
                            self.link(first, target);
                        } else if let Some(result) = self
                            .additional
                            .get(&first)
                            .and_then(|r| r.fixed.get(index - 1).copied().or(r.variadic))
                        {
                            self.link(result, target);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

impl Value {
    fn add(&mut self, id: ValueId, fact: Evidence, pending: &mut VecDeque<(ValueId, Evidence)>) {
        if self.evidence.insert(fact) {
            pending.push_back((id, fact));
        }
    }
}
