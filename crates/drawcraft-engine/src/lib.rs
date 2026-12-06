//! DrawCraft headless engine: interaction controller, command registry, batch execution,
//! inspection, and automation root confinement.

pub mod batch;
pub mod cmd;
pub mod file_access;
pub mod guard;
pub mod inspect;
pub mod interaction;
pub mod params;
pub mod session;

pub use cmd::{all_commands, find_command, CommandSpec};
pub use guard::run_guarded;
pub use interaction::{now_ms, random_id, random_seed, EditorController, Interaction, Tool};
pub use session::Session;
