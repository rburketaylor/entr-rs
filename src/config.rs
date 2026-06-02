use std::path::PathBuf;

/// Configuration for entr
#[derive(Debug, Clone)]
pub struct Config {
    /// Do not consolidate events
    pub aggressive: bool,

    /// Clear screen before execution (1 or 2)
    pub clear: u8,

    /// Track parent directories (0, 1, or 2)
    pub dirwatch: u8,

    /// Non-interactive mode
    pub noninteractive: bool,

    /// Postpone first execution
    pub postpone: bool,

    /// Restart mode
    pub restart: bool,

    /// Shell mode
    pub shell: bool,

    /// Status filter (0, 1, or 2)
    pub status_filter: u8,

    /// One-shot mode
    pub oneshot: bool,

    /// Shell to use (from $SHELL or /bin/sh)
    pub shell_path: PathBuf,

    /// Restart signal (from ENTR_RESTART_SIGNAL)
    pub restart_signal: i32,

    /// Follow symlinks
    pub follow_symlinks: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            aggressive: false,
            clear: 0,
            dirwatch: 0,
            noninteractive: false,
            postpone: false,
            restart: false,
            shell: false,
            status_filter: 0,
            oneshot: false,
            shell_path: PathBuf::from("/bin/sh"),
            restart_signal: libc::SIGTERM,
            follow_symlinks: false,
        }
    }
}
