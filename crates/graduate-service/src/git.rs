//! The `git` commands graduate runs: the only place that builds their
//! command lines.

use std::{path::Path, process::Command};

/// `git --version`'s line.
pub fn version() -> Result<String, String> {
    run(Command::new("git").arg("--version"))
}

/// The commit `dir`'s checkout is at, where `dir` is a checkout.
pub fn head(dir: &Path) -> Option<String> {
    if !dir.join(".git").exists() {
        return None;
    }
    run(Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"]))
    .ok()
}

/// Clones `url` into `into`, with no checkout.
pub fn clone(url: &str, into: &Path) -> Result<String, String> {
    run(Command::new("git")
        .args(["clone", "--quiet", "--no-checkout", "--", url])
        .arg(into))
}

/// Checks `commit` out, detached, in the clone `dir`: refused where the
/// clone has no such commit.
pub fn check_out(dir: &Path, commit: &str) -> Result<String, String> {
    let object = format!("{commit}^{{commit}}");
    run(Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["cat-file", "-e", &object]))
    .map_err(|_| String::from("no such commit in the clone"))?;
    run(Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["checkout", "--quiet", "--detach", commit]))
}

/// Runs `command`: its stdout, trimmed, or what it said on stderr.
fn run(command: &mut Command) -> Result<String, String> {
    match command.output() {
        Ok(output) if output.status.success() => {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
        }
        Ok(output) => Err(String::from_utf8_lossy(&output.stderr).trim().to_owned()),
        Err(error) => Err(error.to_string()),
    }
}
