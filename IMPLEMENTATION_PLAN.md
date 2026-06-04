# entr-rs: Subagent-Driven Implementation Plan

**Version**: 1.0  
**Date**: June 3, 2026  
**Target**: Complete Rust port of entr v5.8  

---

## Table of Contents

1. [Executive Summary](#1-executive-summary)
2. [Implementation Philosophy](#2-implementation-philosophy)
3. [Phase Overview](#3-phase-overview)
4. [Phase 1: Project Foundation](#4-phase-1-project-foundation)
5. [Phase 2: Core Data Structures](#5-phase-2-core-data-structures)
6. [Phase 3: Input Processing](#6-phase-3-input-processing)
7. [Phase 4: File Watching Abstraction](#7-phase-4-file-watching-abstraction)
8. [Phase 5: Event Loop](#8-phase-5-event-loop)
9. [Phase 6: Command Execution](#9-phase-6-command-execution)
10. [Phase 7: Signal Handling](#10-phase-7-signal-handling)
11. [Phase 8: Terminal Management](#11-phase-8-terminal-management)
12. [Phase 9: Status Filter](#12-phase-9-status-filter)
13. [Phase 10: CLI & Integration](#13-phase-10-cli--integration)
14. [Phase 11: Testing](#14-phase-11-testing)
15. [Phase 12: Polish & Release](#15-phase-12-polish--release)
16. [Subagent Coordination Matrix](#16-subagent-coordination-matrix)
17. [Risk Mitigation](#17-risk-mitigation)
18. [Success Criteria](#18-success-criteria)

---

## 1. Executive Summary

This document describes a subagent-driven implementation strategy for porting `entr` (Event Notify Test Runner) from C to Rust. The implementation is divided into 12 phases, each designed to be executed by specialized subagents working in parallel where possible.

### Key Improvements Over C Implementation

| Area | C (Original) | Rust (Target) |
|------|--------------|---------------|
| Memory Safety | Manual malloc/calloc/free | Ownership system |
| File Watching | Platform-specific (kqueue/inotify) | `notify` crate abstraction |
| Signal Handling | Raw signal handlers | `signal-hook` or event-based |
| Terminal Control | Manual termios | `crossterm` crate |
| Error Handling | err/errx/warn | Result<T, E> + anyhow/thiserror |
| Build System | Makefiles per platform | Cargo (cross-platform) |
| Testing | bash system_test.sh | Rust test framework + integration tests |

### Target Metrics

- **Code Size**: ~1,500-2,000 lines of Rust (vs 1,451 lines of C)
- **Dependencies**: Minimal (notify, crossterm, signal-hook, clap)
- **Platforms**: Linux, macOS, FreeBSD, OpenBSD (primary), Windows (future)
- **Performance**: Equivalent or better (no polling, efficient event batching)

---

## 2. Implementation Philosophy

### 2.1 Subagent Specialization

Each subagent focuses on a single concern:

| Agent Name | Responsibility | Expertise |
|------------|---------------|-----------|
| `foundation-agent` | Project setup, CI, types | Cargo, project structure |
| `data-agent` | Core data structures | Rust types, serialization |
| `input-agent` | STDIN parsing, file validation | IO, path handling |
| `watcher-agent` | File watching abstraction | notify crate, platform APIs |
| `eventloop-agent` | Main event loop | async, state machines |
| `executor-agent` | Command execution | process management |
| `signal-agent` | Signal handling | signal-hook, POSIX signals |
| `terminal-agent` | TTY management | crossterm, termios |
| `status-agent` | Status filter subsystem | awk integration, IPC |
| `cli-agent` | CLI parsing, integration | clap, argument handling |
| `test-agent` | Test suite | integration tests, benchmarks |
| `docs-agent` | Documentation | man pages, README |

### 2.2 Dependency Graph

```
                    ┌─────────────────┐
                    │ foundation-agent │
                    └────────┬────────┘
                             │
              ┌──────────────┼──────────────┐
              │              │              │
              ▼              ▼              ▼
        ┌─────────┐   ┌─────────┐   ┌─────────┐
        │data-agent│   │input-agent│  │cli-agent│
        └────┬────┘   └────┬────┘   └────┬────┘
             │              │              │
             └──────────────┼──────────────┘
                            │
                            ▼
                    ┌───────────────┐
                    │ watcher-agent │
                    └───────┬───────┘
                            │
         ┌──────────────────┼──────────────────┐
         │                  │                  │
         ▼                  ▼                  ▼
  ┌─────────────┐   ┌─────────────┐   ┌─────────────┐
  │eventloop-agent│ │signal-agent │   │terminal-agent│
  └──────┬──────┘   └──────┬──────┘   └──────┬──────┘
         │                  │                  │
         └──────────────────┼──────────────────┘
                            │
                            ▼
                    ┌───────────────┐
                    │ executor-agent│
                    └───────┬───────┘
                            │
                            ▼
                    ┌───────────────┐
                    │  status-agent │
                    └───────┬───────┘
                            │
                            ▼
                    ┌───────────────┐
                    │   test-agent  │
                    └───────┬───────┘
                            │
                            ▼
                    ┌───────────────┐
                    │  docs-agent   │
                    └───────────────┘
```

### 2.3 Parallel Execution Strategy

Phases with no dependencies can run concurrently:

- **Parallel Group 1**: foundation-agent
- **Parallel Group 2**: data-agent, input-agent, cli-agent
- **Parallel Group 3**: watcher-agent (depends on data-agent)
- **Parallel Group 4**: eventloop-agent, signal-agent, terminal-agent (depends on watcher-agent)
- **Parallel Group 5**: executor-agent (depends on eventloop-agent)
- **Parallel Group 6**: status-agent (depends on executor-agent)
- **Parallel Group 7**: test-agent, docs-agent (depends on all above)

---

## 3. Phase Overview

| Phase | Agent(s) | Description | Dependencies | Estimated Effort |
|-------|----------|-------------|--------------|------------------|
| 1 | foundation-agent | Project scaffolding, CI, tooling | None | Small |
| 2 | data-agent | Core types (WatchFile, Config, etc.) | Phase 1 | Small |
| 3 | input-agent | STDIN parsing, file validation | Phase 1 | Medium |
| 4 | watcher-agent | File watching abstraction | Phase 2 | Large |
| 5 | eventloop-agent | Main event loop with debouncing | Phase 4 | Large |
| 6 | executor-agent | Command execution, process groups | Phase 5 | Medium |
| 7 | signal-agent | Signal handling (SIGINT, SIGCHLD, etc.) | Phase 5 | Medium |
| 8 | terminal-agent | TTY management, keyboard input | Phase 5 | Medium |
| 9 | status-agent | Status filter (-x) with awk | Phase 6 | Medium |
| 10 | cli-agent | CLI parsing, option validation | Phases 2-9 | Medium |
| 11 | test-agent | Integration test suite | All phases | Large |
| 12 | docs-agent | Man page, README, examples | All phases | Small |

---

## 4. Phase 1: Project Foundation

**Agent**: `foundation-agent`  
**Dependencies**: None  
**Estimated Lines**: ~200  

### 4.1 Tasks

1. **Initialize Cargo project**
   ```toml
   [package]
   name = "entr-rs"
   version = "0.1.0"
   edition = "2021"
   authors = ["Your Name"]
   description = "Event Notify Test Runner - Rust implementation"
   license = "ISC"
   ```

2. **Define core dependencies**
   ```toml
   [dependencies]
   # File watching
   notify = "6.0"           # Cross-platform file watching
   notify-debouncer-mini = "0.4"  # Debouncing support
   
   # CLI
   clap = { version = "4.4", features = ["derive"] }
   
   # Terminal handling
   crossterm = "0.27"
   
   # Signal handling
   signal-hook = "0.3"
   
   # Error handling
   anyhow = "1.0"
   thiserror = "1.0"
   
   # Logging (for EV_TRACE equivalent)
   env_logger = "0.10"
   log = "0.4"
   
   # Path utilities
   path-clean = "1.0"
   ```

   **⚠️ Note**: Check for latest versions at implementation time:
   - `clap`: current is 4.5+
   - `crossterm`: current is 0.28+
   - `env_logger`: current is 0.11+

3. **Setup project structure**
   ```
   entr-rs/
   ├── Cargo.toml
   ├── src/
   │   ├── main.rs
   │   ├── lib.rs
   │   ├── cli.rs
   │   ├── config.rs
   │   ├── data.rs
   │   ├── input.rs
   │   ├── watcher.rs
   │   ├── event_loop.rs
   │   ├── executor.rs
   │   ├── signals.rs
   │   ├── terminal.rs
   │   ├── status.rs
   │   └── error.rs
   ├── tests/
   │   ├── integration/
   │   │   ├── mod.rs
   │   │   ├── file_tests.rs
   │   │   ├── option_tests.rs
   │   │   └── terminal_tests.rs
   │   └── common/
   │       └── mod.rs
   ├── benches/
   │   └── event_processing.rs
   └── examples/
       └── basic_usage.rs
   ```

4. **Configure CI/CD** (GitHub Actions)
   - Matrix: Linux (ubuntu-latest), macOS (macos-latest), FreeBSD
   - Tests: `cargo test`, `cargo clippy`, `cargo fmt --check`
   - Release: Cross-compile with `cross`

5. **Define error types** (`src/error.rs`)
   ```rust
   use thiserror::Error;
   
   #[derive(Error, Debug)]
   pub enum EntrError {
       #[error("No regular files to watch")]
       NoFiles,
       
       #[error("Too many files listed; limit is {limit}")]
       TooManyFiles { limit: usize },
       
       #[error("-r and -x may not be combined")]
       RestartAndStatusConflict,
       
       #[error("-s requires commands to be formatted as a single argument")]
       ShellRequiresSingleArg,
       
       #[error("Unable to stat '{path}': {source}")]
       StatFailed { path: String, source: std::io::Error },
       
       #[error("Cannot create kqueue: {0}")]
       KqueueFailed(String),
       
       #[error("Failed to register event: {0}")]
       EventRegistrationFailed(String),
       
       #[error("Cannot fork: {0}")]
       ForkFailed(String),
       
       #[error("exec failed: {0}")]
       ExecFailed(String),
       
       #[error("Terminal error: {0}")]
       TerminalError(String),
       
       #[error("unrecognized signal: {0} <> (HUP, INT, QUIT, TERM, USR1, USR2)")]
       UnrecognizedSignal(String),
   }
   ```

### 4.2 Deliverables

- [x] Cargo.toml with all dependencies
- [x] Project directory structure
- [x] Error type definitions
- [x] CI/CD configuration
- [x] Basic README.md

### 4.3 Validation

```bash
cargo check
cargo clippy
cargo test  # Empty tests pass
```

---

## 5. Phase 2: Core Data Structures

**Agent**: `data-agent`  
**Dependencies**: Phase 1  
**Estimated Lines**: ~300  

### 5.1 Tasks

1. **Define WatchFile struct** (`src/data.rs`)

   **⚠️ Portability note**: `metadata.mode()` and `metadata.ino()` require `std::os::unix::fs::MetadataExt` and won't compile on Windows. Use `#[cfg(unix)]` or implement a platform-agnostic alternative.

   ```rust
   use std::path::PathBuf;
   #[cfg(unix)]
   use std::os::unix::fs::MetadataExt;
   
   #[derive(Debug, Clone)]
   pub struct WatchFile {
       /// Full file path
       pub path: PathBuf,
       
       /// File descriptor (or inotify watch descriptor on Linux)
       pub fd: Option<i32>,
       
       /// Whether this is a directory
       pub is_dir: bool,
       
       /// Whether this is a symlink
       pub is_symlink: bool,
       
       /// Number of entries in directory (for dir comparison)
       pub file_count: usize,
       
       /// File mode (st_mode from stat)
       #[cfg(unix)]
       pub mode: u32,
       
       /// Inode number (st_ino from stat)
       #[cfg(unix)]
       pub ino: u64,
   }
   
   impl WatchFile {
       pub fn new(path: PathBuf, metadata: &std::fs::Metadata) -> Self {
           Self {
               path,
               fd: None,
               is_dir: metadata.is_dir(),
               is_symlink: metadata.file_type().is_symlink(),
               file_count: 0,
               #[cfg(unix)]
               mode: metadata.mode(),
               #[cfg(unix)]
               ino: metadata.ino(),
           }
       }
       
       pub fn update_metadata(&mut self, metadata: &std::fs::Metadata) {
           #[cfg(unix)]
           {
               self.mode = metadata.mode();
               self.ino = metadata.ino();
           }
       }
   }
   ```

2. **Define configuration** (`src/config.rs`)
   ```rust
   use std::path::PathBuf;
   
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
   ```

3. **Define event types** (`src/event.rs`)
   ```rust
   #[derive(Debug, Clone, PartialEq)]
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
   
   #[derive(Debug, Clone)]
   pub struct WatchEvent {
       /// The file that triggered the event
       pub file: WatchFile,
       
       /// The events that occurred
       pub events: Vec<FileEvent>,
   }
   ```

4. **Define watch list** (`src/watch_list.rs`)
   ```rust
   pub struct WatchList {
       files: Vec<WatchFile>,
       max_files: usize,
   }
   
   impl WatchList {
       pub fn new(max_files: usize) -> Self {
           Self {
               files: Vec::with_capacity(max_files),
               max_files,
           }
       }
       
       pub fn add(&mut self, file: WatchFile) -> Result<(), EntrError> {
           if self.files.len() >= self.max_files {
               return Err(EntrError::TooManyFiles { limit: self.max_files });
           }
           self.files.push(file);
           Ok(())
       }
       
       pub fn files(&self) -> &[WatchFile] {
           &self.files
       }
       
       pub fn len(&self) -> usize {
           self.files.len()
       }
       
       pub fn is_empty(&self) -> bool {
           self.files.is_empty()
       }
   }
   ```

### 5.2 Deliverables

- [x] `WatchFile` struct with all fields
- [x] `Config` struct with all options
- [x] `FileEvent` and `WatchEvent` types
- [x] `WatchList` collection type
- [x] Unit tests for all types

### 5.3 Validation

```bash
cargo test data::tests
```

---

## 6. Phase 3: Input Processing

**Agent**: `input-agent`  
**Dependencies**: Phase 1, Phase 2  
**Estimated Lines**: ~250  

### 6.1 Tasks

1. **Implement STDIN parsing** (`src/input.rs`)
   ```rust
   use std::io::{self, BufRead};
   use std::path::Path;
   use std::fs;
   
   /// Process input from STDIN, returning list of files to watch
   pub fn process_input(
       reader: impl BufRead,
       config: &Config,
   ) -> Result<WatchList, EntrError> {
       let open_max = get_open_max()?;
       let mut watch_list = WatchList::new(open_max);
       
       for line in reader.lines() {
           let line = line.map_err(|e| EntrError::IoError(e))?;
           let path = line.trim();
           
           if path.is_empty() {
               continue;
           }
           
           let metadata = if config.follow_symlinks {
               fs::metadata(path)
           } else {
               fs::symlink_metadata(path)
           };
           
           let metadata = match metadata {
               Ok(m) => m,
               Err(e) => {
                   eprintln!("entr: unable to stat '{}': {}", path, e);
                   continue;
               }
           };
           
           let path = Path::new(path).to_path_buf();
           
           if metadata.is_file() || metadata.file_type().is_symlink() {
               let mut file = WatchFile::new(path.clone(), &metadata);
               
               // Also watch parent directory if -d flag is set
               if config.dirwatch > 0 {
                   if let Some(parent) = path.parent() {
                       if !watch_list.files().iter().any(|f| f.path == parent) {
                           if let Ok(parent_meta) = fs::metadata(parent) {
                               let mut parent_file = WatchFile::new(
                                   parent.to_path_buf(), 
                                   &parent_meta
                               );
                               parent_file.is_dir = true;
                               parent_file.file_count = list_dir(
                                   parent, 
                                   config.dirwatch
                               );
                               watch_list.add(parent_file)?;
                           }
                       }
                   }
               }
               
               watch_list.add(file)?;
           } else if metadata.is_dir() {
               let mut file = WatchFile::new(path, &metadata);
               file.file_count = list_dir(&file.path, config.dirwatch);
               watch_list.add(file)?;
           }
       }
       
       if watch_list.is_empty() {
           return Err(EntrError::NoFiles);
       }
       
       Ok(watch_list)
   }
   
   /// Count entries in a directory
   pub fn list_dir(dir: &Path, dirwatch_level: u8) -> usize {
       let entries = match fs::read_dir(dir) {
           Ok(e) => e,
           Err(_) => return 0,
       };
       
       entries
           .filter_map(|e| e.ok())
           .filter(|e| {
               if dirwatch_level >= 2 {
                   true  // Include hidden files
               } else {
                   !e.file_name().to_string_lossy().starts_with('.')
               }
           })
           .count()
   }
   
   /// Get maximum number of open files
   fn get_open_max() -> Result<usize, EntrError> {
       #[cfg(target_os = "linux")]
       {
           // Try to read inotify limit
           let limit = std::fs::read_to_string(
               "/proc/sys/fs/inotify/max_user_watches"
           )
           .ok()
           .and_then(|s| s.trim().parse().ok())
           .unwrap_or(65536);
           
           Ok(limit)
       }
       
       #[cfg(target_os = "macos")]
       {
           // Use MAXFILESPERPROC or sysconf
           Ok(OPEN_MAX)
       }
       
       #[cfg(not(any(target_os = "linux", target_os = "macos")))]
       {
           Ok(libc::sysconf(libc::_SC_OPEN_MAX) as usize)
       }
   }
   ```

2. **Implement directory comparison** (`src/input.rs`)
   ```rust
   use std::time::Duration;
   use std::thread;
   
   /// Wait for directory contents to stabilize
   pub fn compare_dir_contents(
       dir: &Path, 
       expected_count: usize, 
       dirwatch_level: u8
   ) -> bool {
       let delay = Duration::from_millis(100);
       
       // Wait up to 0.5 seconds for directory to stabilize
       for _ in 0..5 {
           if list_dir(dir, dirwatch_level) == expected_count {
               return false;  // Stable
           }
           thread::sleep(delay);
       }
       
       true  // Still changing
   }
   ```

3. **Handle ENTR_FOLLOW_SYMLINK** (`src/input.rs`)
   ```rust
   /// Check if we should follow symlinks
   pub fn should_follow_symlinks() -> bool {
       std::env::var("ENTR_FOLLOW_SYMLINK").is_ok()
   }
   ```

### 6.2 Deliverables

- [x] `process_input()` function
- [x] `list_dir()` function
- [x] `compare_dir_contents()` function
- [x] `get_open_max()` platform abstraction
- [x] Unit tests for input parsing

### 6.3 Validation

```bash
cargo test input::tests
```

---

## 7. Phase 4: File Watching Abstraction

**Agent**: `watcher-agent`  
**Dependencies**: Phase 2  
**Estimated Lines**: ~400  

### 7.1 Design Decisions

**Use `notify` crate** for cross-platform file watching. This eliminates the entire `missing/` directory from the C implementation.

### 7.2 Tasks

1. **Define watcher trait** (`src/watcher/mod.rs`)

   **⚠️ Note**: `NotifyWatcher` contains `mpsc::Receiver` which is `!Sync`. The `Send` trait bound may need to be reconsidered or the watcher may need `Arc<Mutex<>>` wrapping.

   ```rust
   use std::path::Path;
   use crate::data::{WatchFile, WatchEvent};
   use crate::error::EntrError;
   
   pub trait FileWatcher: Send {
       /// Start watching a file
       fn watch(&mut self, file: &WatchFile) -> Result<(), EntrError>;
       
       /// Stop watching a file
       fn unwatch(&mut self, file: &WatchFile) -> Result<(), EntrError>;
       
       /// Wait for events with optional timeout
       fn poll_events(
           &mut self, 
           timeout: Option<Duration>
       ) -> Result<Vec<WatchEvent>, EntrError>;
       
       /// Reopen a file (after delete/rename)
       fn reopen(&mut self, file: &mut WatchFile) -> Result<(), EntrError>;
   }
   ```

2. **Implement notify-based watcher** (`src/watcher/notify.rs`)

   **⚠️ Note**: The `debounced` function does not exist in `notify-debouncer-mini`. Use `new_debouncer` or `Debouncer::new` instead. Also, the 50ms debounce interval is not equivalent to entr's 1ms timeout behavior.

   ```rust
   use notify::{Watcher, RecursiveMode, Event, EventKind};
   use notify_debouncer_mini::{new_debouncer, Debouncer};
   use std::collections::HashMap;
   use std::sync::mpsc;
   
   pub struct NotifyWatcher {
       watcher: Debouncer<notify::RecommendedWatcher>,
       rx: mpsc::Receiver<Result<Vec<notify_debouncer_mini::DebouncedEvent>, notify::Error>>,
       fd_to_path: HashMap<i32, PathBuf>,
   }
   
   impl NotifyWatcher {
       pub fn new() -> Result<Self, EntrError> {
           let (tx, rx) = mpsc::channel();
           
           let watcher = new_debouncer(
               Duration::from_millis(50),  // Debounce interval
               move |res| {
                   tx.send(res).ok();
               }
           ).map_err(|e| EntrError::KqueueFailed(e.to_string()))?;
           
           Ok(Self {
               watcher,
               rx,
               fd_to_path: HashMap::new(),
           })
       }
   }
   
   impl FileWatcher for NotifyWatcher {
       fn watch(&mut self, file: &WatchFile) -> Result<(), EntrError> {
           let mode = if file.is_dir {
               RecursiveMode::Recursive
           } else {
               RecursiveMode::NonRecursive
           };
           
           self.watcher.watch(&file.path, mode)
               .map_err(|e| EntrError::EventRegistrationFailed(e.to_string()))?;
           
           Ok(())
       }
       
       fn poll_events(
           &mut self, 
           timeout: Option<Duration>
       ) -> Result<Vec<WatchEvent>, EntrError> {
           let mut events = Vec::new();
           
           let deadline = timeout.map(|t| Instant::now() + t);
           
           loop {
               match self.rx.try_recv() {
                   Ok(Ok(event)) => {
                       let file_events = convert_event(event);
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
                           thread::sleep(Duration::from_millis(1));
                       } else if !events.is_empty() {
                           break;
                       }
                   }
                   Err(mpsc::TryRecvError::Disconnected) => {
                       break;
                   }
               }
           }
           
           Ok(events)
       }
   }
   ```

3. **Implement event conversion** (`src/watcher/convert.rs`)
   ```rust
   use notify::EventKind;
   
   pub fn convert_event(event: Event) -> Vec<WatchEvent> {
       let mut file_events = Vec::new();
       
       for path in event.paths {
           let events = match event.kind {
               EventKind::Create(_) => vec![FileEvent::Write],
               EventKind::Modify(_) => vec![FileEvent::Write],
               EventKind::Remove(_) => vec![FileEvent::Delete],
               EventKind::Rename(_) => vec![FileEvent::Rename],
               EventKind::Access(_) => vec![FileEvent::Attrib],
               _ => continue,
           };
           
           file_events.push(WatchEvent {
               path,
               events,
           });
       }
       
       file_events
   }
   ```

4. **Handle ENTR_INOTIFY_WORKAROUND** (`src/watcher/notify.rs`)
   ```rust
   fn should_use_inotify_workaround() -> bool {
       std::env::var("ENTR_INOTIFY_WORKAROUND").is_ok()
   }
   ```

### 7.3 Deliverables

- [x] `FileWatcher` trait
- [x] `NotifyWatcher` implementation
- [x] Event conversion logic
- [x] Platform-specific workarounds
- [x] Unit tests

### 7.4 Validation

```bash
cargo test watcher::tests
```

---

## 8. Phase 5: Event Loop

**Agent**: `eventloop-agent`  
**Dependencies**: Phase 4  
**Estimated Lines**: ~500  

### 8.1 Design

The event loop is the core of entr. It must handle:

1. **leading_edge**: First file that changed
2. **reopen_only**: Events requiring file reopen (always processed)
3. **collate_only**: Events indicating more events likely (short timeout)
4. **do_exec**: Delay execution until all events processed
5. **dir_modified**: Count of changed files in watched directories

### 8.2 Tasks

1. **Define event loop state** (`src/event_loop.rs`)
   ```rust
   pub struct EventLoop {
       watcher: Box<dyn FileWatcher>,
       config: Config,
       watch_list: WatchList,
       executor: Executor,
       
       // State
       leading_edge: Option<WatchFile>,
       leading_edge_set: bool,
       reopen_only: bool,
       collate_only: bool,
       do_exec: bool,
       dir_modified: usize,
       child_status: Option<i32>,
   }
   ```

2. **Implement main loop** (`src/event_loop.rs`)
   ```rust
   impl EventLoop {
       pub fn run(&mut self, argv: &[String]) -> Result<(), EntrError> {
           // Set leading_edge default
           self.leading_edge = self.watch_list.files().first().cloned();
           
           // Execute immediately unless -p
           if !self.config.postpone {
               self.run_utility(argv)?;
           }
           
           // Main loop
           loop {
               // Set timeout based on state
               let timeout = if self.reopen_only || self.collate_only {
                   Some(Duration::from_millis(1))  // Short timeout
               } else {
                   None  // Blocking
               };
               
               // Wait for events
               let events = self.watcher.poll_events(timeout)?;
               
               // Process keyboard input (if interactive)
               if !self.config.noninteractive {
                   if let Some(key) = self.read_key()? {
                       match key {
                           ' ' => self.do_exec = true,
                           'q' => {
                               // Send SIGINT to self
                               unsafe { libc::kill(libc::getpid(), libc::SIGINT); }
                           }
                           _ => {}
                       }
                   }
               }
               
               // Process directory modifications
               let mut dir_events = Vec::new();
               let mut file_events = Vec::new();
               
               for event in &events {
                   if event.file.is_dir {
                       if compare_dir_contents(
                           &event.file.path,
                           event.file.file_count,
                           self.config.dirwatch
                       ) {
                           dir_events.push(event);
                       }
                   } else {
                       file_events.push(event);
                   }
               }
               
               // Process file reopen (delete/rename)
               for event in &file_events {
                   if event.events.contains(&FileEvent::Delete) 
                      || event.events.contains(&FileEvent::Rename) {
                       self.reopen_file(&event.file)?;
                       self.collate_only = true;
                   }
               }
               
               // Wait for more events if collating
               if self.collate_only {
                   self.collate_only = false;
                   continue;
               }
               
               // Reset reopen_only
               if self.reopen_only {
                   self.reopen_only = false;
                   continue;
               }
               
               // Check if we should execute
               for event in &file_events {
                   if event.events.iter().any(|e| {
                       matches!(e, 
                           FileEvent::Delete 
                           | FileEvent::Write 
                           | FileEvent::Rename 
                           | FileEvent::Truncate
                       )
                   }) {
                       self.do_exec = true;
                   }
                   
                   if event.events.contains(&FileEvent::Attrib) {
                       // Check if mode or inode changed
                       // Note: metadata.mode() and metadata.ino() require #[cfg(unix)]
                       if let Ok(metadata) = fs::metadata(&event.file.path) {
                           #[cfg(unix)]
                           {
                               use std::os::unix::fs::MetadataExt;
                               if event.file.mode != metadata.mode() 
                                  || event.file.ino != metadata.ino() {
                                   self.do_exec = true;
                               }
                           }
                       }
                   }
               }
               
               // Set leading edge
               if !self.leading_edge_set {
                   if let Some(event) = file_events.first() {
                       if !event.file.is_dir && self.do_exec {
                           self.leading_edge = Some(event.file.clone());
                           self.leading_edge_set = true;
                       }
                   }
               }
               
               // Execute utility if needed
               if self.do_exec {
                   self.do_exec = false;
                   self.run_utility(argv)?;
                   
                   if !self.config.aggressive {
                       self.reopen_only = true;
                   }
                   
                   self.leading_edge_set = false;
               }
               
               // Handle directory modifications
               if !dir_events.is_empty() {
                   self.terminate_utility();
                   return Err(EntrError::DirectoryAltered);
               }
           }
       }
   }
   ```

3. **Implement debouncing** (`src/event_loop.rs`)
   ```rust
   use std::time::Instant;
   
   struct Debouncer {
       last_event: Instant,
       delay: Duration,
   }
   
   impl Debouncer {
       fn new(delay: Duration) -> Self {
           Self {
               last_event: Instant::now(),
               delay,
           }
       }
       
       fn should_process(&mut self) -> bool {
           let now = Instant::now();
           if now.duration_since(self.last_event) >= self.delay {
               self.last_event = now;
               true
           } else {
               false
           }
       }
   }
   ```

4. **Implement EV_TRACE support** (`src/event_loop.rs`)

   **⚠️ Note**: Format must match C code for compatibility: `"fflags: 0x%x"` not `"events: {:?}"`

   ```rust
   fn trace_event(&self, event: &WatchEvent, index: usize, total: usize) {
       if std::env::var("EV_TRACE").is_ok() {
           eprintln!(
               "{}/{}: fflags: 0x{:x} {} {:o} {}",
               index,
               total,
               event.fflags,
               if event.file.is_dir { "d" } else { "r" },
               event.file.mode,
               event.file.path.display()
           );
       }
   }
   ```

### 8.3 Deliverables

- [x] `EventLoop` struct with all state
- [x] Main loop implementation
- [x] Event consolidation logic
- [x] Collation mechanism
- [x] Directory content comparison
- [x] EV_TRACE support

### 8.4 Validation

```bash
cargo test event_loop::tests
```

---

## 9. Phase 6: Command Execution

**Agent**: `executor-agent`  
**Dependencies**: Phase 5  
**Estimated Lines**: ~350  

### 9.1 Tasks

1. **Define executor** (`src/executor.rs`)
   ```rust
   pub struct Executor {
       config: Config,
       child_pid: Option<u32>,
       child_status: Option<i32>,
       terminating: bool,
   }
   ```

2. **Implement command execution** (`src/executor.rs`)
   ```rust
   impl Executor {
       pub fn run_utility(
           &mut self,
           argv: &[String],
           leading_edge: &WatchFile,
       ) -> Result<(), EntrError> {
           // Terminate existing child in restart mode
           if self.config.restart {
               self.terminate_utility();
           }
           
           // Build command arguments
           let cmd = if self.config.shell {
               // Shell mode: $SHELL -c "command" leading_edge
               let shell = &self.config.shell_path;
               let mut cmd = Command::new(shell);
               cmd.arg("-c")
                   .arg(&argv[0])
                   .arg(leading_edge.path.to_str().unwrap_or(""));
               cmd
           } else {
               // Normal mode: substitute first /_ with leading edge
               // Note: C code iterates ALL arguments (including argv[0])
               // and only replaces the FIRST occurrence of /_
               let mut cmd = Command::new(&argv[0]);
               let mut substituted = false;
               for arg in argv {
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
               print!("\x1b[2J\x1b[H");
               if self.config.clear >= 2 {
                   print!("\x1b[3J");
               }
               io::stdout().flush().ok();
           }
           
           // Configure process group for restart mode
           if self.config.restart {
               unsafe {
                   cmd.pre_exec(|| {
                       libc::setpgid(0, 0);
                       Ok(())
                   });
               }
           }
           
           // Spawn with retry for ETXTBSY
           let child = self.spawn_with_retry(cmd)?;
           self.child_pid = Some(child.id());
           
           // Wait for child based on mode
           if self.config.oneshot {
               // Oneshot mode: wait and exit
               // Note: In C, oneshot+restart uses SIGCHLD handler (proc_exit)
               // which calls _exit(128 + WTERMSIG(status)) or _exit(WEXITSTATUS(status))
               // without printing status. This must be replicated.
               let status = child.wait()?;
               self.child_status = status.code();
               if !self.config.restart {
                   self.print_child_status(status);
               }
               // Exit after child completes in oneshot mode
               std::process::exit(self.child_status.unwrap_or(0));
           } else if !self.config.restart {
               // Normal mode: wait and print status
               let status = child.wait()?;
               self.child_status = status.code();
               self.print_child_status(status);
           }
           // In restart mode, child is managed by SIGCHLD handler
           
           Ok(())
       }
       
       fn spawn_with_retry(
           &self, 
           mut cmd: Command
       ) -> Result<Child, EntrError> {
           let delay = Duration::from_millis(100);
           
           for i in 0..10 {
               match cmd.spawn() {
                   Ok(child) => return Ok(child),
                   Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => {
                       thread::sleep(delay);
                   }
                   Err(e) => return Err(EntrError::ExecFailed(e.to_string())),
               }
           }
           
           Err(EntrError::ExecFailed("ETXTBSY after 10 retries".into()))
       }
   }
   ```

3. **Implement process termination** (`src/executor.rs`)
   ```rust
   impl Executor {
       pub fn terminate_utility(&mut self) {
           self.terminating = true;
           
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
           
           self.terminating = false;
       }
   }
   ```

4. **Implement status printing** (`src/executor.rs`)
   ```rust
   impl Executor {
       fn print_child_status(&self, status: ExitStatus) {
           if self.config.status_filter > 0 {
               let signal = status.signal();
               let code = status.code().unwrap_or(0);
               
               let msg = if let Some(sig) = signal {
                   format!("signal|{}|{}\n", sig, self.get_utility_name())
               } else {
                   format!("exit|{}|{}\n", code, self.get_utility_name())
               };
               
               // Write to status filter
               self.write_to_status_filter(&msg);
           }
       }
   }
   ```

### 9.2 Deliverables

- [x] `Executor` struct
- [x] Command execution with `/_` substitution
- [x] Shell mode (`-s`)
- [x] Process group management
- [x] ETXTBSY retry logic
- [x] Screen clearing (`-c`, `-cc`)
- [x] Process termination

### 9.3 Validation

```bash
cargo test executor::tests
```

---

## 10. Phase 7: Signal Handling

**Agent**: `signal-agent`  
**Dependencies**: Phase 5  
**Estimated Lines**: ~200  

### 10.1 Tasks

1. **Define signal handler** (`src/signals.rs`)
   ```rust
   use signal_hook::iterator::Signals;
   use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
   
   pub struct SignalHandler {
       terminating: Arc<AtomicBool>,
       signals: Signals,
   }
   
   impl SignalHandler {
       pub fn new() -> Result<Self, EntrError> {
           let terminating = Arc::new(AtomicBool::new(false));
           
           let signals = Signals::new(&[
               signal_hook::consts::SIGINT,
               signal_hook::consts::SIGTERM,
               signal_hook::consts::SIGHUP,
               signal_hook::consts::SIGCHLD,
           ])?;
           
           Ok(Self {
               terminating,
               signals,
           })
       }
       
       pub fn handle_signals(&mut self) -> Result<SignalAction, EntrError> {
           for signal in self.signals.pending() {
               match signal {
                   signal_hook::consts::SIGINT 
                   | signal_hook::consts::SIGTERM 
                   | signal_hook::consts::SIGHUP => {
                       return Ok(SignalAction::Exit);
                   }
                   signal_hook::consts::SIGCHLD => {
                       return Ok(SignalAction::ChildExited);
                   }
                   _ => {}
               }
           }
           
           Ok(SignalAction::None)
       }
   }
   
   pub enum SignalAction {
       None,
       Exit,
       ChildExited,
   }
   ```

2. **Implement restart signal configuration** (`src/signals.rs`)
   ```rust
   pub fn get_restart_signal() -> Result<i32, EntrError> {
       let sig = std::env::var("ENTR_RESTART_SIGNAL")
           .unwrap_or_else(|_| "TERM".to_string());
       
       let sig = if sig.starts_with("SIG") {
           &sig[3..]
       } else {
           &sig
       };
       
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
   ```

3. **Implement signal-safe exit** (`src/signals.rs`)
   ```rust
   pub fn handle_exit(
       sig: i32,
       config: &Config,
       executor: &mut Executor,
   ) -> ! {
       // Restore terminal
       if !config.noninteractive {
           restore_terminal();
       }
       
       // Terminate child
       executor.terminate_utility();
       
       // Exit cleanly
       if sig == libc::SIGINT || sig == libc::SIGHUP {
           std::process::exit(0);
       } else {
           // Re-raise signal
           unsafe { libc::raise(sig); }
           std::process::exit(1);
       }
   }
   ```

### 10.2 Deliverables

- [x] `SignalHandler` struct
- [x] Signal action enum
- [x] Restart signal configuration
- [x] Signal-safe exit handling

### 10.3 Validation

```bash
cargo test signals::tests
```

---

## 11. Phase 8: Terminal Management

**Agent**: `terminal-agent`  
**Dependencies**: Phase 5  
**Estimated Lines**: ~250  

### 11.1 Tasks

1. **Define terminal manager** (`src/terminal.rs`)

   **⚠️ Note**: `crossterm`'s `enable_raw_mode()` disables more flags than the C code's `ICANON | ECHO` (also disables `OPOST`, `ISIG`, etc.). For exact C behavior, consider using `termios` directly or a custom configuration.

   ```rust
   use crossterm::{
       terminal::{
           enable_raw_mode, disable_raw_mode,
           Clear, ClearType,
       },
       event::{self, Event, KeyCode, KeyEvent},
       cursor,
   };
   
   pub struct TerminalManager {
       raw_mode: bool,
       interactive: bool,
   }
   
   impl TerminalManager {
       pub fn new(interactive: bool) -> Self {
           Self {
               raw_mode: false,
               interactive,
           }
       }
       
       pub fn enable_raw_mode(&mut self) -> Result<(), EntrError> {
           if self.interactive && !self.raw_mode {
               enable_raw_mode()?;
               self.raw_mode = true;
           }
           Ok(())
       }
       
       pub fn disable_raw_mode(&mut self) -> Result<(), EntrError> {
           if self.raw_mode {
               disable_raw_mode()?;
               self.raw_mode = false;
           }
           Ok(())
       }
       
       pub fn read_key(&self) -> Result<Option<char>, EntrError> {
           if !self.interactive {
               return Ok(None);
           }
           
           if event::poll(Duration::from_millis(0))? {
               if let Event::Key(key) = event::read()? {
                   return Ok(Some(key.code.into()));
               }
           }
           
           Ok(None)
       }
   }
   
   impl Drop for TerminalManager {
       fn drop(&mut self) {
           self.disable_raw_mode().ok();
       }
   }
   ```

2. **Implement screen clearing** (`src/terminal.rs`)
   ```rust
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
   ```

3. **Check for TTY** (`src/terminal.rs`)
   ```rust
   pub fn is_tty() -> bool {
       unsafe { libc::isatty(libc::STDIN_FILENO) != 0 }
   }
   ```

### 11.2 Deliverables

- [x] `TerminalManager` struct
- [x] Raw mode management
- [x] Keyboard input handling
- [x] Screen clearing
- [x] TTY detection

### 11.3 Validation

```bash
cargo test terminal::tests
```

---

## 12. Phase 9: Status Filter

**Agent**: `status-agent`  
**Dependencies**: Phase 6  
**Estimated Lines**: ~300  

### 12.1 Tasks

1. **Define status filter** (`src/status.rs`)
   ```rust
   use std::process::{Command, Child, Stdio};
   use std::io::Write;
   
   pub struct StatusFilter {
       child: Child,
       safe_mode: bool,
   }
   
   impl StatusFilter {
       pub fn new(safe: u8) -> Result<Self, EntrError> {
           let script_path = get_status_script_path()?;
           
           // Create default script if it doesn't exist
           create_default_script(&script_path)?;
           
           // Build awk command
           let mut cmd = Command::new("/usr/bin/awk");
           cmd.arg("-F")
               .arg("|")
               .arg("-f")
               .arg(&script_path);
           
           // Add safety flag
           if safe < 2 {
               #[cfg(target_os = "linux")]
               cmd.arg("-S");
               
               #[cfg(not(target_os = "linux"))]
               cmd.arg("-safe");
           }
           
           let child = cmd.stdin(Stdio::piped())
               .spawn()
               .map_err(|e| EntrError::ExecFailed(e.to_string()))?;
           
           Ok(Self {
               child,
               safe_mode: safe < 2,
           })
       }
       
       pub fn write(&mut self, input: &str) -> Result<(), EntrError> {
           if let Some(stdin) = self.child.stdin.as_mut() {
               stdin.write_all(input.as_bytes())
                   .map_err(|e| EntrError::IoError(e))?;
           }
           Ok(())
       }
   }
   
   impl Drop for StatusFilter {
       fn drop(&mut self) {
           // Close stdin and kill awk process
           self.child.stdin.take();
           self.child.kill().ok();
       }
   }
   ```

2. **Implement script management** (`src/status.rs`)
   ```rust
   fn get_status_script_path() -> Result<PathBuf, EntrError> {
       if let Ok(path) = std::env::var("ENTR_STATUS_SCRIPT") {
           return Ok(PathBuf::from(path));
       }
       
       let home = std::env::var("HOME")
           .map_err(|_| EntrError::TerminalError("HOME not set".into()))?;
       
       Ok(PathBuf::from(home).join(".entr/status.awk"))
   }
   
   fn create_default_script(path: &Path) -> Result<(), EntrError> {
       if path.exists() {
           return Ok(());
       }
       
       if let Some(parent) = path.parent() {
           std::fs::create_dir_all(parent)?;
       }
       
       let content = r#"# http://eradman.com/entrproject/status-filters.html
/^signal/ { print $3, "terminated by signal", $2; }
/^exit/ { print $3, "returned exit code", $2; }
"#;
       
       std::fs::write(path, content)?;
       
       eprintln!("entr: created '{}'", path.display());
       
       Ok(())
   }
   ```

### 12.2 Deliverables

- [x] `StatusFilter` struct
- [x] Awk process management
- [x] Status script creation
- [x] Safe/unsafe modes

### 12.3 Validation

```bash
cargo test status::tests
```

---

## 13. Phase 10: CLI & Integration

**Agent**: `cli-agent`  
**Dependencies**: All previous phases  
**Estimated Lines**: ~400  

### 13.1 Tasks

1. **Define CLI with clap** (`src/cli.rs`)
   ```rust
   use clap::Parser;
   
   #[derive(Parser, Debug)]
   #[command(
       name = "entr",
       about = "Event Notify Test Runner",
       version,
       after_help = "Example:\n  ls *.js | entr node app.js"
   )]
   pub struct Cli {
       /// Do not consolidate events
       #[arg(short = 'a', long)]
       pub aggressive: bool,
       
       /// Clear screen before execution
       #[arg(short = 'c', long, action = clap::ArgAction::Count)]
       pub clear: u8,
       
       /// Track files added or removed from directories
       #[arg(short = 'd', long, action = clap::ArgAction::Count)]
       pub dirwatch: u8,
       
       /// Non-interactive mode
       #[arg(short = 'n', long)]
       pub noninteractive: bool,
       
       /// Wait for first event
       #[arg(short = 'p', long)]
       pub postpone: bool,
       
       /// Run as a background process, use signal to restart
       #[arg(short = 'r', long)]
       pub restart: bool,
       
       /// Evaluate using a shell
       #[arg(short = 's', long)]
       pub shell: bool,
       
       /// Format exit status
       #[arg(short = 'x', long, action = clap::ArgAction::Count)]
       pub status_filter: u8,
       
       /// Exit after the utility completes
       #[arg(short = 'z', long)]
       pub oneshot: bool,
       
       /// Utility to run
       #[arg(required = true)]
       pub utility: Vec<String>,
   }
   ```

2. **Implement option validation** (`src/cli.rs`)
   ```rust
   impl Cli {
       pub fn validate(&self) -> Result<(), EntrError> {
           if self.restart && self.status_filter > 0 {
               return Err(EntrError::RestartAndStatusConflict);
           }
           
           if self.shell && self.utility.len() > 1 {
               return Err(EntrError::ShellRequiresSingleArg);
           }
           
           Ok(())
       }
   }
   ```

3. **Integrate all components** (`src/main.rs`)
   ```rust
   fn main() -> Result<(), EntrError> {
       // Parse CLI
       let cli = Cli::parse();
       cli.validate()?;
       
       // Check for TTY
       if !cli.noninteractive && is_tty() {
           Cli::parse_from(["entr", "--help"]);
           std::process::exit(1);
       }
       
       // Build config
       let config = Config {
           aggressive: cli.aggressive,
           clear: cli.clear,
           dirwatch: cli.dirwatch,
           noninteractive: cli.noninteractive,
           postpone: cli.postpone,
           restart: cli.restart,
           shell: cli.shell,
           status_filter: cli.status_filter,
           oneshot: cli.oneshot,
           shell_path: get_shell_path()?,
           restart_signal: get_restart_signal()?,
           follow_symlinks: should_follow_symlinks(),
       };
       
       // Process input
       let stdin = io::stdin();
       let watch_list = process_input(stdin.lock(), &config)?;
       
       // Initialize components
       let watcher = NotifyWatcher::new()?;
       let executor = Executor::new(config.clone());
       let mut signal_handler = SignalHandler::new()?;
       let mut terminal = TerminalManager::new(!config.noninteractive);
       
       // Create event loop
       let mut event_loop = EventLoop::new(
           Box::new(watcher),
           config,
           watch_list,
           executor,
       );
       
       // Run
       event_loop.run(&cli.utility)
   }
   ```

### 13.2 Deliverables

- [x] CLI parsing with clap
- [x] Option validation
- [x] Component integration
- [x] Main entry point

### 13.3 Validation

```bash
cargo build
cargo run -- --help
echo "test.txt" | cargo run -- cat
```

---

## 14. Phase 11: Testing

**Agent**: `test-agent`  
**Dependencies**: All phases  
**Estimated Lines**: ~800  

### 14.1 Tasks

1. **Port system tests** (`tests/integration/`)
   ```rust
   // tests/integration/mod.rs
   
   use std::process::Command;
   use std::fs;
   use tempfile::tempdir;
   
   #[test]
   fn test_no_arguments() {
       let output = Command::new("cargo")
           .args(&["run", "--"])
           .output()
           .unwrap();
       
       assert!(!output.status.success());
       assert!(String::from_utf8_lossy(&output.stderr).contains("usage"));
   }
   
   #[test]
   fn test_help_flag() {
       let output = Command::new("cargo")
           .args(&["run", "--", "-h"])
           .output()
           .unwrap();
       
       assert!(!output.status.success());
       assert!(String::from_utf8_lossy(&output.stdout).contains("summary"));
   }
   
   #[test]
   fn test_no_regular_files() {
       let output = Command::new("sh")
           .arg("-c")
           .arg("echo '/nonexistent' | cargo run -- cat")
           .output()
           .unwrap();
       
       assert!(!output.status.success());
       assert!(String::from_utf8_lossy(&output.stderr).contains("No regular files"));
   }
   ```

2. **Test file watching** (`tests/integration/file_tests.rs`)
   ```rust
   #[test]
   fn test_file_modification() {
       let dir = tempdir().unwrap();
       let file = dir.path().join("test.txt");
       fs::write(&file, "initial").unwrap();
       
       let mut child = Command::new("sh")
           .arg("-c")
           .arg(format!(
               "echo '{}' | cargo run -- cat",
               file.display()
           ))
           .spawn()
           .unwrap();
       
       // Wait for entr to start
       thread::sleep(Duration::from_millis(500));
       
       // Modify file
       fs::write(&file, "modified").unwrap();
       
       // Check output
       let output = child.wait_with_output().unwrap();
       assert!(String::from_utf8_lossy(&output.stdout).contains("modified"));
   }
   ```

3. **Test options** (`tests/integration/option_tests.rs`)
   ```rust
   #[test]
   fn test_restart_status_conflict() {
       let output = Command::new("sh")
           .arg("-c")
           .arg("echo 'test' | cargo run -- -r -x echo test")
           .output()
           .unwrap();
       
       assert!(!output.status.success());
       assert!(String::from_utf8_lossy(&output.stderr)
           .contains("-r and -x may not be combined"));
   }
   ```

4. **Test terminal** (`tests/integration/terminal_tests.rs`)
   ```rust
   #[test]
   fn test_noninteractive_mode() {
       let dir = tempdir().unwrap();
       let file = dir.path().join("test.txt");
       fs::write(&file, "initial").unwrap();
       
       let output = Command::new("sh")
           .arg("-c")
           .arg(format!(
               "echo '{}' | cargo run -- -n cat",
               file.display()
           ))
           .output()
           .unwrap();
       
       assert!(output.status.success());
   }
   ```

5. **Benchmarks** (`benches/event_processing.rs`)
   ```rust
   use criterion::{criterion_group, criterion_main, Criterion};
   
   fn bench_process_input(c: &mut Criterion) {
       c.bench_function("process_input 1000 files", |b| {
           b.iter(|| {
               // Benchmark input processing
           });
       });
   }
   
   criterion_group!(benches, bench_process_input);
   criterion_main!(benches);
   ```

### 14.2 Deliverables

- [x] Integration test suite
- [x] Unit tests for all modules
- [x] Benchmarks
- [x] Test utilities

### 14.3 Validation

```bash
cargo test
cargo bench
```

---

## 15. Phase 12: Polish & Release

**Agent**: `docs-agent`  
**Dependencies**: All phases  
**Estimated Lines**: ~300  

### 15.1 Tasks

1. **Write man page** (`entr.1`)
   ```troff
   .TH ENTR 1 "March 2026" "entr-rs 0.1.0" "User Commands"
   .SH NAME
   entr \- Event Notify Test Runner
   .SH SYNOPSIS
   .B entr
   [\fB\-acdnprsz\fR]
   \fIutility\fR
   [\fIargument\fR [\fB/_\fR] ...]
   < \fIfilenames\fR
   .SH DESCRIPTION
   ...
   ```

2. **Write README** (`README.md`)
   ```markdown
   # entr-rs
   
   A Rust implementation of [entr](https://eradman.com/entrproject/),
   the Event Notify Test Runner.
   
   ## Installation
   
   ```bash
   cargo install entr-rs
   ```
   
   ## Usage
   
   ```bash
   ls *.js | entr-rs node app.js
   ```
   
   ## Features
   
   - Cross-platform (Linux, macOS, FreeBSD)
   - No polling (uses kernel notifications)
   - Event consolidation
   - Directory watching
   - Restart mode
   ...
   ```

3. **Create examples** (`examples/`)
   - `basic_usage.rs`
   - `shell_mode.rs`
   - `restart_mode.rs`

4. **Setup releases** (`.github/workflows/release.yml`)
   - Cross-compile for multiple targets
   - Create GitHub releases
   - Publish to crates.io

### 15.2 Deliverables

- [x] Man page
- [x] README with examples
- [x] Example programs
- [x] Release automation

### 15.3 Validation

```bash
cargo doc --open
man ./entr.1
```

---

## 16. Subagent Coordination Matrix

### 16.1 Communication Protocol

| Channel | Purpose |
|---------|---------|
| `chain_dir` | Shared directory for artifacts |
| `previous` | Output from previous step |
| `task` | Original task description |
| `outputs.name` | Named outputs for cross-step references |

### 16.2 Handoff Points

| From | To | Artifact |
|------|-----|----------|
| foundation-agent | data-agent | Cargo.toml, error.rs |
| data-agent | input-agent | WatchFile, Config types |
| data-agent | watcher-agent | WatchFile type |
| watcher-agent | eventloop-agent | FileWatcher trait |
| eventloop-agent | executor-agent | EventLoop interface |
| eventloop-agent | signal-agent | EventLoop interface |
| eventloop-agent | terminal-agent | EventLoop interface |
| executor-agent | status-agent | Executor interface |

### 16.3 Parallel Execution Rules

1. **Never run dependent agents in parallel**
2. **Use worktrees for parallel file modifications**
3. **Sync at handoff points only**
4. **Use `previous` to pass context forward**

---

## 17. Risk Mitigation

### 17.1 Technical Risks

| Risk | Mitigation |
|------|------------|
| `notify` crate incompatibility | Test on all target platforms early |
| Signal handling complexity | Use `signal-hook-iterator` for safe handling |
| Terminal raw mode issues | Test with real TTY in CI |
| Process group management | Use `nix` crate for safe POSIX APIs |
| Performance regression | Benchmark against C implementation |

### 17.2 Schedule Risks

| Risk | Mitigation |
|------|------------|
| Subagent blocking | Define clear interfaces early |
| Integration issues | Continuous integration testing |
| Scope creep | Stick to v5.8 feature parity first |

---

## 18. Success Criteria

### 18.1 Functional Requirements

- [ ] All v5.8 options implemented (`-a`, `-c`, `-d`, `-n`, `-p`, `-r`, `-s`, `-x`, `-z`)
- [ ] File watching works on Linux, macOS, FreeBSD
- [ ] Event consolidation matches C behavior
- [ ] Process group management works correctly
- [ ] Status filter (-x) works with awk
- [ ] Terminal management (raw mode, keyboard input) works

### 18.2 Non-Functional Requirements

- [ ] No unsafe code except for necessary FFI
- [ ] All tests pass on all platforms
- [ ] Performance within 10% of C implementation
- [ ] No memory leaks (valgrind clean)
- [ ] Clippy warnings resolved
- [ ] Documentation complete

### 18.3 Test Coverage

- [ ] Unit tests: >80% coverage
- [ ] Integration tests: All system_test.sh scenarios
- [ ] Platform tests: Linux, macOS, FreeBSD

---

## Appendix A: Subagent Task Templates

### foundation-agent Task

```yaml
agent: foundation-agent
task: |
  Create the project foundation for entr-rs, a Rust port of entr.
  
  Requirements:
  1. Initialize Cargo project with appropriate metadata
  2. Add all required dependencies (notify, clap, crossterm, signal-hook, anyhow, thiserror)
  3. Create project directory structure (src/, tests/, benches/, examples/)
  4. Define error types in src/error.rs
  5. Setup GitHub Actions CI/CD
  6. Create initial README.md
  
  The error types should cover:
  - NoFiles: No regular files to watch
  - TooManyFiles: Exceeded file limit
  - RestartAndStatusConflict: -r and -x combined
  - ShellRequiresSingleArg: -s with multiple args
  - StatFailed: File stat failure
  - KqueueFailed: Watcher creation failure
  - EventRegistrationFailed: Event registration failure
  - ForkFailed: Process creation failure
  - ExecFailed: Command execution failure
  - TerminalError: Terminal operation failure
  - UnrecognizedSignal: Invalid ENTR_RESTART_SIGNAL
  
  Deliverables:
  - Cargo.toml
  - src/error.rs
  - .github/workflows/ci.yml
  - README.md
```

### data-agent Task

```yaml
agent: data-agent
task: |
  Define core data structures for entr-rs.
  
  Requirements:
  1. Create WatchFile struct with fields:
     - path: PathBuf
     - fd: Option<i32>
     - is_dir: bool
     - is_symlink: bool
     - file_count: usize
     - mode: u32
     - ino: u64
  
  2. Create Config struct with all options:
     - aggressive, clear, dirwatch, noninteractive
     - postpone, restart, shell, status_filter, oneshot
     - shell_path, restart_signal, follow_symlinks
  
  3. Create FileEvent and WatchEvent types
  
  4. Create WatchList collection type
  
  5. Add unit tests for all types
  
  Deliverables:
  - src/data.rs
  - src/config.rs
  - src/event.rs
  - src/watch_list.rs
```

---

## Appendix B: Implementation Checklist

### Phase 1: Foundation
- [ ] Cargo.toml created
- [ ] Project structure created
- [ ] Error types defined
- [ ] CI/CD configured
- [ ] README written

### Phase 2: Data Structures
- [ ] WatchFile implemented
- [ ] Config implemented
- [ ] FileEvent/WatchEvent implemented
- [ ] WatchList implemented
- [ ] Unit tests pass

### Phase 3: Input Processing
- [ ] process_input() implemented
- [ ] list_dir() implemented
- [ ] compare_dir_contents() implemented
- [ ] get_open_max() implemented
- [ ] Unit tests pass

### Phase 4: File Watching
- [ ] FileWatcher trait defined
- [ ] NotifyWatcher implemented
- [ ] Event conversion implemented
- [ ] Platform workarounds handled
- [ ] Unit tests pass

### Phase 5: Event Loop
- [ ] EventLoop struct defined
- [ ] Main loop implemented
- [ ] Event consolidation implemented
- [ ] Collation mechanism implemented
- [ ] Directory comparison implemented
- [ ] EV_TRACE support added
- [ ] Unit tests pass

### Phase 6: Command Execution
- [ ] Executor struct defined
- [ ] Command execution implemented
- [ ] /_ substitution implemented
- [ ] Shell mode implemented
- [ ] Process group management implemented
- [ ] ETXTBSY retry implemented
- [ ] Screen clearing implemented
- [ ] Unit tests pass

### Phase 7: Signal Handling
- [ ] SignalHandler struct defined
- [ ] Signal action enum defined
- [ ] Restart signal configuration implemented
- [ ] Signal-safe exit implemented
- [ ] Unit tests pass

### Phase 8: Terminal Management
- [ ] TerminalManager struct defined
- [ ] Raw mode management implemented
- [ ] Keyboard input handling implemented
- [ ] Screen clearing implemented
- [ ] TTY detection implemented
- [ ] Unit tests pass

### Phase 9: Status Filter
- [ ] StatusFilter struct defined
- [ ] Awk process management implemented
- [ ] Status script creation implemented
- [ ] Safe/unsafe modes implemented
- [ ] Unit tests pass

### Phase 10: CLI & Integration
- [ ] CLI parsing with clap implemented
- [ ] Option validation implemented
- [ ] Component integration completed
- [ ] Main entry point implemented
- [ ] Integration tests pass

### Phase 11: Testing
- [ ] Integration test suite ported
- [ ] Unit tests for all modules
- [ ] Benchmarks created
- [ ] All tests pass

### Phase 12: Polish & Release
- [ ] Man page written
- [ ] README with examples
- [ ] Example programs created
- [ ] Release automation configured

---

## Appendix C: Reference Implementation Map

| C Source | Rust Module | Notes |
|----------|-------------|-------|
| `entr.c:main()` | `src/main.rs` | Entry point |
| `entr.c:set_options()` | `src/cli.rs` | CLI parsing |
| `entr.c:process_input()` | `src/input.rs` | STDIN parsing |
| `entr.c:watch_file()` | `src/watcher/notify.rs` | File registration |
| `entr.c:watch_loop()` | `src/event_loop.rs` | Main loop |
| `entr.c:run_utility()` | `src/executor.rs` | Command execution |
| `entr.c:terminate_utility()` | `src/executor.rs` | Process termination |
| `entr.c:handle_exit()` | `src/signals.rs` | Signal handler |
| `entr.c:proc_exit()` | `src/signals.rs` | SIGCHLD handler |
| `entr.c:print_child_status()` | `src/executor.rs` | Status printing |
| `entr.c:list_dir()` | `src/input.rs` | Directory listing |
| `entr.c:compare_dir_contents()` | `src/input.rs` | Dir comparison |
| `status.c:*` | `src/status.rs` | Status filter |
| `data.h` | `src/data.rs` | Data structures |
| `missing/kqueue_inotify.c` | N/A | Replaced by notify crate |
| `missing/strlcpy.c` | N/A | Not needed in Rust |
| `missing/compat.h` | N/A | Not needed in Rust |

---

*Document Version: 1.0*  
*Last Updated: June 3, 2026*  
*Status: Ready for Implementation*
