//! Member identity and inheritance queries over immutable declaration facts.

use std::collections::HashMap;

use super::super::scope::Field;
use super::{Evidence, Fact, Kind, ScopeId, Shape};

impl<'ast> Evidence<'ast, '_> {
    pub(super) fn member(&mut self, receiver: Shape<'ast>, name: &'ast str) -> (Fact, Shape<'ast>) {
        let fallback = (Fact::new(Kind::Property), Shape::Unknown);
        match receiver {
            Shape::Module("collections") if name == "abc" => {
                (Fact::new(Kind::Namespace), Shape::Module("collections.abc"))
            }
            Shape::Module(module) => {
                let Some(fact) = super::declarations::lookup(module, name) else {
                    return fallback;
                };
                (Fact::new(fact.kind), self.library(module, name))
            }
            Shape::Class(class) | Shape::Instance(class) => {
                let key = (class, name);
                if let Some(&result) = self.member_cache.get(&key) {
                    return result;
                }
                if !self.active_members.insert(key) {
                    self.cycle_epoch += 1;
                    return fallback;
                }
                let cycle_epoch = self.cycle_epoch;
                let result = self.class_member(class, name);
                self.active_members.remove(&key);
                // A cycle can hide evidence only in the current query context.
                // Such partial results must not become shared declaration facts.
                if self.cycle_epoch == cycle_epoch {
                    self.member_cache.insert(key, result);
                }
                result
            }
            Shape::LibraryInstance(owner) | Shape::LibraryClass(owner)
                if library_method(owner, name) =>
            {
                (Fact::new(Kind::Method), Shape::Callable(Kind::Method))
            }
            _ => fallback,
        }
    }

    fn class_member(&mut self, class: ScopeId, name: &'ast str) -> (Fact, Shape<'ast>) {
        let fallback = (Fact::new(Kind::Property), Shape::Unknown);
        if let Some(result) = self.direct_class_member(class, name) {
            return result;
        }
        let Some(order) = self.class_order(class) else {
            return fallback;
        };
        let mut cursor = self.class_orders.cursor(order);
        while let Some(owner) = self.class_orders.next(&mut cursor) {
            if owner != class
                && let Some(result) = self.direct_class_member(owner, name)
            {
                return result;
            }
        }
        fallback
    }

    fn direct_class_member(
        &mut self,
        class: ScopeId,
        name: &'ast str,
    ) -> Option<(Fact, Shape<'ast>)> {
        if self.bindings.properties.contains(&(class, name))
            || self.bindings.opaque_members.contains(&(class, name))
        {
            return Some((Fact::new(Kind::Property), Shape::Unknown));
        }
        if let Some(&id) = self.bindings.scopes[class]
            .bindings
            .get(name)
            .and_then(|ids| ids.last())
        {
            let fact = self.fact(id).unwrap_or(Fact::new(Kind::Property));
            let shape = self.binding(id);
            let kind = if matches!(fact.kind, Kind::Method | Kind::Function | Kind::Class) {
                fact.kind
            } else if self.enum_class(class) {
                Kind::EnumMember
            } else {
                Kind::Property
            };
            // Presence, including an unknown value, stops ancestor lookup.
            return Some((Fact::new(kind), shape));
        }
        let &(scope, field, order) = self.bindings.fields.get(&(class, name))?;
        Some(match field {
            Field::Annotation(expr) => (
                Fact::new(Kind::Property),
                self.annotation(expr, scope, order),
            ),
            Field::Assignment(expr) => {
                let shape = self.expr(expr, scope, order);
                (Self::field_fact(expr, shape), shape)
            }
        })
    }

    fn class_order(&mut self, class: ScopeId) -> Option<usize> {
        if let Some(order) = self.class_orders.get(class) {
            return Some(order);
        }
        if !self.active_class_orders.insert(class) {
            self.cycle_epoch += 1;
            return None;
        }
        let cycle_epoch = self.cycle_epoch;
        let mut graph = HashMap::new();
        let mut pending = vec![class];
        while let Some(current) = pending.pop() {
            if graph.contains_key(&current) || self.class_orders.get(current).is_some() {
                continue;
            }
            let mut parents = Vec::new();
            if let Some(bases) = self.bindings.bases.get(&current) {
                for &base in &bases.expressions {
                    if let Shape::Class(parent) = self.expr(base, bases.scope, bases.order) {
                        parents.push(parent);
                    }
                }
            }
            pending.extend(parents.iter().copied());
            graph.insert(current, parents);
        }
        self.active_class_orders.remove(&class);
        if self.cycle_epoch != cycle_epoch {
            return None;
        }
        self.class_orders.resolve(class, &graph)
    }

    fn enum_class(&mut self, class: ScopeId) -> bool {
        self.bindings.bases.get(&class).is_some_and(|bases| {
            bases.expressions.iter().any(|base| {
                matches!(
                    self.expr(base, bases.scope, bases.order),
                    Shape::LibraryClass("Enum" | "IntEnum" | "StrEnum" | "Flag" | "IntFlag")
                )
            })
        })
    }
}

