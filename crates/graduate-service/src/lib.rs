//! `graduate`'s effect crate: `handle` answers every command. It reads the
//! world, asks `graduate_core` what to do, and does it; the binary calls it
//! in-process, and with `serve` a server calls it for a client.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use graduate_core::{
    Answer, Fault, Finding, Refusal, Request, catalog,
    init::{self, Demo, Seen},
};

mod git;

/// Answers `request`: the one function every command runs through.
pub fn handle(request: Request) -> Answer {
    match request {
        Request::Doctor => Answer::Doctor { findings: doctor() },
        Request::Catalog => Answer::Catalog {
            version: catalog::VERSION,
            entries: catalog::ENTRIES.to_vec(),
        },
        Request::Init { demo, dir, dry_run } => match initialise(&demo, Path::new(&dir), dry_run) {
            Ok(answer) => answer,
            Err(fault) => Answer::refused(vec![fault]),
        },
    }
}

/// What this machine lacks to run graduate.
fn doctor() -> Vec<Finding> {
    match git::version() {
        Ok(_) => Vec::new(),
        Err(why) => vec![Finding {
            finding: format!("`git --version` fails: {why}"),
            fix: String::from("install git and put it on PATH"),
        }],
    }
}

/// `graduate init`: reads the product, decides, fetches the demo before
/// any file is written, then writes each file whole.
fn initialise(demo: &Demo, dir: &Path, dry_run: bool) -> Result<Answer, Fault> {
    if !dir.is_dir() {
        return Err(Fault {
            code: Refusal::NoProduct,
            message: format!("--dir {} is not a directory", dir.display()),
            fix: String::from("run init in the product's repository, or give its path as --dir"),
        });
    }
    let checkout = dir.join(demo.checkout());
    let seen = Seen {
        config: read(&dir.join(init::CONFIG))?,
        files: init::EMPTY.map(|(p, _)| dir.join(p).exists()),
        gitignore: read(&dir.join(init::GITIGNORE))?,
        checkout_at: git::head(&checkout),
    };
    let plan = init::plan(demo, &seen)?;
    if !dry_run {
        if plan.fetch {
            fetch(demo, &checkout)?;
        }
        for write in &plan.writes {
            write_whole(&dir.join(write.path), &write.text)?;
        }
    }
    Ok(Answer::init(demo, &plan, dry_run))
}

/// Clones the demo beside `checkout`, checks its commit out, and renames it
/// into place, so a kill leaves no half checkout where one is looked for.
fn fetch(demo: &Demo, checkout: &Path) -> Result<(), Fault> {
    let parent = checkout.parent().unwrap_or(checkout);
    fs::create_dir_all(parent).map_err(|e| io_fault(parent, &e))?;
    let partial = parent.join(format!(".{}.partial", demo.commit()));
    remove_dir(&partial)?;
    let fetched = git::clone(demo.url(), &partial)
        .map_err(|why| Fault {
            code: Refusal::DemoUnreachable,
            message: format!("git could not clone {}: {why}", demo.url()),
            fix: String::from(
                "check the URL and that `git clone <url>` works on this machine (its network and credentials)",
            ),
        })
        .and_then(|_| {
            git::check_out(&partial, demo.commit()).map_err(|why| Fault {
                code: Refusal::NoSuchCommit,
                message: format!("{} has no commit {}: {why}", demo.url(), demo.commit()),
                fix: String::from(
                    "give a commit the demo has: `git log` in a clone of it lists them, in full with `--format=%H`",
                ),
            })
        });
    if let Err(fault) = fetched {
        remove_dir(&partial)?;
        return Err(fault);
    }
    remove_dir(checkout)?;
    fs::rename(&partial, checkout).map_err(|e| io_fault(checkout, &e))
}

/// A file's text, or `None` where it does not exist.
fn read(path: &Path) -> Result<Option<String>, Fault> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_fault(path, &e)),
    }
}

/// Writes `text` to a temp file beside `path` and renames it over `path`.
fn write_whole(path: &Path, text: &str) -> Result<(), Fault> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| io_fault(parent, &e))?;
    }
    let mut temp = PathBuf::from(path);
    temp.as_mut_os_string().push(".graduate-tmp");
    fs::write(&temp, text).map_err(|e| io_fault(&temp, &e))?;
    fs::rename(&temp, path).map_err(|e| io_fault(path, &e))
}

/// Removes a directory of graduate's own, where it exists.
fn remove_dir(path: &Path) -> Result<(), Fault> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(io_fault(path, &e)),
        _ => Ok(()),
    }
}

/// The refusal of a read or write the system failed.
fn io_fault(path: &Path, error: &io::Error) -> Fault {
    Fault {
        code: Refusal::Io,
        message: format!("{}: {error}", path.display()),
        fix: String::from("make the path readable and writable, then run the command again"),
    }
}
