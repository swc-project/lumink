//! Recognize environment checks by spelling, even if a local binding
//! shadows the name. Leave mixed scalar comparisons, identity checks,
//! chained comparisons, and unknown calls undecided.

use std::cmp::Ordering;

use ruff_python_ast::{BoolOp, CmpOp, Expr, Number, Stmt, StmtIf, UnaryOp};

// Derived tuple ordering depends on the order of these variants. This
// can differ from Python's runtime ordering.
#[derive(Clone, PartialEq, PartialOrd)]
enum Value<'ast> {
    Tuple(Vec<Value<'ast>>),
    Text(&'ast str),
    Int(i64),
    Bool(bool),
    Truthiness(bool),
    Version([i64; 3]),
}

impl Value<'_> {
    fn truth(&self) -> bool {
        match self {
            Self::Bool(value) | Self::Truthiness(value) => *value,
            Self::Int(value) => *value != 0,
            Self::Text(value) => !value.is_empty(),
            Self::Tuple(value) => !value.is_empty(),
            Self::Version(_) => true,
        }
    }

    fn compare(&self, other: &Self, op: CmpOp) -> Option<bool> {
        if matches!(op, CmpOp::In | CmpOp::NotIn) {
            let Self::Tuple(values) = other else {
                return None;
            };
            let contains = values
                .iter()
                .any(|other| self.compare(other, CmpOp::Eq) == Some(true));
            return Some(contains == (op == CmpOp::In));
        }
        let ordering = match (self, other) {
            (Self::Tuple(left), Self::Tuple(right)) => left.partial_cmp(right)?,
            (Self::Text(left), Self::Text(right)) => left.cmp(right),
            (Self::Int(left), Self::Int(right)) => left.cmp(right),
            (Self::Bool(left), Self::Bool(right)) => left.cmp(right),
            (Self::Version(left), Self::Version(right)) => left.cmp(right),
            (Self::Version(version), Self::Tuple(tuple)) => {
                return compare_version(version, tuple, op, false);
            }
            (Self::Tuple(tuple), Self::Version(version)) => {
                return compare_version(version, tuple, op, true);
            }
            _ => return None,
        };
        ordering_matches(ordering, op)
    }
}

fn ordering_matches(ordering: Ordering, op: CmpOp) -> Option<bool> {
    Some(match op {
        CmpOp::Eq => ordering == Ordering::Equal,
        CmpOp::NotEq => ordering != Ordering::Equal,
        CmpOp::Lt => ordering == Ordering::Less,
        CmpOp::LtE => ordering != Ordering::Greater,
        CmpOp::Gt => ordering == Ordering::Greater,
        CmpOp::GtE => ordering != Ordering::Less,
        _ => return None,
    })
}

fn compare_version(
    version: &[i64; 3],
    tuple: &[Value<'_>],
    op: CmpOp,
    reverse: bool,
) -> Option<bool> {
    let mut numbers = Vec::with_capacity(tuple.len().min(3));
    for component in tuple.iter().take(3) {
        let Value::Int(number) = component else {
            return None;
        };
        numbers.push(*number);
    }
    let ordering = if tuple.len() <= 3 {
        if numbers.is_empty() {
            return None;
        }
        // A partial version equality compares only the provided components.
        if matches!(op, CmpOp::Eq | CmpOp::NotEq) {
            let equal = version[..numbers.len()] == numbers;
            return Some(equal == (op == CmpOp::Eq));
        }
        version.as_slice().cmp(&numbers)
    } else {
        let (level, serial) = match &tuple[3..] {
            [Value::Text(level)] => (*level, None),
            [Value::Text(level), Value::Int(serial)] => (*level, Some(*serial)),
            _ => return None,
        };
        version
            .as_slice()
            .cmp(&numbers)
            .then_with(|| "final".cmp(level))
            .then_with(|| serial.map_or(Ordering::Greater, |serial| 0.cmp(&serial)))
    };
    ordering_matches(
        if reverse {
            ordering.reverse()
        } else {
            ordering
        },
        op,
    )
}

pub(super) fn condition(expr: &Expr) -> Option<bool> {
    value(expr).map(|value| value.truth())
}

pub(super) struct Branch<'ast> {
    pub(super) test: Option<&'ast Expr>,
    pub(super) body: &'ast [Stmt],
    pub(super) test_reachable: bool,
    pub(super) body_reachable: bool,
}

