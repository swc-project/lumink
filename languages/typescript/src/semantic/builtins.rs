//! Model only known library declarations. Leave unknown members and
//! argument-dependent results unresolved.

use super::facts::SymbolKind;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum Builtin {
    Object,
    Array,
    ReadonlyArray,
    Map,
    ReadonlyMap,
    WeakMap,
    Set,
    Promise,
    Error,
    RegExp,
    String,
    Number,
    BigInt,
    Symbol,
    Reflect,
    Math,
    Json,
    IsFinite,
    IsNaN,
    GlobalThis,
    Iterable,
    IterableIterator,
    Iterator,
    IteratorResult,
    TypedPropertyDescriptor,
    ReturnType,
}

#[derive(Clone, Copy)]
pub(super) enum ResultShape {
    Unknown,
    Array,
    Receiver,
    Element,
    ElementArray,
    CallbackArray {
        argument: usize,
        type_parameter: usize,
    },
    Iterator(IteratorElement),
    IteratorResult,
    Instance(Builtin),
    TypeArgument {
        index: usize,
        nullable: bool,
    },
}

#[derive(Clone, Copy)]
pub(super) enum IteratorElement {
    Keys,
    Values,
    Entries,
}

#[derive(Clone, Copy)]
pub(super) enum MemberValue {
    Unknown,
    Number,
    IteratorValue,
    Callable(ResultShape),
    Instance,
}

pub(super) struct Member {
    pub(super) kind: SymbolKind,
    pub(super) readonly: bool,
    pub(super) value: MemberValue,
}

impl Member {
    const fn method() -> Self {
        Self {
            kind: SymbolKind::Method,
            readonly: false,
            value: MemberValue::Callable(ResultShape::Unknown),
        }
    }

    const fn property(readonly: bool) -> Self {
        Self {
            kind: SymbolKind::Property,
            readonly,
            value: MemberValue::Unknown,
        }
    }
}

impl Builtin {
    pub(super) fn named(name: &str) -> Option<Self> {
        match name {
            "Object" => Some(Self::Object),
            "Array" => Some(Self::Array),
            "ReadonlyArray" => Some(Self::ReadonlyArray),
            "Map" => Some(Self::Map),
            "ReadonlyMap" => Some(Self::ReadonlyMap),
            "WeakMap" => Some(Self::WeakMap),
            "Set" => Some(Self::Set),
            "Promise" => Some(Self::Promise),
            "Error" => Some(Self::Error),
            "RegExp" => Some(Self::RegExp),
            "String" => Some(Self::String),
            "Number" => Some(Self::Number),
            "BigInt" => Some(Self::BigInt),
            "Symbol" => Some(Self::Symbol),
            "Reflect" => Some(Self::Reflect),
            "Math" => Some(Self::Math),
            "JSON" => Some(Self::Json),
            "isFinite" => Some(Self::IsFinite),
            "isNaN" => Some(Self::IsNaN),
            "globalThis" => Some(Self::GlobalThis),
            "Iterable" => Some(Self::Iterable),
            "IterableIterator" => Some(Self::IterableIterator),
            "Iterator" => Some(Self::Iterator),
            "IteratorResult" => Some(Self::IteratorResult),
            "TypedPropertyDescriptor" => Some(Self::TypedPropertyDescriptor),
            "ReturnType" => Some(Self::ReturnType),
            _ => None,
        }
    }

    pub(super) fn namespace_member(self, name: &str) -> Option<Self> {
        match self {
            Self::GlobalThis => Self::named(name),
            _ => None,
        }
    }

    pub(super) const fn has_value(self) -> bool {
        matches!(
            self,
            Self::Object
                | Self::Array
                | Self::Map
                | Self::WeakMap
                | Self::Set
                | Self::Promise
                | Self::Error
                | Self::RegExp
                | Self::String
                | Self::Number
                | Self::BigInt
                | Self::Symbol
                | Self::Reflect
                | Self::Math
                | Self::Json
                | Self::IsFinite
                | Self::IsNaN
                | Self::GlobalThis
        )
    }

    pub(super) const fn type_kind(self) -> Option<SymbolKind> {
        match self {
            Self::Reflect | Self::GlobalThis | Self::IsFinite | Self::IsNaN => None,
            Self::ReturnType | Self::IteratorResult => Some(SymbolKind::TypeAlias),
            _ => Some(SymbolKind::Interface),
        }
    }

    pub(super) const fn value_kind(self) -> Option<SymbolKind> {
        match self {
            // globalThis is an intrinsic namespace without a library declaration.
            Self::GlobalThis => None,
            Self::Reflect => Some(SymbolKind::Namespace),
            Self::IsFinite | Self::IsNaN => Some(SymbolKind::Function),
            _ if self.has_value() => Some(SymbolKind::Variable),
            _ => None,
        }
    }

