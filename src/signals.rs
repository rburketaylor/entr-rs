use signal_hook::flag;
use signal_hook::iterator::Signals;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::error::EntrError;

/// Actions to take based on received signals
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignalAction {
    /// No action needed
    None,
    /// Exit the program
    Exit,
    /// Child process exited
    ChildExited,
}

/// Signal handler for entr
pub struct SignalHandler {
    /// Flag for termination
    pub terminating: Arc<AtomicBool>,
    /// Signal iterator
    signals: Signals,
}

impl SignalHandler {
    pub fn new() -> Result<Self, EntrError> {
        let terminating = Arc::new(AtomicBool::new(false));

        let signals = Signals::new([
            signal_hook::consts::SIGINT,
            signal_hook::consts::SIGTERM,
            signal_hook::consts::SIGHUP,
            signal_hook::consts::SIGCHLD,
        ])
        .map_err(|e| EntrError::TerminalError(e.to_string()))?;

        for sig in [
            signal_hook::consts::SIGINT,
            signal_hook::consts::SIGTERM,
            signal_hook::consts::SIGHUP,
        ] {
            flag::register(sig, Arc::clone(&terminating))
                .map_err(|e| EntrError::TerminalError(e.to_string()))?;
        }

        Ok(Self {
            terminating,
            signals,
        })
    }

    /// Check for pending signals and return the appropriate action
    pub fn handle_signals(&mut self) -> SignalAction {
        for signal in self.signals.pending() {
            match signal {
                signal_hook::consts::SIGINT
                | signal_hook::consts::SIGTERM
                | signal_hook::consts::SIGHUP => {
                    return SignalAction::Exit;
                }
                signal_hook::consts::SIGCHLD => {
                    return SignalAction::ChildExited;
                }
                _ => {}
            }
        }

        SignalAction::None
    }

    /// Get a clone of the terminating flag
    pub fn terminating_flag(&self) -> Arc<AtomicBool> {
        self.terminating.clone()
    }
}

/// Get the restart signal from environment variable
pub fn get_restart_signal() -> Result<i32, EntrError> {
    let sig = std::env::var("ENTR_RESTART_SIGNAL").unwrap_or_else(|_| "TERM".to_string());

    let sig = sig.strip_prefix("SIG").unwrap_or(&sig);

    match sig {
        "HUP" => Ok(libc::SIGHUP),
        "INT" => Ok(libc::SIGINT),
        "QUIT" => Ok(libc::SIGQUIT),
        "TERM" => Ok(libc::SIGTERM),
        "USR1" => Ok(libc::SIGUSR1),
        "USR2" => Ok(libc::SIGUSR2),
        _ => Err(EntrError::UnrecognizedSignal(sig.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_restart_signal_default() {
        let _guard = crate::ENV_TEST_MUTEX.lock().unwrap();
        // Clear the env var if set
        std::env::remove_var("ENTR_RESTART_SIGNAL");
        let sig = get_restart_signal().unwrap();
        assert_eq!(sig, libc::SIGTERM);
    }

    #[test]
    fn test_get_restart_signal_custom() {
        let _guard = crate::ENV_TEST_MUTEX.lock().unwrap();
        std::env::set_var("ENTR_RESTART_SIGNAL", "HUP");
        let sig = get_restart_signal().unwrap();
        assert_eq!(sig, libc::SIGHUP);
        std::env::remove_var("ENTR_RESTART_SIGNAL");
    }

    #[test]
    fn test_get_restart_signal_with_sig_prefix() {
        let _guard = crate::ENV_TEST_MUTEX.lock().unwrap();
        std::env::set_var("ENTR_RESTART_SIGNAL", "SIGUSR1");
        let sig = get_restart_signal().unwrap();
        assert_eq!(sig, libc::SIGUSR1);
        std::env::remove_var("ENTR_RESTART_SIGNAL");
    }

    #[test]
    fn test_get_restart_signal_invalid() {
        let _guard = crate::ENV_TEST_MUTEX.lock().unwrap();
        std::env::set_var("ENTR_RESTART_SIGNAL", "INVALID");
        let result = get_restart_signal();
        assert!(result.is_err());
        std::env::remove_var("ENTR_RESTART_SIGNAL");
    }
}
