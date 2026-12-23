//! Capture a child invocation and enforce its deadline without pipe deadlocks.

use std::fs::{self, File};
use std::io;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

/// The files and exit status left by one completed or timed-out child.
pub(crate) struct Captured {
    pub status: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

pub(crate) fn capture(
    command: &mut Command,
    scratch: &Path,
    input: &[u8],
    timeout: Duration,
) -> io::Result<Captured> {
    let stdin = scratch.join("stdin");
    let stdout = scratch.join("stdout");
    let stderr = scratch.join("stderr");
    fs::write(&stdin, input)?;
    let mut child = command
        .stdin(File::open(stdin)?)
        .stdout(File::create(&stdout)?)
        .stderr(File::create(&stderr)?)
        .process_group(0)
        .spawn()?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(
                status
                    .code()
                    .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)),
            );
        }
        if start.elapsed() >= timeout {
            // The child still owns its PID and started a group of that ID. Reap only after
            // signaling the group, so a grandchild cannot outlive a timed-out invocation.
            let _ = unsafe { kill(-(child.id() as i32), 9) };
            let _ = child.kill();
            child.wait()?;
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    Ok(Captured {
        status,
        stdout: fs::read(stdout)?,
        stderr: fs::read(stderr)?,
    })
}

pub(crate) fn test_command(words: &[String], test: &str) -> Command {
    let mut command = Command::new(&words[0]);
    let (krate, name) = test.split_once("::").expect("validated test name");
    command.args(&words[1..]).args([krate, name]);
    command
}