    pub(super) const fn callable(self) -> bool {
        matches!(
            self,
            Self::Object
                | Self::Array
                | Self::Error
                | Self::RegExp
                | Self::String
                | Self::Number
                | Self::BigInt
                | Self::Symbol
                | Self::IsFinite
                | Self::IsNaN
        )
    }

    pub(super) const fn constructable(self) -> bool {
        matches!(
            self,
            Self::Object
                | Self::Array
                | Self::Map
                | Self::WeakMap
                | Self::Set
                | Self::Promise
                | Self::Error
                | Self::RegExp
                | Self::String
                | Self::Number
        )
    }

    pub(super) const fn is_namespace(self) -> bool {
        matches!(self, Self::Reflect | Self::GlobalThis)
    }

    pub(super) fn static_member(self, name: &str) -> Option<Member> {
        let mut member = Member::method();
        match (self, name) {
            (_, "prototype") if self.constructable() => {
                return Some(Member {
                    kind: SymbolKind::Property,
                    readonly: true,
                    value: MemberValue::Instance,
                });
            }
            (Self::Reflect, "ownKeys") => {
                return Some(Member {
                    kind: SymbolKind::Function,
                    readonly: false,
                    value: MemberValue::Callable(ResultShape::Array),
                });
            }
            (
                Self::Object,
                "keys" | "values" | "entries" | "getOwnPropertyNames" | "getOwnPropertySymbols",
            )
            | (Self::Array, "from" | "of") => {
                member.value = MemberValue::Callable(ResultShape::Array)
            }
            (
                Self::Object,
                "getPrototypeOf"
                | "getOwnPropertyDescriptor"
                | "create"
                | "defineProperty"
                | "defineProperties"
                | "seal"
                | "freeze"
                | "preventExtensions"
                | "isSealed"
                | "isFrozen"
                | "isExtensible"
                | "assign"
                | "is"
                | "setPrototypeOf"
                | "getOwnPropertyDescriptors"
                | "fromEntries"
                | "hasOwn"
                | "groupBy",
            )
            | (Self::Array, "isArray" | "fromAsync") => {}
            (Self::Number, "isFinite" | "isNaN" | "isInteger" | "isSafeInteger") => {}
            (Self::Symbol, "for") => {
                member.value = MemberValue::Callable(ResultShape::Instance(Self::Symbol));
            }
            (Self::Symbol, "keyFor") => {
                member.value = MemberValue::Callable(ResultShape::Instance(Self::String));
            }
            _ => return None,
        }
        Some(member)
    }

