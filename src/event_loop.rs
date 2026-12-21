use std::fs;
use std::time::Duration;

use crate::config::Config;
use crate::data::{WatchFile, WatchList};
use crate::error::EntrError;
use crate::executor::Executor;
use crate::input::compare_dir_contents;
use crate::signals::{SignalAction, SignalHandler};
use crate::terminal::TerminalManager;
use crate::watcher::{FileEvent, FileWatcher};

/// The main event loop for entr
pub struct EventLoop {
    watcher: Box<dyn FileWatcher>,
    config: Config,
    watch_list: WatchList,
    executor: Executor,
    signal_handler: SignalHandler,
    terminal: TerminalManager,

    // State
    leading_edge: Option<WatchFile>,
    leading_edge_set: bool,
    reopen_only: bool,
    collate_only: bool,
    do_exec: bool,
    dir_modified: usize,
}

impl EventLoop {
    pub fn new(
        watcher: Box<dyn FileWatcher>,
        config: Config,
        watch_list: WatchList,
        executor: Executor,
        signal_handler: SignalHandler,
        terminal: TerminalManager,
    ) -> Self {
        let reopen_only = !config.aggressive;

        Self {
            watcher,
            config,
            watch_list,
            executor,
            signal_handler,
            terminal,
            leading_edge: None,
            leading_edge_set: false,
            reopen_only,
            collate_only: false,
            do_exec: false,
            dir_modified: 0,
        }
    }

