use std::fs;
use std::os::unix::io::FromRawFd;
use std::process::Command;
use tempfile::tempdir;

/// Helper to run entr with arguments and piped input.
/// Writes stdin into a pipe before spawning, avoiding BrokenPipe races.
fn run_entr(input: &str, args: &[&str]) -> std::process::Output {
    run_entr_with_env(input, args, &[])
}

/// Helper to run entr with extra environment variables (for child process only)
fn run_entr_with_env(
    input: &str,
    args: &[&str],
    env_vars: &[(&str, &str)],
) -> std::process::Output {
    // Create a pipe and write all input before spawning entr
    let mut pipe_fds = [-1i32; 2];
    unsafe {
        libc::pipe(pipe_fds.as_mut_ptr());
        let input_bytes = input.as_bytes();
        libc::write(
            pipe_fds[1],
            input_bytes.as_ptr() as *const libc::c_void,
            input_bytes.len(),
        );
        libc::close(pipe_fds[1]);
    }

    // Pass the read end of the pipe as stdin
    let stdin = unsafe { std::process::Stdio::from_raw_fd(pipe_fds[0]) };

    let mut cmd = Command::new(env!("CARGO_BIN_EXE_entr"));
    cmd.args(args)
        .stdin(stdin)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for &(key, val) in env_vars {
        cmd.env(key, val);
    }
    cmd.output().expect("Failed to run entr")
}

#[test]
fn test_no_arguments() {
    let output = Command::new(env!("CARGO_BIN_EXE_entr"))
        .output()
        .expect("Failed to run entr");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("usage"));
}

#[test]
fn test_help_flag() {
    let output = Command::new(env!("CARGO_BIN_EXE_entr"))
        .arg("-h")
        .output()
        .expect("Failed to run entr");

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("summary"));
    assert!(stdout.contains("-a"));
    assert!(stdout.contains("-r"));
    assert!(stdout.contains("-h"));
}

#[test]
fn test_no_regular_files() {
    // Create a temp file, then delete it so stat fails
    let dir = tempdir().unwrap();
    let file = dir.path().join("deleted.txt");
    fs::write(&file, "test").unwrap();
    let path = file.display().to_string();
    fs::remove_file(&file).unwrap();

    let output = run_entr(&format!("{}\n", path), &["cat"]);

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("No regular files"));
}

#[test]
fn test_restart_status_conflict() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("test.txt");
    fs::write(&file, "test").unwrap();

    let input = format!("{}\n", file.display());
    let output = run_entr(&input, &["-r", "-x", "echo", "test"]);

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("-r and -x may not be combined"));
}

#[test]
fn test_shell_requires_single_arg() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("test.txt");
    fs::write(&file, "test").unwrap();

    let input = format!("{}\n", file.display());
    let output = run_entr(&input, &["-s", "echo", "test"]);

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("-s requires commands"));
}

#[test]
fn test_unrecognized_signal() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("test.txt");
    fs::write(&file, "test").unwrap();

    // Pass invalid signal via child env only, avoiding global pollution
    let input = format!("{}\n", file.display());
    let output = run_entr_with_env(
        &input,
        &["echo", "test"],
        &[("ENTR_RESTART_SIGNAL", "INVALID")],
    );

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unrecognized signal"));
}

#[test]
fn test_file_substitution() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("test.txt");
    fs::write(&file, "substituted").unwrap();

    let input = format!("{}\n", file.display());
    // Use -z to exit after first execution
    let output = run_entr(&input, &["-z", "cat", "/_"]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("substituted"));
}

#[test]
fn test_shell_mode() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("test.txt");
    fs::write(&file, "shell test").unwrap();

    let input = format!("{}\n", file.display());
    // Use -z to exit after first execution
    // In shell mode, $0 is the file path
    let output = run_entr(&input, &["-z", "-s", "cat \"$0\""]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("shell test"));
}

#[test]
fn test_noninteractive_mode() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("test.txt");
    fs::write(&file, "noninteractive").unwrap();

    let input = format!("{}\n", file.display());
    // -n is noninteractive, -z is oneshot (exit after first run)
    let output = run_entr(&input, &["-n", "-z", "cat", "/_"]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("noninteractive"));
}

#[test]
fn test_postpone_mode() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("test.txt");
    fs::write(&file, "postpone").unwrap();

    let input = format!("{}\n", file.display());
    // With -p, the command should NOT execute immediately
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_entr"));
    cmd.args(["-p", "-n", "cat", "/_"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    let mut child = cmd.spawn().expect("Failed to spawn entr");

    // Send input and close stdin
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(input.as_bytes()); // ignore BrokenPipe
        let _ = stdin.flush();
    }

    // Kill after short delay (shouldn't have executed yet)
    std::thread::sleep(std::time::Duration::from_millis(200));
    let _ = child.kill();
    let output = child.wait_with_output().expect("Failed to collect output");

    // In postpone mode, stdout should be empty since we haven't modified the file
    assert!(
        output.stdout.is_empty(),
        "postpone mode should not execute before an event, got: {}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn test_invalid_signal() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("test.txt");
    fs::write(&file, "test").unwrap();

    // Pass invalid signal via child env only, avoiding global pollution
    let input = format!("{}\n", file.display());
    let output = run_entr_with_env(
        &input,
        &["echo", "test"],
        &[("ENTR_RESTART_SIGNAL", "BADSIG")],
    );

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unrecognized signal"));
}
