use crate::config::Config;
use crate::error::EntrError;
use crate::signals;
use crate::terminal;
use std::path::PathBuf;

/// Command-line arguments for entr
#[derive(Debug, Clone)]
pub struct Cli {
    /// Do not consolidate events
    pub aggressive: bool,
    /// Clear screen before execution (0, 1, or 2)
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
    /// Utility and its arguments
    pub utility: Vec<String>,
}

impl Cli {
    /// Parse command line arguments manually (like C's getopt)
    pub fn parse() -> Result<Self, EntrError> {
        let args: Vec<String> = std::env::args().collect();

        // Skip program name
        let mut i = 1;
        let mut aggressive = false;
        let mut clear: u8 = 0;
        let mut dirwatch: u8 = 0;
        let mut noninteractive = false;
        let mut postpone = false;
        let mut restart = false;
        let mut shell = false;
        let mut status_filter: u8 = 0;
        let mut oneshot = false;

        // Parse flags
        while i < args.len() {
            if !args[i].starts_with('-') {
                break;
            }

            let flag = &args[i];
            // Skip the '-' prefix
            for ch in flag[1..].chars() {
                match ch {
                    'a' => aggressive = true,
                    'c' => {
                        clear = if clear > 0 { 2 } else { 1 };
                    }
                    'd' => {
                        dirwatch = if dirwatch > 0 { 2 } else { 1 };
                    }
                    'n' => noninteractive = true,
                    'p' => postpone = true,
                    'r' => restart = true,
                    's' => shell = true,
                    'x' => {
                        status_filter = if status_filter > 0 { 2 } else { 1 };
                    }
                    'z' => oneshot = true,
                    'h' => {
                        // Already handled in main
                        return Err(EntrError::NoFiles);
                    }
                    _ => {
                        // Unknown flag
                        return Err(EntrError::NoFiles);
                    }
                }
            }
            i += 1;
        }

        // Remaining arguments are the utility
        if i >= args.len() {
            return Err(EntrError::NoFiles);
        }

        let utility: Vec<String> = args[i..].to_vec();

        Ok(Cli {
            aggressive,
            clear,
            dirwatch,
            noninteractive,
            postpone,
            restart,
            shell,
            status_filter,
            oneshot,
            utility,
        })
    }

    /// Validate option combinations
    pub fn validate(&self) -> Result<(), EntrError> {
        // -r and -x are mutually exclusive
        if self.restart && self.status_filter > 0 {
            return Err(EntrError::RestartAndStatusConflict);
        }

        // -s requires single argument
        if self.shell && self.utility.len() > 1 {
            return Err(EntrError::ShellRequiresSingleArg);
        }

        Ok(())
    }

    /// Build Config from CLI arguments
    pub fn build_config(&self) -> Result<Config, EntrError> {
        let shell_path = get_shell_path();
        let restart_signal = signals::get_restart_signal()?;
        let follow_symlinks = terminal::should_follow_symlinks();

        Ok(Config {
            aggressive: self.aggressive,
            clear: self.clear,
            dirwatch: self.dirwatch,
            noninteractive: self.noninteractive,
            postpone: self.postpone,
            restart: self.restart,
            shell: self.shell,
            status_filter: self.status_filter,
            oneshot: self.oneshot,
            shell_path,
            restart_signal,
            follow_symlinks,
        })
    }
}

/// Get shell path from environment or default
fn get_shell_path() -> PathBuf {
    std::env::var("SHELL")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/bin/sh"))
}
