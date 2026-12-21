# Architecture

`entr-rs` mirrors the behavior of the C `entr` utility in Rust.

- `src/main.rs`, `src/cli.rs` — argument parsing, validation, and startup.
- `src/input.rs` — reads filenames from stdin and builds the `WatchList`.
- `src/watcher.rs` — file watching via the `notify` crate (inotify on Linux,
  FSEvents on macOS). Events arrive on an `mpsc` channel polled by the loop.
- `src/event_loop.rs` — main loop: waits for file events, processes keyboard
  input from `/dev/tty`, handles directory changes, and triggers execution.
- `src/executor.rs` — spawns the utility, performs `/_` substitution, manages
  restart mode process groups, and reports exit status.
- `src/signals.rs` — signal registration with `signal-hook` for SIGINT,
  SIGTERM, SIGHUP (exit) and SIGCHLD (child reaping).
- `src/terminal.rs` — raw-mode toggling and single-key reads on `/dev/tty`.
- `src/status.rs` — persistent `awk` process for `-x` status formatting.

Dependencies are intentionally minimal: `notify`, `signal-hook`, `thiserror`,
`libc`, `env_logger`, and `log`.