    /// Run the event loop
    pub fn run(&mut self, argv: &[String]) -> Result<(), EntrError> {
        // Set leading_edge default to first file
        self.leading_edge = self.watch_list.first().cloned();

        // Execute immediately unless -p
        if !self.config.postpone {
            if let Some(leading_edge) = self.leading_edge.clone() {
                self.executor.run_utility(argv, &leading_edge)?;
            }
        }

        // Main loop
        loop {
            // Check for signals
            match self.signal_handler.handle_signals() {
                SignalAction::Exit => {
                    self.handle_exit();
                    return Ok(());
                }
                SignalAction::ChildExited => {
                    self.executor.reap_child();
                }
                SignalAction::None => {}
            }

            // Poll with a bounded timeout so queued signals and keyboard input
            // are noticed even when no file events arrive. The wait itself uses
            // recv_timeout, so this does not spin.
            let blocking = !(self.reopen_only || self.collate_only);
            let timeout = if blocking {
                Some(Duration::from_millis(20))
            } else {
                Some(Duration::from_millis(1))
            };

            // Toggle terminal to raw mode before waiting (matches C: tcsetattr to character_tty)
            if !self.config.noninteractive {
                let _ = self.terminal.enable_raw_mode();
            }

            // Wait for events
            let events = self.watcher.poll_events(timeout)?;

            // Process keyboard input BEFORE restoring canonical mode (matches C: read while ICANON off)
            if !self.config.noninteractive && self.terminal.is_interactive() {
                if let Some(c) = self.terminal.read_key()? {
                    match c {
                        ' ' => self.do_exec = true,
                        'q' => unsafe {
                            libc::kill(libc::getpid(), libc::SIGINT);
                        },
                        _ => {}
                    }
                }
            }

            // Toggle terminal back to canonical mode (matches C: tcsetattr to canonical_tty)
            if !self.config.noninteractive {
                let _ = self.terminal.disable_raw_mode();
            }

            // Reset dir_modified on blocking (non-collate, non-reopen) iterations
            // Matches C: dir_modified = 0 in the else branch of the timeout check
            if blocking {
                self.dir_modified = 0;
            }

            // Process directory modifications
            let mut file_events = Vec::new();

            for event in &events {
                // Find the matching watch file
                let watch_file = self.watch_list.find_by_path(&event.path);

                if let Some(watch_file) = watch_file {
                    if watch_file.is_dir
                        && compare_dir_contents(
                            &watch_file.path,
                            watch_file.file_count,
                            self.config.dirwatch,
                        )
                    {
                        self.dir_modified += 1;
                    }
                }

                file_events.push(event.clone());
            }

            // Process file reopen (delete/rename)
            self.collate_only = false;
            for event in &file_events {
                if event.events.contains(&FileEvent::Delete)
                    || event.events.contains(&FileEvent::Rename)
                {
                    // Find and reopen the file
                    if let Some(watch_file) = self.watch_list.find_by_path(&event.path) {
                        let _ = self.watcher.reopen(watch_file);
                    }
                    self.collate_only = true;
                }
            }

            // Reset reopen_only FIRST (matches C: reopen_only check before attribute/write processing)
            if self.reopen_only {
                self.reopen_only = false;
                continue;
            }

            // Process remaining events (attribute/write — runs even when collate_only is set,
            // matching C where the collate_only gate is AFTER event processing, not before)
            // This ensures write events that co-arrive with delete/rename are not lost.
            for event in &file_events {
                // Get file info first to avoid borrow checker issues
                let (is_dir, file_path, file_mode) = {
                    match self.watch_list.find_by_path(&event.path) {
                        Some(wf) => (wf.is_dir, wf.path.clone(), wf.mode),
                        None => continue,
                    }
                };

                // Skip directory events if no directory modifications
                if is_dir && self.dir_modified == 0 {
                    continue;
                }

                // Check for write/delete/rename/truncate events
                if event.events.iter().any(|e| {
                    matches!(
                        e,
                        FileEvent::Delete
                            | FileEvent::Write
                            | FileEvent::Rename
                            | FileEvent::Truncate
                    )
                }) {
                    // Skip directory events in restart mode
                    if self.dir_modified > 0 && self.config.restart {
                        continue;
                    }
                    self.do_exec = true;
                }

                // Check for attribute changes on regular files
                if event.events.contains(&FileEvent::Attrib) && !is_dir {
                    if let Ok(metadata) = fs::metadata(&file_path) {
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::MetadataExt;
                            if let Some(watch_file) = self.watch_list.find_by_path_mut(&event.path)
                            {
                                if watch_file.mode != metadata.mode() {
                                    self.do_exec = true;
                                    watch_file.mode = metadata.mode();
                                }
                                if watch_file.ino != metadata.ino() {
                                    self.do_exec = true;
                                    watch_file.ino = metadata.ino();
                                }
                            }
                        }
                    }
                } else if event.events.contains(&FileEvent::Attrib) {
                    continue;
                }

                // Set leading edge
                if !self.leading_edge_set && !is_dir && self.do_exec {
                    self.leading_edge = Some(WatchFile {
                        path: file_path.clone(),
                        fd: None,
                        is_dir,
                        is_symlink: false,
                        file_count: 0,
                        #[cfg(unix)]
                        mode: file_mode,
                        #[cfg(unix)]
                        ino: 0,
                    });
                    self.leading_edge_set = true;
                }

                // EV_TRACE support
                if std::env::var("EV_TRACE").is_ok() {
                    eprintln!(
                        "fflags: 0x{:x} {} {:o} {}",
                        event_to_fflags(&event.events),
                        if is_dir { "d" } else { "r" },
                        file_mode,
                        file_path.display()
                    );
                }
            }

            // Check collate_only AFTER attribute/write processing (matches C phase order).
            // In C, the collate_only gate is after both delete/rename AND attribute/write processing,
            // so write events that co-arrive with delete/rename set do_exec before this gate is reached.
            if self.collate_only {
                continue;
            }

            // Execute utility if changes detected
            if self.do_exec {
                self.do_exec = false;

                if let Some(leading_edge) = self.leading_edge.clone() {
                    self.executor.run_utility(argv, &leading_edge)?;
                }

                if !self.config.aggressive {
                    self.reopen_only = true;
                }

                self.leading_edge_set = false;
            }

            // Handle directory modifications
            if self.dir_modified > 0 {
                self.executor.terminate_utility();
                return Err(EntrError::DirectoryAltered);
            }
        }
    }

    /// Handle exit signals
    fn handle_exit(&mut self) {
        // Restore terminal
        if !self.config.noninteractive {
            let _ = self.terminal.disable_raw_mode();
        }

        // Terminate child
        self.executor.terminate_utility();

        // Clean up status filter
        self.executor.cleanup();
    }
}

/// Convert FileEvent list to fflags for EV_TRACE
fn event_to_fflags(events: &[FileEvent]) -> u32 {
    let mut fflags = 0u32;
    for event in events {
        match event {
            FileEvent::Delete => fflags |= 0x01,   // NOTE_DELETE
            FileEvent::Write => fflags |= 0x02,    // NOTE_WRITE
            FileEvent::Rename => fflags |= 0x04,   // NOTE_RENAME
            FileEvent::Truncate => fflags |= 0x08, // NOTE_TRUNCATE
            FileEvent::Attrib => fflags |= 0x10,   // NOTE_ATTRIB
        }
    }
    fflags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_event_to_fflags() {
        assert_eq!(event_to_fflags(&[FileEvent::Delete]), 0x01);
        assert_eq!(event_to_fflags(&[FileEvent::Write]), 0x02);
        assert_eq!(
            event_to_fflags(&[FileEvent::Delete, FileEvent::Write]),
            0x03
        );
    }
}
