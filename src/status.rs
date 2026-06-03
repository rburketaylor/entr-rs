use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use crate::error::EntrError;

/// Status filter using awk
pub struct StatusFilter {
    child: Child,
    #[allow(dead_code)]
    safe_mode: bool,
}

impl StatusFilter {
    pub fn new(safe: u8) -> Result<Self, EntrError> {
        let script_path = get_status_script_path()?;

        // Create default script if it doesn't exist
        create_default_script(&script_path)?;

        // Build awk command
        let mut cmd = Command::new("/usr/bin/awk");
        cmd.arg("-F").arg("|").arg("-f").arg(&script_path);

        // Add safety flag
        if safe < 2 {
            #[cfg(target_os = "linux")]
            cmd.arg("-S");

            #[cfg(not(target_os = "linux"))]
            cmd.arg("-safe");
        }

        let child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| EntrError::ExecFailed(e.to_string()))?;

        Ok(Self {
            child,
            safe_mode: safe < 2,
        })
    }

    /// Write to the awk process
    pub fn write(&mut self, input: &str) -> Result<(), EntrError> {
        if let Some(ref mut stdin) = self.child.stdin {
            stdin
                .write_all(input.as_bytes())
                .map_err(EntrError::IoError)?;
        }
        Ok(())
    }

    /// Clean up the awk process
    pub fn cleanup(&mut self) {
        // Close stdin
        self.child.stdin.take();
        // Kill the process
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for StatusFilter {
    fn drop(&mut self) {
        self.cleanup();
    }
}

/// Get the path to the status script
fn get_status_script_path() -> Result<PathBuf, EntrError> {
    if let Ok(path) = std::env::var("ENTR_STATUS_SCRIPT") {
        if !path.is_empty() {
            return Ok(PathBuf::from(path));
        }
    }

    let home = std::env::var("HOME").unwrap_or_else(|_| {
        // Try to get from passwd
        unsafe {
            let pw = libc::getpwuid(libc::getuid());
            if !pw.is_null() {
                let pw_dir = (*pw).pw_dir;
                if !pw_dir.is_null() {
                    return std::ffi::CStr::from_ptr(pw_dir)
                        .to_string_lossy()
                        .into_owned();
                }
            }
        }
        "/tmp".to_string()
    });

    Ok(PathBuf::from(home).join(".entr/status.awk"))
}

/// Create the default status script if it doesn't exist
fn create_default_script(path: &PathBuf) -> Result<(), EntrError> {
    if path.exists() {
        return Ok(());
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(EntrError::IoError)?;
    }

    let content = "# http://eradman.com/entrproject/status-filters.html\n\
                   /^signal/ { print $3, \"terminated by signal\", $2; }\n\
                   /^exit/ { print $3, \"returned exit code\", $2; }\n";

    fs::write(path, content).map_err(EntrError::IoError)?;

    println!("entr: created '{}'", path.display());

    Ok(())
}

/// End the log filter (close pipe and kill process)
pub fn end_log_filter(status_pid: Option<u32>) {
    if let Some(pid) = status_pid {
        unsafe {
            libc::kill(pid as i32, libc::SIGKILL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_status_script_path() {
        std::env::remove_var("ENTR_STATUS_SCRIPT");
        let path = get_status_script_path().unwrap();
        assert!(path.ends_with(".entr/status.awk"));
    }

    #[test]
    fn test_get_status_script_path_custom() {
        std::env::set_var("ENTR_STATUS_SCRIPT", "/tmp/custom.awk");
        let path = get_status_script_path().unwrap();
        assert_eq!(path, PathBuf::from("/tmp/custom.awk"));
        std::env::remove_var("ENTR_STATUS_SCRIPT");
    }
}