pub(super) fn branches(stmt: &StmtIf) -> impl Iterator<Item = Branch<'_>> {
    std::iter::once((Some(stmt.test.as_ref()), stmt.body.as_slice()))
        .chain(
            stmt.elif_else_clauses
                .iter()
                .map(|clause| (clause.test.as_ref(), clause.body.as_slice())),
        )
        .scan(false, |prior_true, (test, body)| {
            let evaluated = test.and_then(condition);
            let test_reachable = !*prior_true;
            let body_reachable = test_reachable && evaluated != Some(false);
            *prior_true |= evaluated == Some(true);
            Some(Branch {
                test,
                body,
                test_reachable,
                body_reachable,
            })
        })
}

fn type_checking(name: &str) -> bool {
    matches!(name, "TYPE_CHECKING" | "TYPE_CHECKING_WITH_PYREFLY")
}

enum Task<'ast> {
    Expression(&'ast Expr),
    Constant(Value<'ast>),
    Tuple(usize),
    Not,
    VersionAttribute(&'ast str),
    Compare(CmpOp),
    StartsWith,
    BoolNext {
        and: bool,
        remaining: &'ast [Expr],
        result: Option<Value<'ast>>,
    },
    BoolAfter {
        and: bool,
        remaining: &'ast [Expr],
        result: Option<Value<'ast>>,
    },
    Index,
    Slice {
        upper_present: bool,
    },
}

fn value(expr: &Expr) -> Option<Value<'_>> {
    // This producer only follows owned AST children, so it has no declaration
    // cycles. Explicit continuations preserve unknown values and short-circuit
    // behavior without turning a valid source depth into a guessed branch.
    let mut work = vec![Task::Expression(expr)];
    let mut values = Vec::new();
    while let Some(task) = work.pop() {
        match task {
            Task::Constant(value) => values.push(Some(value)),
            Task::Expression(expr) => match expr {
                Expr::BooleanLiteral(expr) => values.push(Some(Value::Bool(expr.value))),
                Expr::NoneLiteral(_) => values.push(Some(Value::Truthiness(false))),
                Expr::NumberLiteral(expr) => values.push(match &expr.value {
                    Number::Int(value) => value.as_i64().map(Value::Int),
                    _ => None,
                }),
                Expr::StringLiteral(expr) => values.push(Some(Value::Text(expr.value.to_str()))),
                Expr::Tuple(expr) => tuple_tasks(&mut work, &expr.elts),
                Expr::List(expr) => tuple_tasks(&mut work, &expr.elts),
                Expr::Set(expr) => tuple_tasks(&mut work, &expr.elts),
                Expr::Name(expr) if type_checking(expr.id.as_str()) => {
                    values.push(Some(Value::Bool(true)))
                }
                Expr::Attribute(expr) => {
                    if let Expr::Name(base) = expr.value.as_ref() {
                        let value = if base.id == "sys" {
                            match expr.attr.as_str() {
                                "platform" => Some(Value::Text("linux")),
                                "version_info" => Some(Value::Version([3, 15, 0])),
                                _ => None,
                            }
                        } else if base.id == "os" && expr.attr.as_str() == "name" {
                            Some(Value::Text("posix"))
                        } else if type_checking(expr.attr.as_str()) {
                            Some(Value::Bool(true))
                        } else {
                            None
                        };
                        values.push(value);
                    } else {
                        work.push(Task::VersionAttribute(expr.attr.as_str()));
                        work.push(Task::Expression(&expr.value));
                    }
                }
                Expr::Compare(expr) => {
                    if let ([op], [left, right]) = (expr.ops.as_ref(), expr.operands.as_ref()) {
                        work.push(Task::Compare(*op));
                        work.push(Task::Expression(right));
                        work.push(Task::Expression(left));
                    } else {
                        values.push(None);
                    }
                }
                Expr::Call(expr) => {
                    if let Expr::Attribute(attr) = expr.func.as_ref()
                        && attr.attr.as_str() == "startswith"
                        && expr.arguments.keywords.is_empty()
                        && let [argument] = expr.arguments.args.as_slice()
                    {
                        work.push(Task::StartsWith);
                        work.push(Task::Expression(argument));
                        work.push(Task::Expression(&attr.value));
                    } else {
                        values.push(None);
                    }
                }
                Expr::BoolOp(expr) => {
                    let and = expr.op == BoolOp::And;
                    work.push(Task::BoolNext {
                        and,
                        remaining: &expr.values,
                        result: Some(Value::Bool(and)),
                    });
                }
                Expr::UnaryOp(expr) if expr.op == UnaryOp::Not => {
                    work.push(Task::Not);
                    work.push(Task::Expression(&expr.operand));
                }
                Expr::Subscript(expr) => {
                    if let Expr::Slice(slice) = expr.slice.as_ref() {
                        work.push(Task::Slice {
                            upper_present: slice.upper.is_some(),
                        });
                        work.push(
                            slice
                                .step
                                .as_deref()
                                .map_or(Task::Constant(Value::Int(1)), Task::Expression),
                        );
                        work.push(
                            slice
                                .upper
                                .as_deref()
                                .map_or(Task::Constant(Value::Int(0)), Task::Expression),
                        );
                        work.push(
                            slice
                                .lower
                                .as_deref()
                                .map_or(Task::Constant(Value::Int(0)), Task::Expression),
                        );
                    } else {
                        work.push(Task::Index);
                        work.push(Task::Expression(&expr.slice));
                    }
                    work.push(Task::Expression(&expr.value));
                }
                _ => values.push(None),
            },
            Task::Tuple(count) => {
                let start = values.len().checked_sub(count)?;
                let tuple = values
                    .split_off(start)
                    .into_iter()
                    .collect::<Option<Vec<_>>>();
                values.push(tuple.map(Value::Tuple));
            }
            Task::Not => {
                let result = values
                    .pop()
                    .flatten()
                    .map(|value| Value::Bool(!value.truth()));
                values.push(result);
            }
            Task::VersionAttribute(name) => {
                let result = match values.pop().flatten() {
                    Some(Value::Version(version)) => match name {
                        "major" => Some(Value::Int(version[0])),
                        "minor" => Some(Value::Int(version[1])),
                        "micro" => Some(Value::Int(version[2])),
                        _ => None,
                    },
                    _ => None,
                };
                values.push(result);
            }
            Task::Compare(op) => {
                let right = values.pop().flatten();
                let left = values.pop().flatten();
                let result = left
                    .zip(right)
                    .and_then(|(left, right)| left.compare(&right, op))
                    .map(Value::Bool);
                values.push(result);
            }
            Task::StartsWith => {
                let prefix = values.pop().flatten();
                let text = values.pop().flatten();
                let result = match (text, prefix) {
                    (Some(Value::Text(text)), Some(Value::Text(prefix))) => {
                        Some(Value::Bool(text.starts_with(prefix)))
                    }
                    _ => None,
                };
                values.push(result);
            }
            Task::BoolNext {
                and,
                remaining,
                result,
            } => {
                if let Some((first, rest)) = remaining.split_first() {
                    work.push(Task::BoolAfter {
                        and,
                        remaining: rest,
                        result,
                    });
                    work.push(Task::Expression(first));
                } else {
                    values.push(result);
                }
            }
            Task::BoolAfter {
                and,
                remaining,
                result,
            } => match values.pop().flatten() {
                Some(operand) if operand.truth() != and => values.push(Some(if result.is_some() {
                    operand
                } else {
                    Value::Truthiness(!and)
                })),
                operand => {
                    let result = if result.is_some() { operand } else { None };
                    work.push(Task::BoolNext {
                        and,
                        remaining,
                        result,
                    });
                }
            },
            Task::Index => {
                let index = values.pop().flatten();
                let base = values.pop().flatten();
                let result = base.zip(index).and_then(|(base, index)| {
                    let elements = components(base)?;
                    let Value::Int(offset) = index else {
                        return None;
                    };
                    let index = if offset < 0 {
                        (elements.len() as i64).checked_add(offset)?
                    } else {
                        offset
                    };
                    elements.get(usize::try_from(index).ok()?).cloned()
                });
                values.push(result);
            }
            Task::Slice { upper_present } => {
                let step = values.pop().flatten();
                let upper = values.pop().flatten();
                let lower = values.pop().flatten();
                let base = values.pop().flatten();
                let result = (|| {
                    if step? != Value::Int(1) {
                        return None;
                    }
                    let elements = components(base?)?;
                    let Value::Int(lower) = lower? else {
                        return None;
                    };
                    let lower = slice_bound(lower, elements.len());
                    let upper = if upper_present {
                        let Value::Int(upper) = upper? else {
                            return None;
                        };
                        slice_bound(upper, elements.len())
                    } else {
                        elements.len()
                    };
                    Some(Value::Tuple(elements[lower.min(upper)..upper].to_vec()))
                })();
                values.push(result);
            }
        }
    }
    values.pop().flatten()
}

fn tuple_tasks<'ast>(work: &mut Vec<Task<'ast>>, elements: &'ast [Expr]) {
    work.push(Task::Tuple(elements.len()));
    work.extend(elements.iter().rev().map(Task::Expression));
}

fn components(value: Value<'_>) -> Option<Vec<Value<'_>>> {
    match value {
        Value::Tuple(values) => Some(values),
        Value::Version(version) => Some(version.into_iter().map(Value::Int).collect()),
        _ => None,
    }
}

fn slice_bound(offset: i64, len: usize) -> usize {
    if offset < 0 {
        len.saturating_sub(offset.unsigned_abs() as usize)
    } else {
        (offset as usize).min(len)
    }
}
