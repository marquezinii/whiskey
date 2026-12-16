//! Shared plumbing for every whiskey crate and tool.
//!
//! * [`config`]: where the user's files live (never inside the repository).
//! * [`policy`]: the runtime half of rule #1, refusing to write
//!   game-derived data into the source tree.
//! * [`logging`]: one tracing setup for all binaries.
//! * [`switch`]: how a `WHISKEY_*` switch is read, alike in every crate.

pub mod config;
pub mod logging;
pub mod pad;
pub mod policy;
pub mod switch;

pub use config::Config;
pub use policy::{PolicyError, ensure_outside_repo};
