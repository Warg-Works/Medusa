//! Calls the native library in a child process, compares its answer with the plan, and links.

mod driver;
mod native;
mod validate;
mod wire;

pub use driver::{Failure, build, lower_child};
pub use validate::validate;
