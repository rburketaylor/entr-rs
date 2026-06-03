use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use notify::{event::ModifyKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::data::WatchFile;
use crate::error::EntrError;

/// Events that can occur on watched files
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileEvent {
    /// File was deleted
    Delete,
    /// File was written to
    Write,
    /// File was renamed
    Rename,
    /// File was truncated
    Truncate,
    /// File attributes changed
    Attrib,
}

/// A watch event with associated file information
#[derive(Debug, Clone)]
pub struct WatchEvent {
    /// The path that triggered the event
    pub path: PathBuf,
    /// The events that occurred
    pub events: Vec<FileEvent>,
}

/// Trait for file watching implementations
pub trait FileWatcher {
    /// Start watching a file
    fn watch(&mut self, file: &WatchFile) -> Result<(), EntrError>;

    /// Stop watching a file
    fn unwatch(&mut self, file: &WatchFile) -> Result<(), EntrError>;

    /// Poll for events with optional timeout
    fn poll_events(&mut self, timeout: Option<Duration>) -> Result<Vec<WatchEvent>, EntrError>;

    /// Reopen a file (after delete/rename)
    fn reopen(&mut self, file: &WatchFile) -> Result<(), EntrError>;
}

/// Implementation using the notify crate
pub struct NotifyFileWatcher {
    watcher: RecommendedWatcher,
    rx: mpsc::Receiver<Result<Event, notify::Error>>,
    watched_paths: HashMap<PathBuf, bool>, // path -> is_dir
}

impl NotifyFileWatcher {
    pub fn new() -> Result<Self, EntrError> {
        let (tx, rx) = mpsc::channel();

        let watcher = RecommendedWatcher::new(
            move |res: Result<Event, notify::Error>| {
                let _ = tx.send(res);
            },
            notify::Config::default(),
        )
        .map_err(|e| EntrError::KqueueFailed(e.to_string()))?;

        Ok(Self {
            watcher,
            rx,
            watched_paths: HashMap::new(),
        })
    }
}

impl FileWatcher for NotifyFileWatcher {
    fn watch(&mut self, file: &WatchFile) -> Result<(), EntrError> {
        let mode = if file.is_dir {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };

        self.watcher
            .watch(&file.path, mode)
            .map_err(|e| EntrError::EventRegistrationFailed(e.to_string()))?;

        self.watched_paths.insert(file.path.clone(), file.is_dir);
        Ok(())
    }

    fn unwatch(&mut self, file: &WatchFile) -> Result<(), EntrError> {
        self.watcher
            .unwatch(&file.path)
            .map_err(|e| EntrError::EventRegistrationFailed(e.to_string()))?;

        self.watched_paths.remove(&file.path);
        Ok(())
    }

    fn poll_events(&mut self, timeout: Option<Duration>) -> Result<Vec<WatchEvent>, EntrError> {
        let mut events = Vec::new();
        let deadline = timeout.map(|t| Instant::now() + t);

        loop {
            match self.rx.try_recv() {
                Ok(Ok(event)) => {
                    let file_events = convert_event(&event);
                    events.extend(file_events);
                }
                Ok(Err(e)) => {
                    log::warn!("Watch error: {}", e);
                }
                Err(mpsc::TryRecvError::Empty) => {
                    if let Some(deadline) = deadline {
                        if Instant::now() >= deadline {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    } else if !events.is_empty() {
                        break;
                    } else {
                        // Blocking wait for first event
                        match self.rx.recv() {
                            Ok(Ok(event)) => {
                                let file_events = convert_event(&event);
                                events.extend(file_events);
                                break;
                            }
                            Ok(Err(e)) => {
                                log::warn!("Watch error: {}", e);
                            }
                            Err(_) => break,
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    break;
                }
            }
        }

        Ok(events)
    }

    fn reopen(&mut self, file: &WatchFile) -> Result<(), EntrError> {
        // Unwatch and re-watch the file
        let _ = self.watcher.unwatch(&file.path);
        self.watched_paths.remove(&file.path);

        // Wait a bit for the file to reappear
        std::thread::sleep(Duration::from_millis(100));

        // Try to re-watch
        let mode = if file.is_dir {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };

        self.watcher
            .watch(&file.path, mode)
            .map_err(|e| EntrError::EventRegistrationFailed(e.to_string()))?;

        self.watched_paths.insert(file.path.clone(), file.is_dir);
        Ok(())
    }
}

/// Convert notify events to our FileEvent types
fn convert_event(event: &Event) -> Vec<WatchEvent> {
    let mut file_events = Vec::new();

    for path in &event.paths {
        let events = match &event.kind {
            EventKind::Create(_) => vec![FileEvent::Write],
            EventKind::Modify(ModifyKind::Name(_)) => vec![FileEvent::Rename],
            EventKind::Modify(_) => vec![FileEvent::Write],
            EventKind::Remove(_) => vec![FileEvent::Delete],
            EventKind::Access(_) => vec![FileEvent::Attrib],
            _ => continue,
        };

        file_events.push(WatchEvent {
            path: path.clone(),
            events,
        });
    }

    file_events
}

/// Create a new file watcher
pub fn create_watcher() -> Result<Box<dyn FileWatcher>, EntrError> {
    Ok(Box::new(NotifyFileWatcher::new()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use tempfile::tempdir;

    #[test]
    fn test_watcher_creation() {
        let watcher = create_watcher();
        assert!(watcher.is_ok());
    }

    #[test]
    fn test_watcher_watch_file() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.txt");
        File::create(&file_path).unwrap();

        let metadata = std::fs::metadata(&file_path).unwrap();
        let watch_file = WatchFile::new(file_path, &metadata);

        let mut watcher = create_watcher().unwrap();
        assert!(watcher.watch(&watch_file).is_ok());
    }
}
