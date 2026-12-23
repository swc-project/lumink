//! Compile theme JSON into portable `.lumink` bytes.
//!
//! Use [`constant`] to embed a Zed theme at compile time. The `source`
//! feature exposes `ThemeSource` for editing and compiling Zed or VS Code
//! themes at runtime.

pub mod constant;

#[cfg(feature = "source")]
mod source;
#[cfg(feature = "source")]
pub use source::{Error, Result, ThemeSource};
