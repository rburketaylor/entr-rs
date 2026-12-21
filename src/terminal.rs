use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::io::AsRawFd;

use crate::error::EntrError;

/// Terminal manager for handling TTY operations
pub struct TerminalManager {
    /// Whether we're in raw mode
    raw_mode: bool,
    /// Whether we're in interactive mode
    interactive: bool,
    /// Controlling terminal for keyboard input (interactive mode only)
    tty: Option<File>,
}

impl TerminalManager {
    pub fn new(interactive: bool) -> Self {
        let tty = if interactive {
            OpenOptions::new()
                .read(true)
                .write(true)
                .open("/dev/tty")
                .ok()
        } else {
            None
        };
        Self {
            raw_mode: false,
            interactive,
            tty,
        }
    }

    fn tty_fd(&self) -> Option<i32> {
        self.tty.as_ref().map(|f| f.as_raw_fd())
    }

    /// Enable raw mode for single-key input
    pub fn enable_raw_mode(&mut self) -> Result<(), EntrError> {
        if !self.interactive || self.raw_mode {
            return Ok(());
        }

        #[cfg(unix)]
        {
            let fd = self.tty_fd().ok_or(EntrError::TerminalAttributesFailed)?;

            unsafe {
                let mut termios: libc::termios = std::mem::zeroed();
                if libc::tcgetattr(fd, &mut termios) == -1 {
                    return Err(EntrError::TerminalAttributesFailed);
                }

                // Disable ICANON and ECHO (like C code)
                termios.c_lflag &= !(libc::ICANON | libc::ECHO);

                if libc::tcsetattr(fd, libc::TCSADRAIN, &termios) == -1 {
                    return Err(EntrError::TerminalError(
                        "Failed to set terminal attributes".into(),
                    ));
                }
            }

            self.raw_mode = true;
        }

        Ok(())
    }

    /// Disable raw mode and restore terminal
    pub fn disable_raw_mode(&mut self) -> Result<(), EntrError> {
        if !self.raw_mode {
            return Ok(());
        }

        #[cfg(unix)]
        {
            let fd = match self.tty_fd() {
                Some(fd) => fd,
                None => {
                    self.raw_mode = false;
                    return Ok(());
                }
            };

            unsafe {
                let mut termios: libc::termios = std::mem::zeroed();
                if libc::tcgetattr(fd, &mut termios) == -1 {
                    return Err(EntrError::TerminalAttributesFailed);
                }

                // Re-enable ICANON and ECHO
                termios.c_lflag |= libc::ICANON | libc::ECHO;

                if libc::tcsetattr(fd, libc::TCSADRAIN, &termios) == -1 {
                    return Err(EntrError::TerminalError(
                        "Failed to restore terminal attributes".into(),
                    ));
                }
            }

            self.raw_mode = false;
        }

        Ok(())
    }

    /// Read a single key (non-blocking)
    pub fn read_key(&self) -> Result<Option<char>, EntrError> {
        if !self.interactive {
            return Ok(None);
        }

        #[cfg(unix)]
        {
            let fd = match self.tty_fd() {
                Some(fd) => fd,
                None => return Ok(None),
            };

            unsafe {
                // Set non-blocking
                let flags = libc::fcntl(fd, libc::F_GETFL);
                libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);

                let mut buf = [0u8; 1];
                let n = libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, 1);

                // Restore blocking
                libc::fcntl(fd, libc::F_SETFL, flags);

                if n > 0 {
                    return Ok(Some(buf[0] as char));
                }
            }
        }

        Ok(None)
    }

    /// Check if we're in interactive mode
    pub fn is_interactive(&self) -> bool {
        self.interactive
    }
}

impl Drop for TerminalManager {
    fn drop(&mut self) {
        let _ = self.disable_raw_mode();
    }
}

/// Check if stdin is a TTY
pub fn is_tty() -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::isatty(libc::STDIN_FILENO) != 0 }
    }
    #[cfg(not(unix))]
    {
        false
    }
}

/// Clear the screen
pub fn clear_screen(level: u8) {
    match level {
        1 => {
            print!("\x1b[2J\x1b[H");
        }
        2 => {
            print!("\x1b[2J\x1b[3J\x1b[H");
        }
        _ => {}
    }
    io::stdout().flush().ok();
}

/// Check if we should follow symlinks
pub fn should_follow_symlinks() -> bool {
    std::env::var("ENTR_FOLLOW_SYMLINK").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_terminal_manager_creation() {
        let tm = TerminalManager::new(true);
        assert!(tm.is_interactive());

        let tm = TerminalManager::new(false);
        assert!(!tm.is_interactive());
    }

    #[test]
    fn test_should_follow_symlinks() {
        std::env::remove_var("ENTR_FOLLOW_SYMLINK");
        assert!(!should_follow_symlinks());

        std::env::set_var("ENTR_FOLLOW_SYMLINK", "1");
        assert!(should_follow_symlinks());
        std::env::remove_var("ENTR_FOLLOW_SYMLINK");
    }
}
