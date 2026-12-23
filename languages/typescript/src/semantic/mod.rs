//! Resolve single-file identifier facts and emit semantic tokens.

mod analysis;
mod builtins;
mod facts;
mod occurrence_set;
mod symbol_table;
mod tokens;
mod type_view;

#[cfg(test)]
mod tests;

pub(super) use analysis::Analysis;
pub(super) use tokens::{LEGEND, OccurrenceCursor};
