//! Calls the native library in a child process, compares its answer with the plan, and links.

mod validate;

pub use validate::validate;
