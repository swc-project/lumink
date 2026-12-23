//! Share language profiles across benchmark runners.

#[path = "../../corpus.rs"]
pub mod corpus;

mod catalog;
mod pipeline;

pub(crate) use catalog::languages;
pub use pipeline::Pipeline;
