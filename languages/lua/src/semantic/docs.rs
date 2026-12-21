//! Annotation facts indexed by the source position of their owner.

use super::ValueId;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Info<'a> {
    pub class: Option<ValueId>,
    pub types: Vec<ValueId>,
    pub params: BTreeMap<&'a str, ValueId>,
    pub vararg: Option<ValueId>,
    pub returns: Vec<ValueId>,
    pub variadic_return: bool,
    pub overloads: Vec<ValueId>,
    pub asserted: Option<ValueId>,
}

#[derive(Default)]
pub(super) struct Docs<'a> {
    pub owners: BTreeMap<u32, Info<'a>>,
    pub initializer: Option<lumink_parser_lua::Span>,
    pub meta: bool,
}
