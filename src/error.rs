use std::path::PathBuf;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum EntrError {
    #[error("No regular files to watch")]
    NoFiles,

    #[error("Too many files listed; the hard limit for your login class is {limit}. Please consult http://eradman.com/entrproject/limits.html")]
    TooManyFiles { limit: usize },

    #[error("-r and -x may not be combined")]
    RestartAndStatusConflict,

    #[error("-s requires commands to be formatted as a single argument")]
    ShellRequiresSingleArg,

    #[error("unable to stat '{path}': {source}")]
    StatFailed {
        path: PathBuf,
        source: std::io::Error,
    },

    #[error("cannot initialize file watcher: {0}")]
    WatcherInitFailed(String),

    #[error("failed to register event: {0}")]
    EventRegistrationFailed(String),

    #[error("can't fork: {0}")]
    ForkFailed(String),

    #[error("exec failed: {0}")]
    ExecFailed(String),

    #[error("terminal error: {0}")]
    TerminalError(String),

    #[error("unrecognized signal: {0} <> (HUP, INT, QUIT, TERM, USR1, USR2)")]
    UnrecognizedSignal(String),

    #[error("directory altered")]
    DirectoryAltered,

    #[error("io error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("unable to open directory: '{0}'")]
    OpenDirectoryFailed(PathBuf),

    #[error("unable to get terminal attributes, use '-n' to run non-interactively")]
    TerminalAttributesFailed,

    #[error("ETXTBSY after 10 retries")]
    ExecBusy,
}

/// Exit codes matching the C implementation
pub mod exit_codes {
    /// Normal termination after receiving SIGINT
    pub const SUCCESS: i32 = 0;
    /// No regular files provided as input, or an error occurred
    pub const ERROR: i32 = 1;
    /// Files were added or removed from a watched directory (-d mode)
    pub const DIRECTORY_ALTERED: i32 = 2;
}

impl EntrError {
    /// Get the appropriate exit code for this error
    pub fn exit_code(&self) -> i32 {
        match self {
            EntrError::DirectoryAltered => exit_codes::DIRECTORY_ALTERED,
            _ => exit_codes::ERROR,
        }
    }
}
