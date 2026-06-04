pub mod cli;
pub mod config;
pub mod data;
pub mod error;
pub mod event_loop;
pub mod executor;
pub mod input;
pub mod signals;
pub mod status;
pub mod terminal;
pub mod watcher;

// Re-export commonly used types
pub use config::Config;
pub use data::{WatchFile, WatchList};
pub use error::EntrError;

/// Shared mutex for tests that modify environment variables like
/// ENTR_RESTART_SIGNAL. Prevents races between unit tests and integration
/// tests that spawn entr processes which read these variables.
#[cfg(test)]
pub static ENV_TEST_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());
