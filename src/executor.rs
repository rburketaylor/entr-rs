use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::config::Config;
use crate::data::WatchFile;
use crate::error::EntrError;
use crate::status::StatusFilter;
use crate::terminal;

/// Command executor
pub struct Executor {
    config: Config,
    child_pid: Option<u32>,
    child_status: Option<i32>,
    in_terminate: bool,
    status_filter: Option<StatusFilter>,
    utility_name: String,
    terminating: Arc<AtomicBool>,
}

impl Executor {
    pub fn new(config: Config, terminating: Arc<AtomicBool>) -> Result<Self, EntrError> {
        let utility_name = String::new();
        let status_filter = if config.status_filter > 0 {
            Some(StatusFilter::new(config.status_filter)?)
        } else {
            None
        };

        Ok(Self {
            config,
            child_pid: None,
            child_status: None,
            in_terminate: false,
            status_filter,
            utility_name,
            terminating,
        })
    }

    /// Set the utility name for status reporting
    pub fn set_utility_name(&mut self, name: String) {
        self.utility_name = name;
    }

    /// Run the utility command
    pub fn run_utility(
        &mut self,
        argv: &[String],
        leading_edge: &WatchFile,
    ) -> Result<(), EntrError> {
        self.set_utility_name(basename(&argv[0]).to_string());

        // Terminate existing child in restart mode
        if self.config.restart {
            self.terminate_utility();
        }

        // Build command
        let mut cmd = if self.config.shell {
            // Shell mode: $SHELL -c "command" leading_edge
            let shell = &self.config.shell_path;
            let mut cmd = Command::new(shell);
            cmd.arg("-c");
            if let Some(arg) = argv.first() {
                cmd.arg(arg);
            }
            cmd.arg(leading_edge.path.to_str().unwrap_or(""));
            cmd
        } else {
            // Normal mode with /_ substitution
            // Check ALL arguments including argv[0] (command name), matching C behavior
            let mut substituted = false;

            // Check if the command itself is /_ (e.g. `entr /_ < file`)
            let mut cmd = if argv[0] == "/_" {
                substituted = true;
                Command::new(leading_edge.path.to_str().unwrap_or(""))
            } else {
                Command::new(&argv[0])
            };

            for arg in &argv[1..] {
                if !substituted && arg == "/_" {
                    cmd.arg(leading_edge.path.to_str().unwrap_or(""));
                    substituted = true;
                } else {
                    cmd.arg(arg);
                }
            }
            cmd
        };

        // Handle clear screen
        if self.config.clear > 0 {
            terminal::clear_screen(self.config.clear);
        }

        // Configure process group for restart mode
        if self.config.restart {
            unsafe {
                cmd.pre_exec(|| {
                    libc::setpgid(0, 0);
                    // Close stdin and redirect to /dev/null
                    libc::close(libc::STDIN_FILENO);
                    libc::open(c"/dev/null".as_ptr(), libc::O_RDONLY);
                    Ok(())
                });
            }
        }

        // Spawn with retry for ETXTBSY
        let mut child = self.spawn_with_retry(cmd)?;
        self.child_pid = Some(child.id());

        // Wait for child based on mode
        if self.config.oneshot && !self.config.restart {
            // Oneshot mode (non-restart): wait and exit
            let status = match self.wait_child(&mut child)? {
                Some(status) => status,
                None => {
                    self.child_pid = None;
                    return Ok(());
                }
            };
            self.child_pid = None; // already reaped, prevent double-wait in drop
            self.child_status = status.code();
            self.print_child_status(&status);

            // Exit after child completes in oneshot mode
            let code = if let Some(sig) = status.signal() {
                128 + sig
            } else {
                status.code().unwrap_or(1)
            };
            std::process::exit(code);
        } else if !self.config.restart {
            // Normal mode: wait and print status
            match self.wait_child(&mut child)? {
                Some(status) => {
                    self.child_pid = None; // already reaped, prevent double-wait in drop
                    self.child_status = status.code();
                    self.print_child_status(&status);
                }
                None => {
                    self.child_pid = None;
                }
            }
        }
        // In restart mode, child is managed by event loop

        Ok(())
    }

    /// Wait for child, polling so termination signals are honored promptly
    fn wait_child(&mut self, child: &mut Child) -> Result<Option<ExitStatus>, EntrError> {
        loop {
            if let Some(status) = child.try_wait().map_err(EntrError::IoError)? {
                return Ok(Some(status));
            }
            if self.terminating.load(Ordering::Relaxed) {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Reap a terminated child in restart mode without blocking
    pub fn reap_child(&mut self) {
        if let Some(pid) = self.child_pid {
            let mut status = 0;
            let reaped = unsafe { libc::waitpid(pid as i32, &mut status, libc::WNOHANG) };
            if reaped == pid as i32 {
                self.child_pid = None;
                self.child_status = Some(status);
            }
        }
    }

    /// Spawn command with retry for ETXTBSY
    fn spawn_with_retry(&self, mut cmd: Command) -> Result<std::process::Child, EntrError> {
        let delay = Duration::from_millis(100);

        for _ in 0..10 {
            match cmd.spawn() {
                Ok(child) => return Ok(child),
                Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => {
                    thread::sleep(delay);
                }
                Err(e) => return Err(EntrError::ExecFailed(e.to_string())),
            }
        }

        Err(EntrError::ExecBusy)
    }

    /// Terminate the running utility
    pub fn terminate_utility(&mut self) {
        self.in_terminate = true;

        if let Some(pid) = self.child_pid {
            unsafe {
                libc::killpg(pid as i32, self.config.restart_signal);
            }

            // Wait for child to exit
            let mut status = 0;
            unsafe {
                libc::waitpid(pid as i32, &mut status, 0);
            }

            self.child_pid = None;
        }

        self.in_terminate = false;
    }

    /// Print child exit status
    fn print_child_status(&mut self, status: &ExitStatus) {
        if self.config.status_filter > 0 {
            let msg = if let Some(sig) = status.signal() {
                format!("signal|{}|{}\n", sig, self.utility_name)
            } else {
                let code = status.code().unwrap_or(0);
                format!("exit|{}|{}\n", code, self.utility_name)
            };

            if let Some(ref mut filter) = self.status_filter {
                let _ = filter.write(&msg);
            }
        }
    }

    /// Get the child PID
    pub fn child_pid(&self) -> Option<u32> {
        self.child_pid
    }

    /// Check if we're terminating
    pub fn is_terminating(&self) -> bool {
        self.in_terminate
    }

    /// Clean up status filter
    pub fn cleanup(&mut self) {
        if let Some(mut filter) = self.status_filter.take() {
            filter.cleanup();
        }
    }
}

impl Drop for Executor {
    fn drop(&mut self) {
        self.terminate_utility();
        self.cleanup();
    }
}

/// Get the basename of a path
pub fn basename(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basename() {
        assert_eq!(basename("/usr/bin/awk"), "awk");
        assert_eq!(basename("awk"), "awk");
        assert_eq!(basename("/usr/bin/"), "");
    }
}
