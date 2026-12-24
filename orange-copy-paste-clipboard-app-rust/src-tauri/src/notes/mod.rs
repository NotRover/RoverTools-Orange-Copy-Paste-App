//! Notes module – persistent note storage with label tagging.

pub mod commands;
pub mod store;

pub use store::{Note, NoteStore};