fn library_method(owner: &str, name: &str) -> bool {
    match owner {
        "object" => matches!(name, "__setattr__" | "__getattribute__" | "__delattr__"),
        "str" => matches!(
            name,
            "capitalize"
                | "casefold"
                | "center"
                | "count"
                | "encode"
                | "endswith"
                | "expandtabs"
                | "find"
                | "format"
                | "format_map"
                | "index"
                | "isalnum"
                | "isalpha"
                | "isascii"
                | "isdecimal"
                | "isdigit"
                | "isidentifier"
                | "islower"
                | "isnumeric"
                | "isprintable"
                | "isspace"
                | "istitle"
                | "isupper"
                | "join"
                | "ljust"
                | "lower"
                | "lstrip"
                | "maketrans"
                | "partition"
                | "removeprefix"
                | "removesuffix"
                | "replace"
                | "rfind"
                | "rindex"
                | "rjust"
                | "rpartition"
                | "rsplit"
                | "rstrip"
                | "split"
                | "splitlines"
                | "startswith"
                | "strip"
                | "swapcase"
                | "title"
                | "translate"
                | "upper"
                | "zfill"
        ),
        "set" | "frozenset"
            if matches!(
                name,
                "__contains__"
                    | "copy"
                    | "difference"
                    | "intersection"
                    | "isdisjoint"
                    | "issubset"
                    | "issuperset"
                    | "symmetric_difference"
                    | "union"
            ) =>
        {
            true
        }
        "set" => matches!(
            name,
            "add"
                | "clear"
                | "difference_update"
                | "discard"
                | "intersection_update"
                | "pop"
                | "remove"
                | "symmetric_difference_update"
                | "update"
        ),
        "list" => matches!(
            name,
            "append"
                | "extend"
                | "insert"
                | "remove"
                | "pop"
                | "clear"
                | "index"
                | "count"
                | "sort"
                | "reverse"
                | "copy"
        ),
        "dict" => matches!(
            name,
            "get"
                | "items"
                | "keys"
                | "values"
                | "pop"
                | "popitem"
                | "clear"
                | "copy"
                | "setdefault"
                | "update"
        ),
        "deque" => matches!(
            name,
            "append"
                | "appendleft"
                | "pop"
                | "popleft"
                | "extend"
                | "extendleft"
                | "clear"
                | "rotate"
                | "remove"
                | "count"
                | "index"
                | "insert"
                | "reverse"
                | "copy"
        ),
        "Condition" => matches!(
            name,
            "wait" | "wait_for" | "notify" | "notify_all" | "acquire" | "release" | "locked"
        ),
        "Lock" | "RLock" | "Semaphore" | "BoundedSemaphore" => {
            matches!(name, "acquire" | "release" | "locked")
        }
        "TextIO" => matches!(
            name,
            "read"
                | "readline"
                | "readlines"
                | "write"
                | "writelines"
                | "close"
                | "flush"
                | "seek"
                | "tell"
                | "fileno"
        ),
        _ => false,
    }
}
