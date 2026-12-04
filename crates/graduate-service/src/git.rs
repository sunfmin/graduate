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
    in_dir(dir, &["rev-parse", "HEAD"]).ok()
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
    in_dir(dir, &["cat-file", "-e", &format!("{commit}^{{commit}}")])
        .map_err(|_| String::from("no such commit in the clone"))?;
    in_dir(dir, &["checkout", "--quiet", "--detach", commit])
}

/// Every file of the clone `dir` at `commit`, as git names it.
pub fn files(dir: &Path, commit: &str) -> Result<Vec<String>, String> {
    let listed = bytes(git_in(dir).args(["ls-tree", "-r", "-z", "--name-only", commit]))?;
    Ok(names(&listed))
}

/// The names of a `-z` listing.
fn names(listed: &[u8]) -> Vec<String> {
    listed
        .split(|b| *b == 0)
        .filter(|name| !name.is_empty())
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .collect()
}

/// The bytes of `path` at `commit` in the clone `dir`.
pub fn blob(dir: &Path, commit: &str, path: &str) -> Result<Vec<u8>, String> {
    bytes(git_in(dir).args(["cat-file", "blob", &format!("{commit}:{path}")]))
}

/// The paths changed from `commit` to `head` in the checkout `dir`, as git
/// names them from its top: `None` where `commit` is neither `head` nor an
/// ancestor of it, or no commit the checkout has.
pub fn changed_since(dir: &Path, commit: &str, head: &str) -> Option<Vec<String>> {
    in_dir(dir, &["merge-base", "--is-ancestor", commit, head]).ok()?;
    let listed =
        bytes(git_in(dir).args(["diff", "--name-only", "--no-renames", "-z", commit, head]));
    listed.ok().map(|listed| names(&listed))
}

/// Runs `git -C dir <args>`.
fn in_dir(dir: &Path, args: &[&str]) -> Result<String, String> {
    run(git_in(dir).args(args))
}

/// `git -C dir`, to which a command's arguments are added.
fn git_in(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command
}

/// Runs `command`: its stdout, trimmed, or what it said on stderr.
fn run(command: &mut Command) -> Result<String, String> {
    bytes(command).map(|out| String::from_utf8_lossy(&out).trim().to_owned())
}

/// Runs `command`: its stdout as it is, or what it said on stderr.
fn bytes(command: &mut Command) -> Result<Vec<u8>, String> {
    match command.output() {
        Ok(output) if output.status.success() => Ok(output.stdout),
        Ok(output) => Err(String::from_utf8_lossy(&output.stderr).trim().to_owned()),
        Err(error) => Err(error.to_string()),
    }
}
