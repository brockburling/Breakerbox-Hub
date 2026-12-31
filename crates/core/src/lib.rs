//! What the engine and the panel share.

pub mod names;
pub mod paths;
pub mod proto;

pub use names::{TASK_FILE, old_task_name, quit_signal, running_name, show_signal, task_name};
pub use paths::{NAME, OLD_NAME, bring_settings_over, pipe_name, settings_dir, settings_dir_from, within, write_whole};
pub use proto::*;

/// Breakerbox's version, the same for every crate in the workspace.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!crate::VERSION.is_empty());
    }
}
