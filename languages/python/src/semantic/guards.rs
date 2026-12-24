//! Temporary evidence in conditional expressions and short-circuit operands.

use ruff_python_ast::{BoolOp, CmpOp, Expr, UnaryOp};

use super::Fact;
use super::scope::{BindingId, Bindings, ScopeId, ScopeKind, Value};

pub(super) struct Guard<'ast> {
    scope: ScopeId,
    name: &'ast str,
    active: BindingId,
    prior: BindingId,
}

impl<'ast> Bindings<'ast> {
    // A temporary fact must not turn a free variable into a local declaration.
    fn local_binding(&self, scope: ScopeId, name: &str) -> Option<BindingId> {
        let id = *self.scopes[scope].bindings.get(name)?.last()?;
        Some(self.original(id))
    }

    pub(super) fn guard(&mut self, scope: ScopeId, test: &'ast Expr, truth: bool) {
        let (target, annotation) = match test {
            Expr::UnaryOp(op) if op.op == UnaryOp::Not => {
                return self.guard(scope, &op.operand, !truth);
            }
            Expr::BoolOp(op) if truth == (op.op == BoolOp::And) => {
                for value in &op.values {
                    self.guard(scope, value, truth);
                }
                return;
            }
            Expr::Call(call) => {
                let Expr::Name(func) = call.func.as_ref() else {
                    return;
                };
                if !matches!(func.id.as_str(), "isinstance" | "bool")
                    || self.lookup_now(scope, &func.id).is_some()
                {
                    return;
                }
                match (func.id.as_str(), call.arguments.args.as_ref()) {
                    ("isinstance", [target, ty]) => {
                        let single = matches!(ty, Expr::Name(_) | Expr::Attribute(_));
                        (target, (truth && single).then_some(ty))
                    }
                    ("bool", [target]) => (target, None),
                    _ => return,
                }
            }
            Expr::Compare(compare)
                if matches!(
                    compare.ops.as_ref(),
                    [CmpOp::Is
                        | CmpOp::IsNot
                        | CmpOp::Eq
                        | CmpOp::NotEq
                        | CmpOp::In
                        | CmpOp::NotIn]
                ) =>
            {
                let [left, _] = compare.operands.as_ref() else {
                    return;
                };
                (left, None)
            }
            Expr::Name(_) => (test, None),
            _ => return,
        };
        if annotation.is_none() && self.scopes[scope].kind != ScopeKind::Lambda {
            return;
        }
        let Expr::Name(target) = target else { return };
        let name = target.id.as_str();
        let Some(prior) = self.local_binding(scope, name) else {
            return;
        };
        // Pyrefly leaves a bare lambda parameter unresolved until a guard
        // narrows the binding, even if its concrete type is still unknown.
        let fact = match self.value(prior) {
            Value::LambdaParameter => Fact::parameter(name),
            _ if annotation.is_some() => {
                let Some(fact) = self.basic_fact(prior) else {
                    return;
                };
                fact
            }
            _ => return,
        };
        let value = match annotation {
            Some(class) => Value::Narrowed {
                class,
                prior,
                scope,
                fact,
            },
            None => Value::Fixed(fact),
        };
        let (active, _) = self.flow_event(scope, name, value);
        self.guards.push(Guard {
            scope,
            name,
            active,
            prior,
        });
    }

    pub(super) fn restore_guards(&mut self, mark: usize) {
        while self.guards.len() > mark {
            let Some(Guard {
                scope,
                name,
                active,
                prior,
            }) = self.guards.pop()
            else {
                break;
            };
            // A real assignment in an operand supersedes the temporary fact.
            if self.local_binding(scope, name) == Some(active) {
                self.flow_event(scope, name, Value::Forward(prior));
            }
        }
    }
}
