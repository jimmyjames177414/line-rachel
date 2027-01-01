//! touches: nothing
//! The part of Talk It Done Desktop that reaches the real PC. What each file may touch is written on its first line, and
//! `crates/core/tests/touches.rs` fails when a file goes further.
#[cfg(windows)]
pub mod app;
#[cfg(windows)]
pub mod caller;
#[cfg(windows)]
pub mod diary;
#[cfg(windows)]
pub mod files;
#[cfg(windows)]
pub mod guest;
#[cfg(windows)]
pub mod lookout;
#[cfg(windows)]
pub mod mcp;
#[cfg(windows)]
pub mod models;
#[cfg(windows)]
pub mod pc;
#[cfg(windows)]
pub mod releases;
#[cfg(windows)]
pub mod settings;
#[cfg(windows)]
pub mod win;
