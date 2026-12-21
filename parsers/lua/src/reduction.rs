//! Optional postfix facts for name and value resolution.
//! A prefix is parsed once. Its final suffix distinguishes a call
//! statement from an assignment. Reductions can refer to earlier spans.

use crate::{Span, TokenKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Function {
    Local,
    Global,
    Named,
    Anonymous,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Named,
    Computed,
    Array,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reduction {
    pub span: Span,
    pub kind: ReductionKind,
}

/// Expression facts use postfix order. Each literal, reference, completed table
/// or anonymous function produces one operand. An operator, index or call
/// consumes its operands and produces one. Statements consume their lists.
/// Missing operands have an empty span. No token is re-emitted during recovery.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReductionKind {
    ScopeStart,
    ScopeEnd,
    /// The span names the binding. Its initializer list is still to come.
    Binding {
        attribute: Option<Span>,
    },
    Local {
        names: u32,
        values: u32,
    },
    /// Publish the named globals after evaluating their initializers.
    Global {
        names: u32,
        values: u32,
    },
    /// A collective declaration such as `global <const> *`.
    GlobalDefault {
        attribute: Option<Span>,
    },
    For {
        names: u32,
        values: u32,
        generic: bool,
    },
    Assignment {
        targets: u32,
        values: u32,
    },
    /// Read and update one target with a single RHS. The CompoundAssign
    /// token carries the operator spelling, including contextual XOR.
    CompoundAssignment,
    CallStatement,
    Condition,
    Return(u32),
    /// A direct function initializer. The span runs from the declaration,
    /// assignment or table key up to the anonymous function keyword.
    FunctionInitializer,
    FunctionStart(Function),
    FunctionEnd(Function),
    TableStart,
    TableField(Field),
    TableEnd,
    /// A name, literal, or a missing expression.
    Atom(TokenKind),
    Paren,
    Unary(TokenKind),
    Binary(TokenKind),
    /// Reduces condition, consequent and alternative, in that order.
    Conditional,
    /// The key name has a role token. A computed key consumes an expression.
    Index,
    Call(u32),
}
