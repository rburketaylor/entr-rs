# entr-rs: Rust Implementation Analysis & Roadmap

Analysis of where the C implementation is fragile, what Rust concretely adds, design improvements over the original, and what to preserve.

---

## Where the C Implementation is Fragile

### Memory Safety

`entr.c` manually manages a `WatchFile**` array with `calloc`/`malloc`, does raw pointer arithmetic into `arg_buf` for `/_` substitution (copying bytes with `memcpy` into a 2MB buffer, manually tracking `rem`), and uses `strlcpy` to guard against overflows. There are no bounds checks on the `files[]` array beyond the initial `open_max` allocation. A Rust implementation gets all of this for free.

### Signal Handlers

The `proc_exit` and `handle_exit` callbacks use `waitpid`, `tcsetattr`, `kill`, `_exit`, and `warnx` inside signal context. Some of these are technically not async-signal-safe (e.g., `warnx` uses stdio). The comment in the NEWS file even acknowledges "Use non-reentrant calls sparingly in signal handlers." Rust's `signal-hook` crate or a proper event loop would let you handle SIGCHLD via signalfd/kqueue instead of raw signal handlers.

### The kqueue_inotify Emulation Layer

This is the most complex part (~251 lines) and the most likely to have subtle bugs. It reimplements `kqueue()` and `kevent()` on top of inotify+poll, manually translating event flags, merging consecutive events, and handling STDIN polling. The Linux-specific workaround `ENTR_INOTIFY_WORKAROUND` addresses broken inotify on Docker/WSL. Note: `ENTR_INOTIFY_SYMLINK` only controls a warning message — symlink monitoring is always enabled based on `S_ISLNK()`. Rust's `notify` crate provides a cross-platform abstraction over inotify/kqueue/FSEvents/ReadDirectoryChanges that handles all of this.

### The compare_dir_contents Polling Loop

On directory changes, it polls with `nanosleep` up to 5 times at 100ms intervals. This is a heuristic debounce that works but is crude. A proper debouncing strategy with configurable timeouts would be better.

---

## Where Rust Would Add Concrete Value

### Cross-Platform File Watching

The `notify` crate (or `hotwatch`, `watchexec`'s `watchexec-filterer`) gives you inotify/kqueue/FSEvents/ReadDirectoryChanges in one API. The entire `missing/` directory (`kqueue_inotify.c`, `sys/event.h`, `strlcpy.c`, `compat.h`) disappears. Windows support becomes possible.

**Caveats**: The `notify` crate uses different backends with different event semantics — event granularity differs between platforms (e.g., FSEvents is less precise than kqueue). The `notify` crate's debouncing is not identical to entr's collation/consolidation logic. entr's specific `collate_only`/`reopen_only` state machine would need to be reimplemented on top of `notify`.

### Async Event Loop

The current code uses a manual `goto main` loop with `kevent` blocking calls and 1ms timeouts for both `reopen_only` and `collate_only` states. In Rust, `tokio` or `smol` with `async`/`await` could cleanly separate: file event stream, stdin keyboard stream, child process lifecycle, and timer-based debouncing — all composable without goto spaghetti.

### Proper Child Process Management

`fork()` + `execvp()` + `waitpid()` + `killpg()` + signal handlers is the most error-prone part of the C code. The `nix` or `command-group` crates give you process groups, signal forwarding, and clean teardown. The ETXTBSY retry loop (10×100ms) could use `tokio::time::sleep` instead of blocking nanosleep in a forked child.

### Terminal Handling

The raw `termios` manipulation (save/restore canonical mode, disable ICANON+ECHO for single-key input) is platform-specific and fragile. The `crossterm` or `termion` crates handle this portably and safely, and would also make it easy to add richer keyboard handling later.

### The Status Filter (`-x`)

Currently forks an `awk` process, pipes formatted messages to it, and monitors it via SIGCHLD. In Rust you could embed a scripting engine (like `mlua` or `rhai`) or just keep the awk approach but manage the child process properly without signal handlers.

---

## Improvements Over the Original Design

### Debouncing Configuration

The 1ms timeout (used for both `reopen_only` and `collate_only` states) and 500ms directory stability window are hardcoded. Make these configurable (env vars or flags). Different use cases (fast-save editors vs. slow git operations) need different timings.

### Recursive Directory Watching

`entr -d` only watches explicitly listed directories, not recursively. The `notify` crate supports recursive watching natively. A `-R` flag for recursive watch would be a significant feature addition.

### Glob/Ignore Patterns

`entr` requires you to pipe `find` or `ls` output. Built-in glob support (like `watchexec`'s `--glob`) would simplify usage: `entr -g 'src/**/*.rs' make`.

### Multiple Command Support

Currently you can only run one command. A config file or multiple `-e` flags could allow: "on .rs change run cargo test, on .toml change run cargo build."

### JSON/Streaming Output

The `-x` awk status filter is clever but limited. A `--json` flag for machine-readable output (file changed, command started, command exited with code) would integrate better with modern tooling.

### Watch List Hot-Reload

Currently the file list is read once from STDIN. With `-d`, directory changes cause exit code 2 and you need a shell while-loop wrapper. A `--reload-on-dir-change` flag could re-scan and continue watching.

### Better Error Reporting

`err()`/`errx()` print to stderr and exit. Structured errors with context (which file, which syscall, what limit was hit) would improve debugging.

### Cargo Ecosystem

Easy distribution via `cargo install`, cross-compilation to any target, static linking with musl, CI via GitHub Actions.

---

## What to Keep From the Original

- **Pipe-oriented design** (STDIN file list) — elegant and composable, don't abandon it
- **`/_` substitution** — simple and effective
- **Consolidation/collation algorithm** — well-thought-out for handling editor save patterns
- **Non-interactive mode** (`-n`) — essential for scripting
- **Pledge-style privilege dropping** — worth considering via seccomp on Linux
