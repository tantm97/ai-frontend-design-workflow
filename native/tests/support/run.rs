//! A binary test's run of `dfw` to its end. A test file that uses it includes it next to
//! `support/home.rs`: `#[path = "support/run.rs"] mod run;`.

use std::io::Write;
use std::process::{Command, Output, Stdio};
use std::time::Instant;

use crate::home;

/// Runs `cmd` with `stdin` (then closed) and returns what it printed. For a run without an answer
/// on stdout the time, the exit code and stderr are printed: cargo shows them when the test fails,
/// and an answer that was due is then explained (a hook at its limit says so on stderr).
pub fn run(mut cmd: Command, stdin: &str) -> Output {
    let began = Instant::now();
    let mut child = home::start(
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped()),
    );
    // A command that does not read its stdin may have closed it already.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    let out = child.wait_with_output().unwrap();
    if out.stdout.is_empty() {
        eprintln!(
            "no answer from dfw {:?} after {} ms ({}); stderr: {}",
            cmd.get_args().collect::<Vec<_>>(),
            began.elapsed().as_millis(),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    out
}
