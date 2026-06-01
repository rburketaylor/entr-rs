# entr — Full Program Specification

**Event Notify Test Runner**  
Version 5.8 (March 2, 2026)  
Author: Eric Radman <ericshane@eradman.com>  
License: ISC (project source), BSD-2-Clause & ISC (compatibility libraries)

---

## Table of Contents

1. [Overview](#1-overview)
2. [Invocation & Command-Line Interface](#2-invocation--command-line-interface)
3. [Input Processing](#3-input-processing)
4. [Data Structures](#4-data-structures)
5. [File Watching Mechanism](#5-file-watching-mechanism)
6. [Event Loop (watch_loop)](#6-event-loop-watch_loop)
7. [Command Execution](#7-command-execution)
8. [Signal Handling](#8-signal-handling)
9. [Terminal Management](#9-terminal-management)
10. [Status Filter Subsystem (-x)](#10-status-filter-subsystem--x)
11. [Environment Variables](#11-environment-variables)
12. [Platform Abstraction Layer](#12-platform-abstraction-layer)
13. [Exit Codes](#13-exit-codes)
14. [Error Handling](#14-error-handling)
15. [Build System](#15-build-system)
16. [Test Suite](#16-test-suite)
17. [Source File Inventory](#17-source-file-inventory)
18. [Known Limitations & Workarounds](#18-known-limitations--workarounds)
19. [Release History](#19-release-history)

---

## 1. Overview

`entr` is a command-line utility that runs an arbitrary command whenever specified files change on disk. It uses **kqueue(2)** on BSD/macOS and **inotify(7)** on Linux (via a kqueue emulation layer) to receive kernel-level file system change notifications without polling.

### 1.1 Purpose

Facilitate rapid feedback loops on the command line — rebuild, test, lint, reload servers, etc. — by automatically re-running a user-specified command when any watched file is modified, created, deleted, renamed, or has its attributes changed.

### 1.2 Design Philosophy

- **Zero dependencies** on Linux (uses built-in compatibility layer)
- **Minimal code** (~1,451 lines of C total)
- **Pipe-oriented**: file list is read from STDIN, one path per line
- **Non-polling**: uses kernel event notifications for instant response
- **Portable**: builds on BSD, macOS, Linux; Docker/WSL supported with workaround

### 1.3 Invocation Pattern

```
ls *.js | entr node app.js
find src/ -name '*.c' | entr make
echo file.txt | entr cat /_
```

STDIN provides the file list (one path per line). The remaining arguments are the utility and its arguments.

---

## 2. Invocation & Command-Line Interface

### 2.1 Synopsis

```
entr [-acdnprsz] utility [argument [/_] ...] < filenames
```

### 2.2 Option Flags

All options are single-character flags, parsed via `getopt(3)` with the option string `"acdnprsxz"`. Options may be combined (e.g., `-cpz`).

| Flag | Name | Description | Repeat Behavior |
|------|------|-------------|-----------------|
| `-a` | aggressive | Do not consolidate events. Respond to all events occurring while the utility is running. Has no effect with `-r`. | Single toggle (0→1) |
| `-c` | clear | Clear screen before execution. Uses ANSI escape `\033[2J\033[H`. | First use: clear display. Second use (`-cc`): also clear scrollback (`\033[3J`) |
| `-d` | dirwatch | Track parent directory of regular files provided as input. Detects new files added to directories. | First use: ignore hidden entries (names starting with `.`). Second use (`-dd`): recognize all entries including hidden |
| `-n` | noninteractive | Non-interactive mode. Does not attempt to read from TTY or change its properties. | Single toggle (0→1) |
| `-p` | postpone | Postpone the first execution of the utility until a file is modified. Without this, the utility runs immediately on startup. | Single toggle (0→1) |
| `-r` | restart | Reload mode. A persistent child process is terminated and restarted on each event. Creates a process group to prevent signal masking. | Single toggle (0→1) |
| `-s` | shell | Evaluate the first argument using the interpreter specified by `$SHELL` (default `/bin/sh`). Requires commands to be formatted as a single argument. | Single toggle (0→1) |
| `-x` | status_filter | Format exit status messages using a persistent awk process. Path to script from `$ENTR_STATUS_SCRIPT`. If script doesn't exist, creates an example. | First use: safe mode (no shell commands in awk). Second use (`-xx`): allow shell commands |
| `-z` | oneshot | Exit after the utility completes. With `-r`, the utility restarts only in response to events. | Single toggle (0→1) |
| `-h` | help | Display option summary to stdout, then exit with code 1. | N/A |

**Note**: The `-h` flag is handled **before** `getopt` is called and must be the **first** argument. Combining `-h` with other flags (e.g., `-ah`) will not work.

### 2.3 Option Parsing Logic

```
set_options(argv):
  1. If argv[1] == "-h", call usage(true) — prints summary, exits(1)
  2. Count leading '-' arguments to determine argc for getopt
  3. Parse with getopt(argc, argv, "acdnprsxz")
  4. If no utility specified (argv[optind] == 0), call usage(false)
  5. Validation:
     - `-r` and `-x` are mutually exclusive → errx(1)
     - `-s` requires single argument → errx(1) if argv[optind+1] != 0
  6. Return optind (index of utility in argv)
```

### 2.4 Invalid Combinations

| Combination | Result |
|-------------|--------|
| `-r` + `-x` | Fatal error: "-r and -x may not be combined" |
| `-s` with multiple command arguments | Fatal error: "-s requires commands to be formatted as a single argument" |
| No arguments at all | Usage message to stderr, exit 1 |
| STDIN is a TTY (interactive) | Usage message to stderr, exit 1 |
| `-h` flag | Option summary to stdout, exit 1 |

### 2.5 The `/_` Substitution

The first occurrence of the literal string `/_` in the utility's arguments is replaced with the **absolute path of the first file that triggered an event** (the "leading edge"). The default leading edge is `files[0]` (the first file in the watch list).

- With `-s`: the leading edge is available as `$0`
- Without `-s`: `/_` is replaced in the argument array before `execvp(3)`
- Substitution is performed by copying arguments into a contiguous `arg_buf` (size `ARG_MAX`, fallback 256KB on Linux if not defined by system headers) and replacing the `/_` token with the leading edge file path

### 2.6 Shell Mode (`-s`)

When `-s` is specified:
- The first argument is passed to `$SHELL -c <argument>` (default shell: `/bin/sh`)
- The leading edge file path becomes `$0` (argv[0] to the shell)
- Only a single command argument is allowed
- The shell command is constructed as: `new_argv = {shell, "-c", argv[1], leading_edge->fn, NULL}`

---

## 3. Input Processing

### 3.1 Input Source

- File paths are read from **STDIN**, one per line
- STDIN must **not** be a TTY (piped input required)
- If STDIN is a TTY, `entr` prints usage and exits with code 1

### 3.2 Input Parsing (`process_input`)

```
process_input(FILE *file, WatchFile *files[], int max_files) → n_files or -1

For each line from fgets(buf, PATH_MAX, file):
  1. Strip trailing newline
  2. Skip empty lines
  3. stat/lstat the path (using xstat function pointer)
  4. If stat fails: warn and skip (continue)
  5. If regular file or symlink:
     - Allocate WatchFile, populate fields
     - Set is_dir=0, is_symlink based on S_ISLNK
     - If -d flag set: also watch parent directory (if not already in list)
  6. If directory:
     - Allocate WatchFile, populate fields
     - Set is_dir=1, is_symlink=0
     - Count directory entries via list_dir()
  7. If n_files + 1 > max_files: return -1 (too many files)
  8. Return n_files
```

### 3.3 Directory Entry Counting (`list_dir`)

```
list_dir(char *dir) → count

opendir(dir)
For each readdir entry:
  - If -dd (dirwatch==2): count all entries
  - Otherwise: skip entries starting with '.'
closedir(dir)
Return count
```

### 3.4 Symlink Handling

- By default, symlinks are **not followed** (uses `lstat` via `xstat` function pointer)
- If `ENTR_FOLLOW_SYMLINK` is set, symlinks **are followed** (uses `stat`)
- The function pointer `xstat` is set at startup:
  - If `O_PATH` or `O_SYMLINK` is defined and `ENTR_FOLLOW_SYMLINK` is not set: `xstat = lstat`
  - Otherwise: `xstat = stat`
- Symlink files are tracked with `is_symlink = 1`

### 3.5 File Limit

- Maximum files determined by `open_max`:
  - On macOS: uses `KERN_MAXFILESPERPROC` via sysctl if available, otherwise `sysconf(_SC_OPEN_MAX)`
  - On Linux: uses `fs_sysctl(INOTIFY_MAX_USER_WATCHES)` or fallback 65536
  - On BSD: uses `getrlimit(RLIMIT_NOFILE)`
  - Fallback: `OPEN_MAX` (platform header constant)
- Exceeding the limit produces a fatal error directing users to `http://eradman.com/entrproject/limits.html`
- The files array is allocated as `calloc(open_max + 1, sizeof(WatchFile *))` — the +1 provides a NULL sentinel

### 3.6 Directory Watch Mode (`-d`)

When `-d` is set:
- For each regular file in the input, its **parent directory** is also watched (via `dirname`)
- Duplicate parent directories are not added
- When a directory-level change is detected, `entr` compares directory contents via `compare_dir_contents()`
- If the directory content count changes (file added or removed), `entr` exits with code 2 and the message "directory altered"
- `-dd`: also tracks hidden files (names starting with `.`)

---

## 4. Data Structures

### 4.1 `WatchFile` (defined in `data.h`)

```c
typedef struct {
    char fn[PATH_MAX];   // Full file path
    int fd;              // File descriptor (or inotify watch descriptor on Linux)
    int is_dir;          // 1 if directory, 0 otherwise
    int is_symlink;      // 1 if symlink, 0 otherwise
    int file_count;      // Number of entries in directory (for dir comparison)
    mode_t mode;         // File mode (st_mode from stat)
    ino_t ino;           // Inode number (st_ino from stat)
} WatchFile;
```

### 4.2 Global State (defined in `entr.c`)

| Variable | Type | Purpose |
|----------|------|---------|
| `files` | `WatchFile **` | NULL-sentinel-terminated array of watched files |
| `leading_edge` | `WatchFile *` | Pointer to the first file that triggered the current event |
| `child_pid` | `pid_t` | PID of the currently running child process |
| `child_status` | `int` | Exit status of the last child process |
| `terminating` | `int` | Flag: 1 when in the process of terminating |
| `restart_signal` | `int` | Signal number used to terminate child in restart mode |
| `status_pid` | `pid_t` | PID of the awk status filter process |
| `aggressive_opt` | `int` | `-a` flag state |
| `clear_opt` | `int` | `-c` flag state (1 or 2) |
| `dirwatch_opt` | `int` | `-d` flag state (1 or 2) |
| `noninteractive_opt` | `int` | `-n` flag state |
| `oneshot_opt` | `int` | `-z` flag state |
| `postpone_opt` | `int` | `-p` flag state |
| `restart_opt` | `int` | `-r` flag state |
| `shell_opt` | `int` | `-s` flag state |
| `status_filter_opt` | `int` | `-x` flag state (1 or 2) |
| `termios_set` | `int` | Flag: 1 if terminal attributes have been saved |
| `canonical_tty` | `struct termios` | Saved terminal attributes |
| `shell` | `char *` | Shell path from `$SHELL` or `/bin/sh` |
| `shell_base` | `char *` | Basename of shell |
| `argv0` | `char *` | Name of the utility being run |
| `argv0_base` | `char *` | Basename of the utility |
| `xstat` | function pointer | `stat` or `lstat` depending on symlink configuration |

### 4.3 Macro Definitions

```c
#define NOTE_ALL    NOTE_DELETE | NOTE_WRITE | NOTE_RENAME | NOTE_TRUNCATE | NOTE_ATTRIB
#define min(a, b)   (((a) < (b)) ? (a) : (b))
#define MEMBER_SIZE(S, M) sizeof(((S *) 0)->M)
```

**Platform note**: On Linux, `NOTE_TRUNCATE` is defined as `0` in `compat.h`, making it a no-op when OR'd into `NOTE_ALL`. Only `NOTE_DELETE`, `NOTE_WRITE`, `NOTE_RENAME`, and `NOTE_ATTRIB` are active on Linux.

---

## 5. File Watching Mechanism

### 5.1 kqueue (BSD/macOS)

On BSD and macOS, `entr` uses the native `kqueue(2)` API:

1. **Create kqueue**: `kq = kqueue()`
2. **Register each file**: `watch_file(kq, file)`:
   - Opens the file with platform-specific flags:
     - **macOS**: `O_RDONLY | O_CLOEXEC | O_EVTONLY | O_SYMLINK`
     - **Linux**: `O_RDONLY | O_CLOEXEC | O_PATH | O_NOFOLLOW`
     - **Other**: `O_RDONLY | O_CLOEXEC`
   - Stores the fd in `file->fd`
   - Registers an `EVFILT_VNODE` event with flags: `EV_ADD | EV_CLEAR`
   - Monitored events: `NOTE_ALL` = `NOTE_DELETE | NOTE_WRITE | NOTE_RENAME | NOTE_TRUNCATE | NOTE_ATTRIB`
   - The `udata` field of the kevent points to the `WatchFile` struct
3. **Register STDIN** (non-interactive mode): `EVFILT_READ` on `STDIN_FILENO` with `NOTE_LOWAT=1` — this is a separate event filter for keyboard input, not VNODE file watching
4. **Event polling**: `kevent(kq, NULL, 0, evList, 32, timeout)` — returns up to 32 events

### 5.2 inotify (Linux via kqueue emulation)

On Linux, `entr` uses an inotify-based emulation of the kqueue interface (`missing/kqueue_inotify.c`):

1. **Create inotify queue**: `inotify_init1(IN_CLOEXEC)` — this becomes the "kqueue" fd
2. **Register watches**: `inotify_add_watch(kq, file->fn, IN_ALL)`:
   - `IN_ALL` = `IN_CLOSE_WRITE | IN_DELETE_SELF | IN_MOVE_SELF | IN_MOVE | IN_ATTRIB | IN_CREATE | IN_DELETE`
   - With `ENTR_INOTIFY_WORKAROUND`: adds `IN_MODIFY`
   - With symlinks (`file->is_symlink`): adds `IN_DONT_FOLLOW`
   - Watch descriptor stored in `file->fd`
3. **Event translation**: inotify events are translated to kqueue-equivalent flags:

   | inotify Event | kqueue Equivalent |
   |---------------|-------------------|
   | `IN_DELETE_SELF` | `NOTE_DELETE` |
   | `IN_CLOSE_WRITE` | `NOTE_WRITE` |
   | `IN_CREATE` | `NOTE_WRITE` |
   | `IN_DELETE` | `NOTE_WRITE` |
   | `IN_MOVE_SELF` | `NOTE_RENAME` |
   | `IN_MOVED_TO` | `NOTE_RENAME` |
   | `IN_MOVED_FROM` | `NOTE_RENAME` |
   | `IN_ATTRIB` | `NOTE_ATTRIB` |
   | `IN_MODIFY` (workaround only) | `NOTE_WRITE` |

4. **Polling**: Uses `poll(2)` on the inotify fd and optionally STDIN:
   - With timeout: `timeout_ms = timeout->tv_nsec / 1000000`
   - Without timeout: blocking poll (`-1`)
   - 50ms sub-poll for reading remaining events
5. **Event merging**: Consecutive events on the same file descriptor are merged (OR of fflags)

### 5.3 `watch_file` Function

```
watch_file(kq, file):
  1. Wait up to 1 second (10 attempts × 100ms) for the file to become accessible
  2. Open the file: fd = open(file->fn, O_RDONLY)
     - On macOS with symlink support: O_SYMLINK flag
  3. Store fd in file->fd
  4. Register kevent: EV_SET(&evSet, file->fd, EVFILT_VNODE, EV_ADD|EV_CLEAR, NOTE_ALL, 0, file)
  5. If kevent fails with ENOSPC: fatal error about kernel queue memory
  6. If kevent fails otherwise: fatal error
```

### 5.4 File Reopening

When a file is deleted or renamed:
1. The VNODE event is removed from kqueue
2. On non-Linux: the old file descriptor is closed
3. `watch_file()` is called again to re-register the file
4. This handles editor save patterns (e.g., Vim's backup + rename)

### 5.5 Directory Content Stability

`compare_dir_contents(WatchFile *file)`:
- Polls directory contents up to 5 times with 100ms delays (total 500ms max)
- Compares current `list_dir()` count against `file->file_count`
- Returns 0 if stable, 1 if still changing
- Used to debounce rapid file operations in directories

---

## 6. Event Loop (watch_loop)

### 6.1 Overview

The `watch_loop` is the core of `entr`. It manages five key concerns:

| Concern | Description |
|---------|-------------|
| `leading_edge` | Global reference to the first file that changed |
| `reopen_only` | Events requiring spin-wait for file reappear (unlink/rename). Always processed. |
| `collate_only` | Changes indicating more events likely. Watch with short timeout. |
| `do_exec` | Delay execution until all events processed. Allows editing while utility runs. |
| `dir_modified` | Count of changed files in watched directories |

### 6.2 Loop Structure

```
watch_loop(kq, argv):
  Initialize:
    evTimeout = {0, 1000000}  // 1ms timeout
    reopen_only = !aggressive_opt
    collate_only = 0
    do_exec = 0
    dir_modified = 0
    leading_edge_set = 0

  Set leading_edge = files[0]  // default

  If !postpone_opt:
    run_utility(argv)  // Execute immediately

  If !noninteractive_opt:
    Set character_tty (disable ICANON and ECHO)

main:  // GOTO label for loop continuation
  If !noninteractive_opt:
    tcsetattr(STDIN_FILENO, TCSADRAIN, &character_tty)
    termios_set = 1

  // Wait for events
  If reopen_only or collate_only:
    nev = kevent(kq, NULL, 0, evList, 32, &evTimeout)  // 1ms timeout
  Else:
    nev = kevent(kq, NULL, 0, evList, 32, NULL)  // blocking
    dir_modified = 0

  // Check for STDIN input (keyboard commands)
  For each event where filter == EVFILT_READ:
    Read character c from STDIN
    If EOF: remove STDIN from kqueue
    If ' ': do_exec = 1  (manual trigger)
    If 'q': kill(getpid(), SIGINT)  (quit)

  // Check for directory modifications
  For each VNODE event:
    If file->is_dir:
      dir_modified += compare_dir_contents(file)

  // Restore terminal
  If !noninteractive_opt:
    tcsetattr(STDIN_FILENO, TCSADRAIN, &canonical_tty)

  collate_only = 0

  // Process delete/rename events (reopen files)
  For each VNODE event:
    If NOTE_DELETE or NOTE_RENAME:
      Remove VNODE event from kqueue
      Close old fd (non-Linux)
      Re-register with watch_file()
      collate_only = 1

  // Check reopen_only — acts as gate for remaining event processing
  If reopen_only:
    reopen_only = 0
    goto main  // Skip remaining event processing

  // Process remaining events (only runs when reopen_only == 0)
  For each VNODE event (guarded by reopen_only == 0):
    If NOTE_ATTRIB and file is regular:
      If file mode changed: do_exec = 1, update mode
      If inode changed (Linux): do_exec = 1, update ino
    Else if NOTE_ATTRIB:
      continue (skip)

    If first change and not a directory:
      Set leading_edge = file
      leading_edge_set = 1

  // EV_TRACE debugging
  If EV_TRACE env set:
    Print event details to stderr

  If collate_only:
    goto main  // Wait for more events with short timeout

  // Execute utility if changes detected
  If do_exec:
    do_exec = 0
    run_utility(argv)
    If !aggressive_opt:
      reopen_only = 1
    leading_edge_set = 0

  // Directory modification handling
  If dir_modified > 0:
    terminate_utility()
    errx(2, "directory altered")

  goto main
```

### 6.3 Event Consolidation

Without `-a` (default behavior):
- After executing the utility, `reopen_only` is set to 1
- This causes the loop to use the 1ms timeout, allowing events to accumulate
- Events are processed in batch, preventing rapid-fire re-execution
- This avoids looping when editors create temporary files during save

With `-a`:
- All events trigger execution immediately
- No consolidation delay
- Useful when you want to respond to every single change

### 6.4 collate_only Mechanism

When a file is deleted or renamed:
1. The file is re-registered for watching
2. `collate_only` is set to 1
3. The loop jumps back to `main` with the 1ms timeout
4. This allows subsequent events (e.g., from version control operations) to arrive before executing
5. Once no more collation-worthy events arrive, `collate_only` resets to 0

---

## 7. Command Execution

### 7.1 `run_utility(argv)`

```
run_utility(argv):
  If restart_opt:
    terminate_utility()  // Kill existing child first

  Allocate arg_buf (ARG_MAX bytes, fallback 256KB if not defined by system headers)

  If shell_opt:
    argc = 4
    new_argv = {shell, "-c", argv[1], leading_edge->fn, NULL}
  Else:
    argc = count(argv) + 1
    new_argv = calloc(argc + 1, sizeof(char *))
    Copy argv into arg_buf, replacing '/_' with leading_edge->fn
    /_ substitution: first occurrence only, using memcpy

  pid = fork()

  If pid == 0 (child):
    If clear_opt == 1: printf("\033[2J\033[H")
    If clear_opt == 2: printf("\033[2J\033[3J\033[H")
    fflush(stdout)

    If restart_opt:
      setpgid(0, getpid())  // Create process group
      close(STDIN_FILENO)
      open(_PATH_DEVNULL, O_RDONLY)  // Redirect stdin to /dev/null

    Retry execvp up to 10 times (100ms delay each) if ETXTBSY
    If execvp fails: err(1, "exec %s")

  child_pid = pid

  If !restart_opt && !oneshot_opt:
    waitpid(child_pid, &status, 0)
    child_status = status
    print_child_status(child_status)

  free(arg_buf)
  free(new_argv)
```

### 7.2 Process Group Management (Restart Mode)

In restart mode (`-r`):
- Child process gets its own process group via `setpgid(0, getpid())`
- STDIN is closed and redirected to `/dev/null`
- This prevents shell scripts from masking signals
- `terminate_utility()` sends the restart signal to the **process group** via `killpg()`

### 7.3 `terminate_utility()`

```
terminate_utility():
  terminating = 1
  If child_pid > 0:
    killpg(child_pid, restart_signal)  // Send to process group
    waitpid(child_pid, &status, 0)     // Wait for clean exit
    child_pid = 0
  terminating = 0
```

### 7.4 ETXTBSY Handling

When an executable is being overwritten (e.g., during compilation):
- `execvp` may fail with `ETXTBSY` (text file busy)
- `entr` retries up to 10 times with 100ms delays (total 1 second max)
- This handles the race condition between writing and executing

### 7.5 Screen Clearing

| `clear_opt` | Escape Sequence | Effect |
|-------------|-----------------|--------|
| 1 | `\033[2J\033[H` | Erase display, cursor to home |
| 2 | `\033[2J\033[3J\033[H` | Erase display + scrollback buffer, cursor to home |

### 7.6 Leading Edge File Substitution

- `/_` is replaced with `leading_edge->fn` (absolute path)
- Only the **first** occurrence of `/_` is replaced
- The replacement happens in a contiguous buffer (`arg_buf`) to avoid string overflow
- `ARG_MAX` fallback is 256KB in `compat.h` when not defined by system headers. With `_GNU_SOURCE`, Linux headers may define a larger value.

---

## 8. Signal Handling

### 8.1 Signal Registration

| Signal | Handler | Flags |
|--------|---------|-------|
| `SIGINT` | `handle_exit` | `SA_RESETHAND` |
| `SIGTERM` | `handle_exit` | `SA_RESETHAND` |
| `SIGHUP` | `handle_exit` | `SA_RESETHAND` |
| `SIGCHLD` | `proc_exit` | 0 (default) |

### 8.2 `handle_exit(sig)`

```
handle_exit(sig):
  If !noninteractive_opt && termios_set:
    tcsetattr(STDIN_FILENO, TCSADRAIN, &canonical_tty)  // Restore terminal

  terminate_utility()  // Kill child process

  If status_filter_opt:
    end_log_filter()  // Close awk pipe

  If sig == SIGINT or sig == SIGHUP:
    _exit(0)  // Clean exit
  Else:
    raise(sig)  // Re-raise for other signals
```

### 8.3 `proc_exit(sig)` — SIGCHLD Handler

```
proc_exit(sig):
  saved_errno = errno

  If status_filter_opt && !terminating:
    If waitpid(status_pid, &status, WNOHANG) > 0:
      If WIFSIGNALED(status): warn, kill self SIGINT
      If WIFEXITED(status): warn, kill self SIGINT

  If waitpid(child_pid, &status, 0) != -1:
    child_status = status

    If !noninteractive_opt && termios_set:
      tcsetattr(STDIN_FILENO, TCSADRAIN, &canonical_tty)

    If oneshot_opt && !terminating:
      If restart_opt:
        // In restart+oneshot mode, wait for next event
        // (handled by returning to watch_loop)
      Else:
        print_child_status(child_status)
        If WIFSIGNALED: _exit(128 + WTERMSIG(child_status))
        Else: _exit(WEXITSTATUS(child_status))

  errno = saved_errno
```

### 8.4 Restart Signal Configuration

Default: `SIGTERM`

Configurable via `ENTR_RESTART_SIGNAL` environment variable:
- Supported names: `HUP`, `INT`, `QUIT`, `TERM`, `USR1`, `USR2`
- `SIG` prefix is optional (e.g., both `TERM` and `SIGTERM` work)
- Invalid values cause fatal error: "unrecognized signal"

**⚠️ Known Bug**: The source code contains a bug in `set_restart_signal()` where the loop condition `signum[i] < 6` compares the **signal number value** (not the index) against 6. Since SIGTERM=15, SIGUSR1=10, and SIGUSR2=12, these signals can never be matched via `ENTR_RESTART_SIGNAL`. Only HUP (1), INT (2), and QUIT (3) work. The default SIGTERM still functions because it's set before the loop.

---

## 9. Terminal Management

### 9.1 TTY Handling

In interactive mode (default, no `-n`):

1. **Startup**:
   - Open `/dev/tty` (or `_PATH_TTY`)
   - If fd > STDIN_FILENO: `dup2(ttyfd, STDIN_FILENO)`
   - Save terminal attributes in `canonical_tty`
   - If `tcgetattr` fails: fatal error suggesting `-n`

2. **During watch loop**:
   - Set character mode: disable `ICANON` and `ECHO` (for single-key input)
   - Restore canonical mode while utility is running

3. **Keyboard commands**:
   - `<space>`: Trigger immediate execution (or restart in `-r` mode)
   - `q`: Quit (equivalent to Ctrl-C)

4. **Cleanup**:
   - Terminal attributes are restored on exit via `handle_exit`
   - `SA_RESETHAND` ensures the handler runs only once

### 9.2 STDIN Redirection

- In restart mode (`-r`): STDIN is closed and redirected to `/dev/null` for the child process
- This prevents the child from consuming keyboard input intended for `entr`
- `entr` maintains its own STDIN from the TTY for keyboard commands

### 9.3 Non-Interactive Mode (`-n`)

- No TTY is opened
- No terminal attribute changes
- No keyboard input processing
- `EVFILT_READ` on STDIN is not registered
- Useful for scripts, CI/CD, and headless environments

---

## 10. Status Filter Subsystem (`-x`)

### 10.1 Overview

The `-x` option enables formatted exit status output via a persistent `awk` process. This provides machine-readable output for integration with other tools.

### 10.2 Status Script

- Path determined by `$ENTR_STATUS_SCRIPT`, default: `$HOME/.entr/status.awk`
- If the script doesn't exist, `entr` creates a default and prints `"entr: created '<path>'"` to **stdout** (not stderr)

```awk
# http://eradman.com/entrproject/status-filters.html
/^signal/ { print $3, "terminated by signal", $2; }
/^exit/ { print $3, "returned exit code", $2; }
```

### 10.3 Message Format

Status messages are pipe-delimited (`|`):

| Event | Format |
|-------|--------|
| Normal exit | `exit\|<code>\|<utility_name>\n` |
| Signal termination | `signal\|<signum>\|<utility_name>\n` |

### 10.4 `start_log_filter(safe)`

```
start_log_filter(safe):
  Resolve awk_script path
  create_dir(xdirname(awk_script))
  install_file(awk_script, default_content)

  Build awk command:
    argv = {"/usr/bin/awk", "-F", "|", "-f", awk_script, "-safe"/"-S", NULL}
    If safe == 2: remove safety flag (allow system() calls)

  pipe(status_stdin_pipe)
  status_pid = fork()

  If child:
    Close write end of pipe
    dup2(read end, STDIN_FILENO)
    execvp("awk", argv)

  Close read end of pipe
```

### 10.5 `write_log_filter(input, len)`

- Writes formatted status messages to the awk process via the pipe
- Called from `print_child_status()`

### 10.6 `end_log_filter()`

- Closes the write end of the pipe
- Kills the awk process with `SIGKILL`

### 10.7 Safety Modes

| `-x` Count | awk Flag | Effect |
|------------|----------|--------|
| 1 | `-safe` (BSD) / `-S` (Linux) | Shell commands (`system()`) are blocked |
| 2 | (none) | Shell commands are allowed |

### 10.8 Compatibility

- `-r` and `-x` are **mutually exclusive** (fatal error if combined)
- If the status process terminates unexpectedly, `entr` sends itself `SIGINT`

---

## 11. Environment Variables

| Variable | Purpose | Default |
|----------|---------|---------|
| `ENTR_STATUS_SCRIPT` | Path to awk status filter script | `$HOME/.entr/status.awk` |
| `ENTR_RESTART_SIGNAL` | Signal to terminate child in restart mode | `SIGTERM` |
| `ENTR_FOLLOW_SYMLINK` | If set, follow symlinks (use `stat` instead of `lstat`) | Not set (symlinks not followed) |
| `ENTR_INOTIFY_WORKAROUND` | Enable workaround for broken inotify (Docker, WSL) | Not set |
| `ENTR_INOTIFY_SYMLINK` | Print symlink monitoring warning on Linux (actual monitoring is always enabled based on `S_ISLNK()`) | Not set |
| `EV_TRACE` | Print file system event details to stderr | Not set |
| `SHELL` | Shell to use with `-s` flag | `/bin/sh` |
| `PAGER` | Set to `/bin/cat` to prevent interactive paging | N/A |
| `TARGET_OS` | Override `uname` output for configure script | `uname` output |

### 11.1 EV_TRACE Output

When `EV_TRACE` is set, each event produces stderr output:
```
<index>/<total>: fflags: 0x<hex> <d|r> <mode> <filename>
```
Where `<d|r>` indicates directory or regular file.

---

## 12. Platform Abstraction Layer

### 12.1 kqueue_inotify.c (Linux Compatibility)

This file provides a kqueue-compatible interface using Linux's inotify:

**Functions provided:**
- `kqueue()` → Creates inotify instance
- `kevent()` → Translates inotify events to kqueue format

**Key behaviors:**
- Maintains a `read_stdin` flag for STDIN monitoring
- `file_by_descriptor(wd)` → Looks up WatchFile by inotify watch descriptor
- `fs_sysctl(INOTIFY_MAX_USER_WATCHES)` → Reads `/proc/sys/fs/inotify/max_user_watches`
- Event buffer: `EVENT_BUF_LEN = 32 * (sizeof(inotify_event) + 16)`

### 12.2 Missing Libraries

| File | Purpose | License |
|------|---------|---------|
| `missing/compat.h` | Feature detection macros | ISC |
| `missing/kqueue_inotify.c` | kqueue emulation via inotify | ISC |
| `missing/strlcpy.c` | `strlcpy` for systems without it | ISC (Todd C. Miller) |
| `missing/sys/event.h` | kqueue header for Linux | BSD-2-Clause (Jonathan Lemon) |
| `missing/sys/sysctl.h` | Empty stub for Linux | N/A |

### 12.3 Platform-Specific Makefiles

| Makefile | Platform | Key Differences |
|----------|----------|-----------------|
| `Makefile.bsd` | OpenBSD, NetBSD, DragonFlyBSD | Base makefile, no compat layer |
| `Makefile.freebsd` | FreeBSD | Sets `MANPREFIX` to share/man |
| `Makefile.macos` | macOS | Adds `-D_DARWIN_C_SOURCE`, `-framework CoreFoundation` |
| `Makefile.linux` | Linux (glibc) | Adds `-D_GNU_SOURCE -D_LINUX_PORT -Imissing`, includes `kqueue_inotify.c` |
| `Makefile.linux-compat` | Linux (musl, older glibc) | Like linux but without `_GNU_SOURCE` |

### 12.4 `configure` Script

```sh
#!/bin/sh
# Detects platform via uname (or $TARGET_OS)
# Tests for strlcpy availability via compile test with -D_GNU_SOURCE
# Copies appropriate Makefile to Makefile
```

Platform detection:
- `Darwin` → `Makefile.macos`
- `FreeBSD` → `Makefile.freebsd`
- `Linux` → Compile test with `cc -D_GNU_SOURCE` to check `strlcpy` availability → `Makefile.linux` (if available) or `Makefile.linux-compat` (includes `missing/strlcpy.c`)
- Default → `Makefile.bsd`

---

## 13. Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Normal termination after receiving `SIGINT` |
| 1 | No regular files provided as input, or an error occurred |
| 2 | Files were added or removed from a watched directory (`-d` mode) |
| 128+signum | Child process terminated by signal (when `-z` is used) |
| child exit code | Child process exit code (when `-z` is used) |

### 13.1 Exit Code Behavior by Mode

| Mode | Behavior |
|------|----------|
| Default | Returns 0 on SIGINT |
| `-z` | Returns child's exit code; if child killed by signal, returns 128+signum |
| `-z` + `-r` | Restarts on events; exits after child completes without events |
| `-d` | Returns 2 if directory contents change |

---

## 14. Error Handling

### 14.1 Fatal Errors (exit 1)

- No arguments provided
- STDIN is a TTY
- No regular files in input
- Too many files (exceeds `open_max`)
- Cannot create kqueue
- Cannot register kevent (ENOSPC or other)
- Cannot fork child process
- Cannot get terminal attributes (suggests `-n`)
- `-r` combined with `-x`
- `-s` with multiple arguments
- Invalid `ENTR_RESTART_SIGNAL` value
- Cannot execute awk for status filter
- Cannot open directory

### 14.2 Warnings (non-fatal)

- Cannot stat a file (skipped)
- Cannot dup2 to stdin
- Failed to register stdin kevent
- Status process killed by signal
- Status process terminated

### 14.3 Error Messages

All errors use `err(3)` / `errx(3)` / `warn(3)` / `warnx(3)` from `<err.h>`:
- `err()`: prints program name, message, and `strerror(errno)`
- `errx()`: prints program name and message only
- `warn()`: like `err()` but doesn't exit
- `warnx()`: like `errx()` but doesn't exit

---

## 15. Build System

### 15.1 Compilation

```sh
./configure              # Selects platform Makefile
make                     # Builds 'entr' binary
make test                # Quick smoke test (runs entr with EV_TRACE)
make check               # Full system test suite
make install             # Installs to $PREFIX/bin and man page
make uninstall           # Removes installed files
make clean               # Removes build artifacts
make distclean           # Removes build artifacts + Makefile
make format              # Runs clang-format on source
```

### 15.2 Build Variables

| Variable | Default | Purpose |
|----------|---------|---------|
| `CC` | `cc` | C compiler |
| `CFLAGS` | (empty) | Compiler flags |
| `CPPFLAGS` | platform-specific | Preprocessor flags |
| `LDFLAGS` | (empty) | Linker flags |
| `PREFIX` | `/usr/local` | Installation prefix |
| `MANPREFIX` | `${PREFIX}/man` (BSD) or `${PREFIX}/share/man` (Linux/FreeBSD) | Man page prefix |
| `DESTDIR` | (empty) | Staged installation root |
| `RELEASE` | `5.7` (in Makefile) | Release version string |

### 15.3 Compilation Units

The build produces three object files:
1. `compat.o` — Concatenation of missing/*.c (generated dynamically)
2. `status.o` — Status filter subsystem
3. `entr.o` — Main program

### 15.4 Installation Layout

```
$PREFIX/bin/entr              # Binary
$MANPREFIX/man1/entr.1        # Man page
```

### 15.5 Clang-Format Configuration

The `.clang-format` file specifies:
- BasedOnStyle: LLVM
- IndentWidth: 8
- UseTab: Always
- ColumnLimit: 100
- BreakBeforeBraces: Linux
- AllowShortFunctionsOnASingleLine: None
- SortIncludes: false

---

## 16. Test Suite

### 16.1 System Test (`system_test.sh`)

The test suite is a bash script requiring: `file`, `pgrep`, `git`, `vim`, `tmux`, and `gawk` (on Linux).

### 16.2 Test Structure

```
try "description"    — Begin a test
assert "$a" "$b"     — Compare values
skip "reason"        — Skip test
zz                   — sleep 0.25 (event settling)
setup                — Reset test directory
```

### 16.3 Test Categories

#### Fast Tests
- No arguments → usage message
- `-h` flag → option summary
- No input (empty pipe) → exit 1
- Empty input → exit 1
- No regular files → exit 1
- Invalid signal names → exit 1
- `-r` and `-c` with no utility → exit 1

#### Status Message Tests
- Default status script installation
- `-x` + `-r` incompatibility
- Unsafe status script blocking
- Unsafe status script with `-xx`
- Custom status script formatting
- Shell option with signal termination
- Status process termination detection

#### File System Tests
- Execute on file modification
- Execute on file truncation
- Execute on file permission change
- Execute on Vim save (with backup, nowritebackup)
- Execute on git checkout (mass revert)
- Directory watch mode (`-d`)
- Directory watch with Vim
- Directory watch with hidden files (`-dd`)
- Symlink change detection
- File substitution (`/_`)
- Shell option (`-s`)
- Restart mode (`-r`)
- Custom restart signal
- Postpone option (`-p`)
- Aggressive mode (`-a`)
- One-shot mode (`-z`)
- Interactive TTY execution
- Process group signal propagation
- Subprocess cleanup on file removal

#### Terminal Tests
- Non-interactive mode (`-n`)
- Keyboard commands (space, q)

#### Extra-Slow Tests (timeout-dependent)
- Aggressive mode with running utility
- Subprocess termination on file removal in restart mode

### 16.4 Test Infrastructure

- Uses `tmux` for terminal tests
- Uses `vim -e -s` for editor simulation
- Uses `git` for version control operations
- Temporary directory: `$TMPDIR/entr-system-test-XXXXXX`
- Cleanup: trap on EXIT removes temp dir, kills tmux, restores TTY

---

## 17. Source File Inventory

### 17.1 Source Files

| File | Lines | Purpose |
|------|-------|---------|
| `entr.c` | 856 | Main program: option parsing, input processing, watch loop, command execution, signal handling |
| `data.h` | 34 | `WatchFile` struct definition, global file array declaration |
| `status.c` | 136 | Status filter subsystem: awk process management, file/directory utilities |
| `status.h` | 24 | Status function declarations |
| `entr.1` | 209 | Man page (mdoc format) |
| `system_test.sh` | 619 | System test suite |

### 17.2 Compatibility Layer

| File | Lines | Purpose |
|------|-------|---------|
| `missing/kqueue_inotify.c` | 251 | kqueue emulation via inotify for Linux |
| `missing/strlcpy.c` | 49 | `strlcpy` implementation for systems without it |
| `missing/compat.h` | 19 | Feature detection and compatibility macros |
| `missing/sys/event.h` | 81 | kqueue header for Linux (kevent struct, constants) |
| `missing/sys/sysctl.h` | 1 | Empty stub |

### 17.3 Total

- **1,451 lines of C** (all source files)
- **620 lines of bash** (test suite)
- **210 lines** (man page)

---

## 18. Known Limitations & Workarounds

### 18.1 inotify Limitations (Linux/Docker/WSL)

- Incomplete inotify support on **Windows Subsystem for Linux** and **Docker for Mac**
- Workaround: set `ENTR_INOTIFY_WORKAROUND=1`
- This adds `IN_MODIFY` to the inotify mask (normally not needed)

### 18.2 File Descriptor Limits

- kqueue/inotify may hit kernel limits
- macOS: `KERN_MAXFILESPERPROC` via sysctl or `sysconf(_SC_OPEN_MAX)`
- Linux: `INOTIFY_MAX_USER_WATCHES` via sysctl or fallback 65536
- BSD: `getrlimit(RLIMIT_NOFILE)`
- Documentation: `http://eradman.com/entrproject/limits.html`

### 18.3 NFS

- `NOTE_RENAME` events may behave differently on NFS mounts
- The `IN_MOVE_SELF` inotify event only occurs on Linux NFS mounts

### 18.4 Editor Compatibility

- **Vim**: Handles backup, nowritebackup, and swap file patterns
- **Emacs**: Works with default save behavior
- The 1ms timeout and collation mechanism handles editor temp files

### 18.5 Pledge (OpenBSD)

On OpenBSD, `entr` uses `pledge("stdio rpath tty proc exec", NULL)` to restrict system calls after initialization.

### 18.6 Atomic Operations

- File saves that involve delete+create (common in editors) are handled by the reopen mechanism
- The `compare_dir_contents` function debounces rapid directory changes with a 500ms window

---

## 19. Release History

### Version 5.8 (March 2, 2026)
- MacOS: set open_max limit using MAXFILESPERPROC
- Add usage hint and '-h' flag to display option summary
- Add return value checks for malloc(3) and pipe(2)
- Make signal number configurable with ENTR_RESTART_SIGNAL
- Monitor symlinks on Linux and MacOS
- Avoid expanding filenames using realpath(3)
- Linux: return correct status if poll(2) is interrupted
- Always accept directories as input, making '-d' flag optional

### Version 5.7 (February 6, 2025)
- Update MANPREFIX for FreeBSD
- Format source using clang-format

### Version 5.6 (May 16, 2024)
- New -x option for formatted exit status output using a persistent awk process
- Allow signal to be specified for restart mode

### Version 5.5 (January 2, 2024)
- Remove unused unit test conditional
- Set open file limit on MacOS

### Version 5.4 (August 1, 2023)
- 'make test' runs a quick smoketest, 'make check' runs regressions
- Set IN_CLOEXEC only for inotify_init
- Unconditionally try to set soft file limit to 2^16 on MacOS
- Use non-reentrant calls sparingly in signal handlers
- configure: use TARGET_OS to override uname

### Version 5.3 (January 20, 2023)
- Symlink changes detected on Linux (warning controlled by 'ENTR_INOTIFY_SYMLINK')
- Use /dev/null rather than closed pipe for stdin in -r mode
- Utilize O_CLOEXEC/FD_CLOEXEC for descriptor leaks
- Remove C unit tests
- Only respond to attribute/inode changes on Linux

### Version 5.2 (May 05, 2022)
- Update strlcpy for Linux
- Detect file deletion from directories on Linux
- Print signal that terminated child with '-s'
- Return 128+signal with '-z'
- Ensure terminal settings reset with '-z'

### Version 5.1 (December 28, 2021)
- Detect files moved to/from directories on Linux
- Allow hidden directory entries with '-d' twice
- Only reset terminal settings if they were changed

### Older versions
See `NEWS` file for complete history from 1.0 (April 12, 2012) through 5.0.

---

## Appendix A: kevent Structure

```c
struct kevent {
    uintptr_t ident;     // File descriptor or watch descriptor
    short     filter;    // EVFILT_VNODE or EVFILT_READ
    u_short   flags;     // EV_ADD, EV_DELETE, EV_CLEAR
    u_int     fflags;    // NOTE_DELETE, NOTE_WRITE, etc.
    intptr_t  data;      // Filter-specific data
    void      *udata;    // User data (WatchFile pointer)
};
```

## Appendix B: inotify Event Structure

```c
struct inotify_event {
    int      wd;        // Watch descriptor
    uint32_t mask;      // Event mask
    uint32_t cookie;    // Cookie for rename pairs
    uint32_t len;       // Length of name field
    char     name[];    // Optional filename (for directory events)
};
```

## Appendix C: ANSI Escape Sequences

| Sequence | Purpose |
|----------|---------|
| `\033[2J` | Erase entire display |
| `\033[3J` | Erase scrollback buffer |
| `\033[H` | Move cursor to home position (1,1) |

## Appendix D: Process Lifecycle

```
                    ┌─────────────┐
                    │   startup   │
                    └──────┬──────┘
                           │
                    ┌──────▼──────┐
                    │ parse args  │
                    │ setup sigs  │
                    │ read STDIN  │
                    │ watch files │
                    └──────┬──────┘
                           │
                    ┌──────▼──────┐
              ┌─────│  watch_loop │─────┐
              │     └──────┬──────┘     │
              │            │            │
              │     ┌──────▼──────┐     │
              │     │ kevent/poll │     │
              │     └──────┬──────┘     │
              │            │            │
              │     ┌──────▼──────┐     │
              │     │  process    │     │
              │     │  events     │     │
              │     └──────┬──────┘     │
              │            │            │
              │     ┌──────▼──────┐     │
              │     │run_utility  │     │
              │     │  fork+exec  │     │
              │     └──────┬──────┘     │
              │            │            │
              └────────────┘            │
                                        │
                                 ┌──────▼──────┐
                                 │   SIGINT    │
                                 │   handle_   │
                                 │   exit      │
                                 └──────┬──────┘
                                        │
                                 ┌──────▼──────┐
                                 │   _exit(0)  │
                                 └─────────────┘
```

---

*This specification covers entr version 5.8, the complete C implementation in the `entr/` subdirectory. Total source: 1,451 lines of C across 9 source files.*
