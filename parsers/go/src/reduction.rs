//! Optional postfix events for consumers that track declarations and expressions.

use crate::TokenId;

/// One top-level construct in source order. Each spec in a grouped
/// declaration has its own section. A named function's body is separate
/// so a consumer can inspect signatures without traversing statements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Package(TokenId),
    Import {
        alias: Option<TokenId>,
        path: TokenId,
    },
    Type(TokenId),
    Var(Names),
    Const(Names),
    Signature {
        name: TokenId,
        method: bool,
    },
    Body(TokenId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Receiver,
    Parameter,
    Result,
    Member,
    Embedded,
    Method,
}

/// A token range covering the names, including intervening commas and comments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Names {
    pub first: TokenId,
    pub last: TokenId,
}

impl Names {
    pub(crate) fn one(id: TokenId) -> Self {
        Self {
            first: id,
            last: id,
        }
    }
}

/// A type name, possibly qualified by a package.
#[derive(Clone, Copy, Debug)]
pub struct TypeName {
    pub qualifier: Option<TokenId>,
    pub name: TokenId,
}

/// A grammar reduction. Operands precede their consumer in each section.
/// Names, literals and operators reference physical tokens by [`TokenId`].
#[derive(Clone, Copy, Debug)]
pub enum Reduction {
    Enter,
    Leave,
    BeginType(TokenId),
    EndType,
    TypeParameter(TokenId),
    /// Apply the preceding constraint to all names in one parameter declaration.
    Constraint(Names),
    ReceiverParameter(TokenId),
    Signature,
    EndSignature {
        name: Option<TokenId>,
        variadic: bool,
        literal: bool,
    },
    Record {
        interface: bool,
    },
    EndRecord,
    Field(Field, Option<Names>),
    Values {
        names: Names,
        count: u32,
        annotation: bool,
        constant: bool,
    },
    Define {
        names: Names,
        count: u32,
    },
    Range(Names),
    Guard(TokenId),
    Case(u32),
    EndGuard,
    Label {
        id: TokenId,
        definition: bool,
    },
    Operator(TokenId),
    Name {
        id: TokenId,
        type_position: bool,
    },
    Literal(TokenId),
    /// A qualified identifier in a type production. The left name denotes
    /// a package even if declaration information for that package is absent.
    QualifiedType {
        package: TokenId,
        name: TokenId,
    },
    Selector(TokenId),
    Unary(TokenId),
    Binary(TokenId),
    Pointer,
    Array,
    Slice,
    Channel,
    Map,
    Index {
        count: u32,
        instance: bool,
    },
    Reslice,
    Call(u32),
    Assert,
    /// An opening brace confirms that the preceding operand is a type.
    Composite(Option<TypeName>),
    ImplicitComposite,
    Key(TokenId),
    Nested,
    Paren,
    Discard,
}
