# entr-rs

A Rust implementation of [entr](https://eradman.com/entrproject/), the Event Notify Test Runner.

## Overview

`entr` runs an arbitrary command whenever files change on disk. It uses kernel-level file system notifications (inotify on Linux, kqueue on macOS/BSD) for instant response without polling.

## Installation

```bash
cargo install entr-rs
```

Or build from source:

```bash
git clone https://github.com/rburketaylor/entr-rs.git
cd entr-rs
cargo build --release
```

## Usage

```bash
# Run tests when any .rs file changes
find src/ -name '*.rs' | entr cargo test

# Rebuild when source files change
ls *.js | entr node app.js

# Run a command with the changed file
echo file.txt | entr cat /_

# Shell mode
echo *.py | entr -s 'python "$0"'

# Restart mode (kill and restart on change)
ls *.go | entr -r go run .
```

## Options

| Flag | Description |
|------|-------------|
| `-a` | Do not consolidate events |
| `-c` | Clear screen before execution (use `-cc` to also clear scrollback) |
| `-d` | Track files added or removed from directories (use `-dd` to include hidden files) |
| `-n` | Non-interactive mode (no TTY required) |
| `-p` | Wait for first event before executing |
| `-r` | Restart mode (kill and restart on change) |
| `-s` | Evaluate using a shell (`$SHELL` or `/bin/sh`) |
| `-x` | Format exit status using awk (use `-xx` to allow shell commands in awk) |
| `-z` | Exit after the utility completes (oneshot mode) |

## Environment Variables

| Variable | Description | Default |
|----------|-------------|---------|
| `ENTR_STATUS_SCRIPT` | Path to awk status filter script | `$HOME/.entr/status.awk` |
| `ENTR_RESTART_SIGNAL` | Signal to terminate child in restart mode | `SIGTERM` |
| `ENTR_FOLLOW_SYMLINK` | If set, follow symlinks | Not set |
| `SHELL` | Shell to use with `-s` flag | `/bin/sh` |
| `EV_TRACE` | Print file system event details to stderr | Not set |

## `/_` Substitution

The first occurrence of `/_` in the command arguments is replaced with the absolute path of the first file that triggered an event (the "leading edge").

```bash
# Run specific test when test file changes
echo tests/*.rs | entr cargo test --test /_
```

## Keyboard Commands

In interactive mode (default):

- **Space**: Trigger immediate execution
- **q**: Quit

## Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Normal termination after receiving SIGINT |
| 1 | No regular files provided as input, or an error occurred |
| 2 | Files were added or removed from a watched directory (`-d` mode) |
| 128+signum | Child process terminated by signal (when `-z` is used) |

## Differences from C Implementation

This Rust implementation aims for full compatibility with entr v5.8, with the following improvements:

- **Cross-platform**: Uses the `notify` crate for file watching, eliminating platform-specific code
- **Memory safety**: Rust's ownership system prevents memory-related bugs
- **Better error handling**: Uses `Result<T, E>` instead of `err()`/`errx()`
- **Modern build system**: Uses Cargo instead of platform-specific Makefiles

## License

ISC License

## Credits

- Original `entr` by Eric Radman
- Rust implementation using [notify](https://crates.io/crates/notify), [signal-hook](https://crates.io/crates/signal-hook), and [crossterm](https://crates.io/crates/crossterm)
