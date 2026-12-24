//! Each bit represents a name from `dart:core` so import combinators can
//! combine declarations without scanning the name list.

use std::collections::HashMap;

use super::Kind;
use crate::parser::{Binding, EventKind, Role, Span};

// The implicit import also exposes Future and Stream through re-exports.
fn symbol(name: &str) -> u32 {
    match name {
        "ArgumentError" => 1 << 0,
        "Comparable" => 1 << 1,
        "DateTime" => 1 << 2,
        "Duration" => 1 << 3,
        "Enum" => 1 << 4,
        "Error" => 1 << 5,
        "FormatException" => 1 << 6,
        "Function" => 1 << 7,
        "Future" => 1 << 8,
        "IntegerDivisionByZeroException" => 1 << 9,
        "Iterable" => 1 << 10,
        "List" => 1 << 11,
        "Map" => 1 << 12,
        "Null" => 1 << 13,
        "Object" => 1 << 14,
        "Record" => 1 << 15,
        "Set" => 1 << 16,
        "StackTrace" => 1 << 17,
        "StateError" => 1 << 18,
        "Stream" => 1 << 19,
        "String" => 1 << 20,
        "Symbol" => 1 << 21,
        "Type" => 1 << 22,
        "TypeError" => 1 << 23,
        "UnsupportedError" => 1 << 24,
        "Uri" => 1 << 25,
        "bool" => 1 << 26,
        "double" => 1 << 27,
        "int" => 1 << 28,
        "num" => 1 << 29,
        "override" => 1 << 30,
        "pragma" => 1 << 31,
        _ => 0,
    }
}

// The override annotation is a constant. The pragma annotation invokes
// a const constructor of the class named pragma.
pub(super) fn kind(name: &str) -> Kind {
    match name {
        "override" => Kind::Property,
        _ => Kind::Class,
    }
}

// Constructors and static methods share the same selector syntax.
pub(super) fn constructor(owner: &str, name: &str) -> bool {
    matches!(
        (owner, name),
        ("ArgumentError", "notNull" | "value")
            | (
                "DateTime",
                "now"
                    | "utc"
                    | "timestamp"
                    | "fromMicrosecondsSinceEpoch"
                    | "fromMillisecondsSinceEpoch"
            )
            | (
                "Future",
                "delayed" | "error" | "microtask" | "sync" | "value"
            )
            | ("Iterable", "empty" | "generate")
            | (
                "List",
                "empty" | "filled" | "from" | "generate" | "of" | "unmodifiable"
            )
            | (
                "Map",
                "from"
                    | "fromEntries"
                    | "fromIterable"
                    | "fromIterables"
                    | "identity"
                    | "of"
                    | "unmodifiable"
            )
            | ("Set", "from" | "identity" | "of" | "unmodifiable")
            | ("StackTrace", "fromString")
            | (
                "Stream",
                "empty"
                    | "error"
                    | "eventTransformed"
                    | "fromFuture"
                    | "fromFutures"
                    | "fromIterable"
                    | "multi"
                    | "periodic"
                    | "value"
            )
            | (
                "String",
                "fromCharCode" | "fromCharCodes" | "fromEnvironment"
            )
            | (
                "Uri",
                "dataFromBytes" | "dataFromString" | "directory" | "file" | "http" | "https"
            )
            | ("bool", "fromEnvironment" | "hasEnvironment")
            | ("int", "fromEnvironment")
    )
}

#[derive(Default)]
pub(super) struct Imports<'a> {
    // Any explicit import of dart:core replaces the implicit import,
    // even if it has a prefix or shows none of the names we know.
    unprefixed: Option<u32>,
    prefixed: HashMap<&'a str, u32>,
}

impl<'a> Imports<'a> {
    pub(super) fn contains(&self, name: &str) -> bool {
        self.unprefixed.unwrap_or(u32::MAX) & symbol(name) != 0
    }

    pub(super) fn contains_prefixed(&self, prefix: &str, name: &str) -> bool {
        !self.prefixed.is_empty()
            && self
                .prefixed
                .get(prefix)
                .is_some_and(|mask| mask & symbol(name) != 0)
    }

    pub(super) fn add(&mut self, directive: &Directive<'a>) {
        if !directive.core || directive.export {
            return;
        }
        let visible = directive.visible();
        let bare = self.unprefixed.get_or_insert(0);
        match directive.prefix {
            Some("_") => {}
            Some(prefix) => *self.prefixed.entry(prefix).or_default() |= visible,
            None => *bare |= visible,
        }
    }
}

#[derive(Default)]
pub(super) struct Directive<'a> {
    pub(super) library: Option<Span>,
    expect_uri: bool,
    core: bool,
    export: bool,
    prefix: Option<&'a str>,
    allowed: u32,
    show: Option<u32>,
}

impl<'a> Directive<'a> {
    // Consecutive show lists intersect. A hide removes names immediately.
    fn visible(&self) -> u32 {
        self.allowed & self.show.unwrap_or(u32::MAX)
    }

    /// Return true for references to known symbols in a core combinator itself.
    pub(super) fn event(&mut self, kind: EventKind, text: &'a str) -> bool {
        match kind {
            EventKind::Keyword if matches!(text, "import" | "export") => {
                self.expect_uri = true;
                // Exports refer to the same symbols without importing them.
                self.export = text == "export";
            }
            EventKind::String if self.expect_uri => {
                self.expect_uri = false;
                self.core = matches!(
                    text.strip_prefix('r').unwrap_or(text),
                    "'dart:core'" | "\"dart:core\"" | "'''dart:core'''" | "\"\"\"dart:core\"\"\""
                );
                self.allowed = u32::MAX;
            }
            _ if !self.core => {}
            EventKind::Name(Role::Declaration(Binding::Import)) => self.prefix = Some(text),
            // The selected URI of a conditional import is platform-dependent.
            EventKind::Keyword if text == "if" => self.allowed = 0,
            EventKind::Keyword if matches!(text, "show" | "hide") => {
                self.allowed = self.visible();
                self.show = (text == "show").then_some(0);
            }
            EventKind::Name(Role::Value) => {
                let bit = symbol(text);
                if let Some(shown) = &mut self.show {
                    *shown |= bit;
                } else {
                    self.allowed &= !bit;
                }
                return bit != 0;
            }
            _ => {}
        }
        false
    }
}
