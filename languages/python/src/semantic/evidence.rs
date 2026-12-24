//! Track declarations and members within the file. Leave questions that
//! require overload selection or generic inference unresolved.

use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;

mod inheritance;
mod members;

use inheritance::ClassOrders;

use ruff_python_ast::{Expr, ExprAttribute};

use super::scope::{BindingId, Bindings, ScopeId, Value};
use super::{Fact, Kind, declarations};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Shape<'ast> {
    Unknown,
    Class(ScopeId),
    Instance(ScopeId),
    DynamicClass,
    Module(&'ast str),
    LibraryClass(&'ast str),
    LibraryInstance(&'ast str),
    LibraryFunction(&'ast str),
    Callable(Kind),
    Alias,
    TypeParameter,
}

enum Projection<'ast> {
    Binding(BindingId),
    Member(&'ast str),
    Call(&'ast ruff_python_ast::Arguments),
    Subscript,
}

#[derive(Clone, Copy)]
enum CachedShape<'ast> {
    Vacant,
    Active,
    Ready(Shape<'ast>),
}

pub(super) struct Evidence<'ast, 'bindings> {
    bindings: &'bindings Bindings<'ast>,
    shape_cache: Vec<CachedShape<'ast>>,
    fact_cache: Vec<Option<Option<Fact>>>,
    projections: Vec<Projection<'ast>>,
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
            shape_cache: vec![CachedShape::Vacant; bindings.bindings.len()],
            fact_cache: vec![None; bindings.bindings.len()],
            projections: Vec::new(),
            active_members: HashSet::new(),
            member_cache: HashMap::new(),
            class_orders: ClassOrders::default(),
            active_class_orders: HashSet::new(),
            cycle_epoch: 0,
        }
    }

    pub(super) fn fact(&mut self, id: BindingId) -> Option<Fact> {
        let id = self.bindings.original(id);
        if let Some(fact) = self.fact_cache[id] {
            return fact;
        }
        let cycle_epoch = self.cycle_epoch;
        let result = self.classify(id);
        if self.cycle_epoch == cycle_epoch {
            self.fact_cache[id] = Some(result);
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
            Value::Expression { .. } | Value::Annotated { .. } | Value::Narrowed { .. }
        ) && basic.kind == Kind::Variable
        {
            let shape = self.binding(id);
            if basic.modifiers & super::READONLY != 0 && shape != Shape::TypeParameter {
                return Some(basic);
            }
            let kind = match shape {
                Shape::Class(_) | Shape::LibraryClass(_) | Shape::LibraryInstance("type") => {
                    Kind::Class
                }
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
        self.resolve(self.projections.len(), ControlFlow::Continue(id))
    }

    // A flat block can rebind a name through arbitrarily many loops. Interleave
    // binding completions with expression projections on the same work stack.
    fn resolve(
        &mut self,
        mark: usize,
        mut next: ControlFlow<Shape<'ast>, BindingId>,
    ) -> Shape<'ast> {
        let cycle_epoch = self.cycle_epoch;
        let shape = loop {
            let id = match next {
                ControlFlow::Continue(id) => id,
                ControlFlow::Break(shape) => break shape,
            };
            match self.shape_cache[id] {
                CachedShape::Ready(shape) => break shape,
                CachedShape::Active => {
                    self.cycle_epoch += 1;
                    break Shape::Unknown;
                }
                CachedShape::Vacant => self.shape_cache[id] = CachedShape::Active,
            }
            self.projections.push(Projection::Binding(id));
            next = self.binding_step(id);
        };
        self.project(shape, mark, cycle_epoch)
    }

    fn finish_binding(
        &mut self,
        id: BindingId,
        shape: Shape<'ast>,
        cycle_epoch: u64,
    ) -> Shape<'ast> {
        let shape = match self.bindings.value(id) {
            Value::Element { .. } => Self::element(shape),
            Value::Narrowed { class, scope, .. }
                if matches!(
                    shape,
                    Shape::Unknown | Shape::LibraryInstance("object" | "Any")
                ) =>
            {
                let order = self.bindings.bindings[id].order;
                match self.expr(class, scope, order) {
                    ty @ (Shape::Class(_) | Shape::LibraryClass(_)) => self.instance(ty),
                    _ => shape,
                }
            }
            _ => shape,
        };
        self.shape_cache[id] = if self.cycle_epoch == cycle_epoch {
            CachedShape::Ready(shape)
        } else {
            CachedShape::Vacant
        };
        shape
    }

    fn binding_step(&mut self, id: BindingId) -> ControlFlow<Shape<'ast>, BindingId> {
        let binding = &self.bindings.bindings[id];
        let shape = match binding.value {
            Value::Class(class) => Shape::Class(class),
            Value::Forward(next) | Value::Narrowed { prior: next, .. } => {
                return ControlFlow::Continue(next);
            }
            Value::Expression {
                expr, scope, order, ..
            }
            | Value::Element {
                iter: expr,
                scope,
                order,
            } => {
                return self.expr_base(expr, scope, order);
            }
            Value::Annotated {
                annotation, scope, ..
            } => self.annotation(annotation, scope, binding.order),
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
            Value::LambdaParameter | Value::Unknown | Value::Absent => Shape::Unknown,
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
        ControlFlow::Break(shape)
    }

    fn element(iter: Shape<'ast>) -> Shape<'ast> {
        match iter {
            Shape::LibraryInstance("str") => Shape::LibraryInstance("str"),
            Shape::LibraryInstance("bytes" | "bytearray" | "range") => {
                Shape::LibraryInstance("int")
            }
            _ => Shape::Unknown,
        }
    }

    fn annotation(&mut self, annotation: &'ast Expr, scope: ScopeId, order: usize) -> Shape<'ast> {
        let annotation = match annotation {
            Expr::Subscript(subscript) => &subscript.value,
            _ => annotation,
        };
        let shape = self.expr(annotation, scope, order);
        if shape == Shape::LibraryClass("Callable") {
            Shape::Callable(Kind::Function)
        } else {
            self.instance(shape)
        }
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

    fn expr(&mut self, expr: &'ast Expr, scope: ScopeId, order: usize) -> Shape<'ast> {
        let mark = self.projections.len();
        let base = self.expr_base(expr, scope, order);
        self.resolve(mark, base)
    }

    fn expr_base(
        &mut self,
        mut expr: &'ast Expr,
        scope: ScopeId,
        order: usize,
    ) -> ControlFlow<Shape<'ast>, BindingId> {
        let shape = loop {
            match expr {
                Expr::Attribute(attr) => {
                    self.projections
                        .push(Projection::Member(attr.attr.as_str()));
                    expr = &attr.value;
                }
                Expr::Call(call) => {
                    self.projections.push(Projection::Call(&call.arguments));
                    expr = &call.func;
                }
                Expr::Subscript(subscript) => {
                    self.projections.push(Projection::Subscript);
                    expr = &subscript.value;
                }
                Expr::Name(name) => {
                    break match self.bindings.lookup(scope, name.id.as_str(), order) {
                        Some(id) => return ControlFlow::Continue(id),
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
        ControlFlow::Break(shape)
    }

    fn project(&mut self, mut shape: Shape<'ast>, mark: usize, cycle_epoch: u64) -> Shape<'ast> {
        while self.projections.len() > mark {
            let Some(projection) = self.projections.pop() else {
                break;
            };
            shape = match projection {
                Projection::Binding(id) => self.finish_binding(id, shape, cycle_epoch),
                Projection::Member(name) => self.member(shape, name).1,
                Projection::Call(arguments) => match shape {
                    Shape::LibraryFunction("open") => Shape::LibraryInstance("TextIO"),
                    Shape::LibraryFunction("new_class") => Shape::LibraryInstance("type"),
                    Shape::LibraryClass("type") if arguments.args.len() == 3 => Shape::DynamicClass,
                    Shape::LibraryClass("type")
                        if arguments.args.len() != 1 || !arguments.keywords.is_empty() =>
                    {
                        Shape::Unknown
                    }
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

    pub(super) fn attribute(
        &mut self,
        attr: &'ast ExprAttribute,
        assigned: Option<&'ast Expr>,
        scope: ScopeId,
        order: usize,
    ) -> Fact {
        let receiver = self.expr(&attr.value, scope, order);
        if receiver == Shape::Unknown
            && let Some(value) = assigned
        {
            return Self::field_fact(value, self.expr(value, scope, order));
        }
        self.member(receiver, attr.attr.as_str()).0
    }

    fn field_fact(value: &Expr, shape: Shape<'_>) -> Fact {
        Fact::new(match shape {
            Shape::Class(_) | Shape::LibraryClass(_) | Shape::LibraryInstance("type") => {
                Kind::Class
            }
            Shape::Callable(_) if matches!(value, Expr::Lambda(_)) => Kind::Method,
            Shape::Callable(kind) => kind,
            Shape::LibraryFunction(_) => Kind::Method,
            _ => Kind::Property,
        })
    }
}
