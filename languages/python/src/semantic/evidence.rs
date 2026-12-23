//! Track declarations and members within the file. Leave questions that
//! require overload selection or generic inference unresolved.

use std::collections::{HashMap, HashSet};

mod inheritance;
mod members;

use inheritance::ClassOrders;

use ruff_python_ast::Expr;

use super::scope::{BindingId, Bindings, ScopeId, Value};
use super::{Fact, Kind, declarations};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Shape<'ast> {
    Unknown,
    Class(ScopeId),
    Instance(ScopeId),
    Module(&'ast str),
    LibraryClass(&'ast str),
    LibraryInstance(&'ast str),
    LibraryFunction(&'ast str),
    Callable(Kind),
    Alias,
    TypeParameter,
}

pub(super) struct Evidence<'ast, 'bindings> {
    bindings: &'bindings Bindings<'ast>,
    shape_cache: Vec<Option<Shape<'ast>>>,
    fact_cache: Vec<Option<Option<Fact>>>,
    active_bindings: HashSet<BindingId>,
    active_members: HashSet<(ScopeId, &'ast str)>,
    member_cache: HashMap<(ScopeId, &'ast str), (Fact, Shape<'ast>)>,
    class_orders: ClassOrders,
    active_class_orders: HashSet<ScopeId>,
    cycle_epoch: u64,
}

impl<'ast, 'bindings> Evidence<'ast, 'bindings> {
    pub(super) fn new(bindings: &'bindings Bindings<'ast>) -> Self {
        Self {
            bindings,
            shape_cache: vec![None; bindings.bindings.len()],
            fact_cache: vec![None; bindings.bindings.len()],
            active_bindings: HashSet::new(),
            active_members: HashSet::new(),
            member_cache: HashMap::new(),
            class_orders: ClassOrders::default(),
            active_class_orders: HashSet::new(),
            cycle_epoch: 0,
        }
    }

    pub(super) fn fact(&mut self, id: BindingId) -> Option<Fact> {
        let cycle_epoch = self.cycle_epoch;
        let mut cursor = id;
        let mut forwarding = Vec::new();
        let result = loop {
            if let Some(fact) = self.fact_cache[cursor] {
                break fact;
            }
            if let Value::Forward(next) = self.bindings.bindings[cursor].value {
                forwarding.push(cursor);
                cursor = next;
            } else {
                let fact = self.classify(cursor);
                if self.cycle_epoch == cycle_epoch {
                    self.fact_cache[cursor] = Some(fact);
                }
                break fact;
            }
        };
        if self.cycle_epoch == cycle_epoch {
            for id in forwarding {
                self.fact_cache[id] = Some(result);
            }
        }
        result
    }

    fn classify(&mut self, id: BindingId) -> Option<Fact> {
        let basic = self.bindings.basic_fact(id)?;
        if let Value::Phi(index) = self.bindings.bindings[id].value {
            let ids = &self.bindings.phis[index];
            if basic.kind != Kind::Variable || basic.modifiers & super::READONLY != 0 {
                return ids.first().and_then(|&id| self.fact(id));
            }
            let mut result = None;
            for &id in ids {
                let Some(fact) = self.fact(id) else { continue };
                match result {
                    None => result = Some(fact),
                    Some(previous) if previous.kind == fact.kind => {
                        result = Some(Fact {
                            kind: fact.kind,
                            modifiers: previous.modifiers & fact.modifiers,
                        })
                    }
                    Some(_) => return Some(Fact::new(Kind::Variable)),
                }
            }
            return result;
        }
        if matches!(
            self.bindings.bindings[id].value,
            Value::Expression { .. } | Value::Annotated { .. }
        ) && basic.kind == Kind::Variable
        {
            let shape = self.binding(id);
            if basic.modifiers & super::READONLY != 0 && shape != Shape::TypeParameter {
                return Some(basic);
            }
            let kind = match shape {
                Shape::Class(_) | Shape::LibraryClass(_) => Kind::Class,
                Shape::Module(_) => Kind::Namespace,
                Shape::Callable(kind) => kind,
                Shape::LibraryFunction(_) => Kind::Function,
                Shape::Alias => Kind::Interface,
                Shape::TypeParameter => Kind::TypeParameter,
                _ => return Some(basic),
            };
            return Some(Fact::new(kind));
        }
        Some(basic)
    }

    fn binding(&mut self, id: BindingId) -> Shape<'ast> {
        if let Some(shape) = self.shape_cache[id] {
            return shape;
        }
        if !self.active_bindings.insert(id) {
            self.cycle_epoch += 1;
            return Shape::Unknown;
        }
        let cycle_epoch = self.cycle_epoch;
        let binding = &self.bindings.bindings[id];
        let shape = match binding.value {
            Value::Class(class) => Shape::Class(class),
            Value::Expression {
                expr, scope, order, ..
            } => self.expr(expr, scope, order),
            Value::Annotated {
                annotation, scope, ..
            } => {
                let annotation = if let Expr::Subscript(subscript) = annotation {
                    subscript.value.as_ref()
                } else {
                    annotation
                };
                let shape = self.expr(annotation, scope, binding.order);
                if shape == Shape::LibraryClass("Callable") {
                    Shape::Callable(Kind::Function)
                } else {
                    self.instance(shape)
                }
            }
            Value::Receiver {
                class,
                class_method,
                ..
            } => {
                if class_method {
                    Shape::Class(class)
                } else {
                    Shape::Instance(class)
                }
            }
            Value::Variadic { mapping, .. } => {
                Shape::LibraryInstance(if mapping { "dict" } else { "tuple" })
            }
            Value::Module(module) => Shape::Module(module.split('.').next().unwrap_or(module)),
            Value::Import { module, member, .. } => self.library(module, member),
            Value::Fixed(fact) => match fact.kind {
                Kind::Function | Kind::Method => Shape::Callable(fact.kind),
                _ => Shape::Unknown,
            },
            Value::Unknown | Value::Absent => Shape::Unknown,
            Value::Forward(id) => self.binding(id),
            Value::Phi(index) => {
                let mut result = None;
                for &id in &self.bindings.phis[index] {
                    let shape = self.binding(id);
                    match result {
                        None => result = Some(shape),
                        Some(previous) if previous == shape => {}
                        Some(_) => {
                            result = Some(Shape::Unknown);
                            break;
                        }
                    }
                }
                result.unwrap_or(Shape::Unknown)
            }
        };
        self.active_bindings.remove(&id);
        if self.cycle_epoch == cycle_epoch {
            self.shape_cache[id] = Some(shape);
        }
        shape
    }

    fn instance(&self, shape: Shape<'ast>) -> Shape<'ast> {
        match shape {
            Shape::Class(id) => Shape::Instance(id),
            Shape::LibraryClass(name) => Shape::LibraryInstance(name),
            other => other,
        }
    }

    fn library(&self, module: &str, name: &'ast str) -> Shape<'ast> {
        let Some(fact) = declarations::lookup(module, name) else {
            return Shape::Unknown;
        };
        match fact.kind {
            Kind::Class => Shape::LibraryClass(name),
            Kind::Function => Shape::LibraryFunction(name),
            _ => Shape::Unknown,
        }
    }

    fn expr(&mut self, mut expr: &'ast Expr, scope: ScopeId, order: usize) -> Shape<'ast> {
        // Source projection depth is not a declaration cycle. Peel the path
        // into a work stack so repeated members retain their receiver identity.
        // Binding and member queries keep their separate active-key checks.
        enum Projection<'ast> {
            Member(&'ast str),
            Call,
            Subscript,
        }
        let mut path = Vec::new();
        let mut shape = loop {
            match expr {
                Expr::Attribute(attr) => {
                    path.push(Projection::Member(attr.attr.as_str()));
                    expr = &attr.value;
                }
                Expr::Call(call) => {
                    path.push(Projection::Call);
                    expr = &call.func;
                }
                Expr::Subscript(subscript) => {
                    path.push(Projection::Subscript);
                    expr = &subscript.value;
                }
                Expr::Name(name) => {
                    break match self.bindings.lookup(scope, name.id.as_str(), order) {
                        Some(id) => self.binding(id),
                        None => self.library("builtins", name.id.as_str()),
                    };
                }
                Expr::Lambda(_) => break Shape::Callable(Kind::Function),
                Expr::List(_) | Expr::ListComp(_) => break Shape::LibraryInstance("list"),
                Expr::Tuple(_) => break Shape::LibraryInstance("tuple"),
                Expr::Dict(_) | Expr::DictComp(_) => break Shape::LibraryInstance("dict"),
                Expr::Set(_) | Expr::SetComp(_) => break Shape::LibraryInstance("set"),
                Expr::StringLiteral(_) | Expr::FString(_) => break Shape::LibraryInstance("str"),
                Expr::BytesLiteral(_) => break Shape::LibraryInstance("bytes"),
                _ => break Shape::Unknown,
            }
        };
        for projection in path.into_iter().rev() {
            shape = match projection {
                Projection::Member(name) => self.member(shape, name).1,
                Projection::Call => match shape {
                    Shape::LibraryFunction("open") => Shape::LibraryInstance("TextIO"),
                    Shape::LibraryClass("TypeVar" | "ParamSpec" | "TypeVarTuple") => {
                        Shape::TypeParameter
                    }
                    Shape::Class(_) | Shape::LibraryClass(_) => self.instance(shape),
                    _ => Shape::Unknown,
                },
                Projection::Subscript => match shape {
                    Shape::Class(_) | Shape::LibraryClass(_) => Shape::Alias,
                    _ => Shape::Unknown,
                },
            };
        }
        shape
    }

    pub(super) fn attribute(&mut self, expr: &'ast Expr, scope: ScopeId, order: usize) -> Fact {
        let Expr::Attribute(attr) = expr else {
            return Fact::new(Kind::Property);
        };
        let receiver = self.expr(&attr.value, scope, order);
        self.member(receiver, attr.attr.as_str()).0
    }
}