    pub(super) fn callback_parameter(
        self,
        method: &str,
        argument: usize,
        parameter: usize,
    ) -> Option<CallbackParameter> {
        match self {
            Self::Array | Self::ReadonlyArray => {
                array_callback_parameter(method, argument, parameter)
            }
            Self::Map | Self::ReadonlyMap | Self::Set if method == "forEach" && argument == 0 => {
                match parameter {
                    0 => Some(CallbackParameter::TypeArgument(usize::from(
                        self != Self::Set,
                    ))),
                    1 => Some(CallbackParameter::TypeArgument(0)),
                    2 => Some(CallbackParameter::Receiver),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub(super) fn instance_member(self, name: &str) -> Option<Member> {
        match (self, name) {
            (Self::Map | Self::ReadonlyMap | Self::Set, "forEach") => Some(Member::method()),
            (Self::Map | Self::ReadonlyMap | Self::Set, "keys" | "values" | "entries") => {
                Some(Member {
                    value: MemberValue::Callable(ResultShape::Iterator(match name {
                        "keys" => IteratorElement::Keys,
                        "values" => IteratorElement::Values,
                        _ => IteratorElement::Entries,
                    })),
                    ..Member::method()
                })
            }
            (Self::Iterator | Self::IterableIterator, "next") => Some(Member {
                value: MemberValue::Callable(ResultShape::IteratorResult),
                ..Member::method()
            }),
            (Self::IteratorResult, "value") => Some(Member {
                value: MemberValue::IteratorValue,
                ..Member::property(false)
            }),
            (Self::IteratorResult, "done") => Some(Member::property(false)),
            (Self::Math, "min" | "max" | "floor" | "abs") => Some(Member {
                value: MemberValue::Callable(ResultShape::Instance(Self::Number)),
                ..Member::method()
            }),
            (Self::Json, "stringify") => Some(Member {
                value: MemberValue::Callable(ResultShape::Instance(Self::String)),
                ..Member::method()
            }),
            (Self::RegExp, "test") => Some(Member::method()),
            (Self::RegExp, "exec") => Some(Member {
                value: MemberValue::Callable(ResultShape::Array),
                ..Member::method()
            }),
            (Self::String, "length") => Some(Member {
                value: MemberValue::Number,
                ..Member::property(true)
            }),
            (
                Self::String,
                "charAt" | "concat" | "slice" | "substring" | "replace" | "toUpperCase"
                | "toLowerCase" | "toString" | "valueOf",
            ) => Some(Member {
                value: MemberValue::Callable(ResultShape::Instance(Self::String)),
                ..Member::method()
            }),
            (Self::String, "charCodeAt" | "indexOf" | "lastIndexOf") => Some(Member {
                value: MemberValue::Callable(ResultShape::Instance(Self::Number)),
                ..Member::method()
            }),
            (Self::String, "includes" | "startsWith" | "endsWith") => Some(Member::method()),
            (Self::String, "split") => Some(Member {
                value: MemberValue::Callable(ResultShape::Array),
                ..Member::method()
            }),
            (Self::Map | Self::ReadonlyMap | Self::WeakMap, "get") => Some(Member {
                kind: SymbolKind::Method,
                readonly: false,
                value: MemberValue::Callable(ResultShape::TypeArgument {
                    index: 1,
                    nullable: true,
                }),
            }),
            (Self::Map | Self::WeakMap, "set" | "delete")
            | (Self::Map | Self::ReadonlyMap | Self::WeakMap | Self::Set, "has")
            | (Self::Map | Self::Set, "clear")
            | (Self::Set, "add" | "delete") => Some(Member::method()),
            (Self::Map | Self::ReadonlyMap | Self::Set, "size") => Some(Member::property(true)),
            (Self::Object, "constructor") => Some(Member::property(false)),
            (
                Self::Object,
                "toString"
                | "toLocaleString"
                | "valueOf"
                | "hasOwnProperty"
                | "isPrototypeOf"
                | "propertyIsEnumerable",
            ) => Some(Member::method()),
            (Self::Array | Self::ReadonlyArray, "length") => Some(Member {
                value: MemberValue::Number,
                ..Member::property(self == Self::ReadonlyArray)
            }),
            (
                Self::Array | Self::ReadonlyArray,
                "slice" | "filter" | "concat" | "toReversed" | "toSorted" | "toSpliced" | "with",
            )
            | (Self::Array, "splice") => Some(Member {
                value: MemberValue::Callable(ResultShape::ElementArray),
                ..Member::method()
            }),
            (Self::Array, "sort" | "reverse" | "fill" | "copyWithin") => Some(Member {
                value: MemberValue::Callable(ResultShape::Receiver),
                ..Member::method()
            }),
            (Self::Array | Self::ReadonlyArray, "map") => Some(Member {
                value: MemberValue::Callable(ResultShape::CallbackArray {
                    argument: 0,
                    type_parameter: 0,
                }),
                ..Member::method()
            }),
            (Self::Array | Self::ReadonlyArray, "find" | "findLast" | "at")
            | (Self::Array, "pop" | "shift") => Some(Member {
                value: MemberValue::Callable(ResultShape::Element),
                ..Member::method()
            }),
            (
                Self::Array | Self::ReadonlyArray,
                "toString" | "toLocaleString" | "join" | "indexOf" | "lastIndexOf" | "every"
                | "some" | "forEach" | "reduce" | "reduceRight" | "findIndex" | "entries" | "keys"
                | "values" | "includes" | "flatMap" | "flat" | "findLastIndex",
            ) => Some(Member::method()),
            (Self::Array, "push" | "unshift") => Some(Member::method()),
            _ => None,
        }
    }
}

/// Parameter positions in the selected standard library callback signatures.
#[derive(Clone, Copy)]
pub(super) enum CallbackParameter {
    Element,
    Index,
    Receiver,
    TypeArgument(usize),
}

fn array_callback_parameter(
    method: &str,
    argument: usize,
    parameter: usize,
) -> Option<CallbackParameter> {
    if argument != 0 {
        return None;
    }
    match method {
        "forEach" | "map" | "filter" | "every" | "some" | "find" | "findLast" | "findIndex"
        | "findLastIndex" => match parameter {
            0 => Some(CallbackParameter::Element),
            1 => Some(CallbackParameter::Index),
            2 => Some(CallbackParameter::Receiver),
            _ => None,
        },
        "sort" | "toSorted" if parameter < 2 => Some(CallbackParameter::Element),
        _ => None,
    }
}
