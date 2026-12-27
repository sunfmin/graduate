//! `graduate`'s effect crate: `handle` answers every command. It reads the
//! world, asks `graduate_core` what to do, and does it; the binary calls it
//! in-process, and with `serve` a server calls it for a client.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use graduate_core::{
    Answer, Fault, Finding, Refusal, Request, catalog,
    config::{self, Demo},
    init::{self, Seen},
    inventory::{self, IgnoreList, Inventory},
};

mod coverage;
mod git;
mod parity;
mod report;

/// Answers `request`: the one function every command runs through.
pub fn handle(request: Request) -> Answer {
    let answered = match request {
        Request::Doctor => Ok(Answer::Doctor { findings: doctor() }),
        Request::Catalog => Ok(Answer::Catalog {
            version: catalog::VERSION,
            entries: catalog::ENTRIES.to_vec(),
        }),
        Request::Init { demo, dir, dry_run } => initialise(demo, Path::new(&dir), dry_run),
        Request::InventoryCheck { dir } => check_inventory(Path::new(&dir)),
        Request::Parity { dir } => parity::check(Path::new(&dir)),
        Request::ParityPlan { dir } => parity::plan(Path::new(&dir)),
        Request::Coverage { dir } => coverage::check(Path::new(&dir)),
        Request::Report { dir, out } => report::write(Path::new(&dir), out.as_deref()),
        Request::Next { dir, all } => report::next(Path::new(&dir), all),
        Request::NextPlan { dir } => report::plan(Path::new(&dir)),
    };
    answered.unwrap_or_else(|fault| Answer::refused(vec![fault]))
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
/// any file is written, then writes each file whole. Given no demo, it
/// takes the one `graduate.toml` pins and only fetches it.
fn initialise(given: Option<Demo>, dir: &Path, dry_run: bool) -> Result<Answer, Fault> {
    product(dir)?;
    let config = read(&dir.join(config::CONFIG))?;
    let (demo, plan) = match given {
        Some(demo) => {
            let seen = Seen {
                config,
                files: init::EMPTY.map(|(p, _)| dir.join(p).exists()),
                gitignore: read(&dir.join(init::GITIGNORE))?,
                checkout_at: git::head(&dir.join(demo.checkout())),
            };
            let plan = init::plan(&demo, &seen)?;
            (demo, plan)
        }
        None => {
            let demo = init::pinned(config.as_deref())?;
            let at = git::head(&dir.join(demo.checkout()));
            let plan = init::fetch_only(&demo, at.as_deref());
            (demo, plan)
        }
    };
    let checkout = dir.join(demo.checkout());
    if !dry_run {
        if plan.fetch {
            fetch(&demo, &checkout)?;
        }
        for write in &plan.writes {
            write_whole(&dir.join(write.path), &write.text)?;
        }
    }
    Ok(Answer::init(&demo, &plan, dry_run))
}

/// `graduate inventory check`: reads the pin, the inventory and the ignore
/// list, lists the demo at its commit, counts the lines of each file cited
/// by lines, looks for each ledger file cited, and asks the pure crate.
fn check_inventory(dir: &Path) -> Result<Answer, Fault> {
    product(dir)?;
    let demo = config::Config::read(&initialised(dir, config::CONFIG)?)?.demo;
    let inventory = Inventory::read(&initialised(dir, config::INVENTORY)?)?;
    let ignore = IgnoreList::read(&initialised(dir, config::IGNORE)?)?;
    let checkout = dir.join(demo.checkout());
    if git::head(&checkout).as_deref() != Some(demo.commit()) {
        return Err(not_initialised(format!(
            "the demo is not checked out at {} under {}",
            demo.commit(),
            dir.join(config::CHECKOUTS).display()
        )));
    }
    let git_fault = |why: String| Fault {
        code: Refusal::Io,
        message: format!("git could not read {}: {why}", checkout.display()),
        fix: String::from(
            "run `graduate init` again, which checks the demo out afresh where it is not at its commit",
        ),
    };
    let files = git::files(&checkout, demo.commit()).map_err(git_fault)?;
    let mut seen = inventory::Seen {
        files,
        ..inventory::Seen::default()
    };
    let (by_line, trot) = inventory.to_read();
    for path in by_line {
        if seen.files.iter().any(|file| file == path) {
            let bytes = git::blob(&checkout, demo.commit(), path).map_err(git_fault)?;
            seen.lines
                .insert(path.to_owned(), inventory::line_count(&bytes));
        }
    }
    for path in trot {
        if dir.join(path).is_file() {
            seen.trot.insert(path.to_owned());
        }
    }
    Ok(inventory::check(&inventory, &ignore, &seen))
}

/// Refuses a `--dir` that is not a directory.
pub(crate) fn product(dir: &Path) -> Result<(), Fault> {
    if dir.is_dir() {
        return Ok(());
    }
    Err(Fault {
        code: Refusal::NoProduct,
        message: format!("--dir {} is not a directory", dir.display()),
        fix: String::from("run graduate in the product's repository, or give its path as --dir"),
    })
}

/// The text of one of graduate's files of the product, refused where
/// `init` has not written it.
pub(crate) fn initialised(dir: &Path, file: &str) -> Result<String, Fault> {
    match read(&dir.join(file))? {
        Some(text) => Ok(text),
        None => Err(not_initialised(format!("{file} does not exist"))),
    }
}

/// The refusal of a product `init` has not made ready.
fn not_initialised(why: String) -> Fault {
    Fault {
        code: Refusal::NotInitialised,
        message: format!("the product is not initialised: {why}"),
        fix: String::from(
            "run `graduate init` in the product, which checks out the demo graduate/graduate.toml pins; where that file does not exist yet, `graduate init --demo <git-url>@<commit>`",
        ),
    }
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
pub(crate) fn read(path: &Path) -> Result<Option<String>, Fault> {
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
pub(crate) fn io_fault(path: &Path, error: &io::Error) -> Fault {
    Fault {
        code: Refusal::Io,
        message: format!("{}: {error}", path.display()),
        fix: String::from("make the path readable and writable, then run the command again"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one fault `handle` refuses `request` with.
    fn refusal(request: Request) -> Fault {
        match handle(request) {
            Answer::Refused { mut faults, .. } if faults.len() == 1 => faults.remove(0),
            other => panic!("not refused with one fault: {other:?}"),
        }
    }

    #[test]
    fn a_dir_that_is_a_file_is_no_product() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        let fault = refusal(Request::InventoryCheck {
            dir: String::from(file),
        });
        assert_eq!(fault.code, Refusal::NoProduct, "{fault:?}");
        assert!(fault.message.contains(file), "{fault:?}");
        assert!(fault.fix.contains("--dir"), "{fault:?}");
    }

    #[test]
    fn a_product_whose_demo_is_not_checked_out_at_its_pin_is_not_initialised() {
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let dir = std::env::temp_dir().join(format!(
            "graduate-service-test-{}-unfetched",
            std::process::id()
        ));
        let demo = Demo::parse(&format!("https://example.com/demo.git@{commit}")).unwrap();
        write_whole(&dir.join(config::CONFIG), &demo.config()).unwrap();
        for (path, text) in init::EMPTY {
            write_whole(&dir.join(path), text).unwrap();
        }
        let fault = refusal(Request::InventoryCheck {
            dir: dir.display().to_string(),
        });
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(fault.code, Refusal::NotInitialised, "{fault:?}");
        assert!(
            fault
                .message
                .contains(&format!("not checked out at {commit}")),
            "{fault:?}"
        );
    }

    #[test]
    fn parity_reads_no_flows_where_the_product_has_none_and_refuses_flows_it_cannot_list() {
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let dir = std::env::temp_dir().join(format!(
            "graduate-service-test-{}-flows",
            std::process::id()
        ));
        let demo = Demo::parse(&format!("https://example.com/demo.git@{commit}")).unwrap();
        write_whole(&dir.join(config::CONFIG), &demo.config()).unwrap();
        for (path, text) in init::EMPTY {
            write_whole(&dir.join(path), text).unwrap();
        }
        let parity = || {
            handle(Request::Parity {
                dir: dir.display().to_string(),
            })
        };
        let none = parity();
        write_whole(&dir.join(graduate_core::surface::FLOWS), "not a directory").unwrap();
        let unlistable = parity();
        fs::remove_dir_all(&dir).unwrap();
        assert!(
            matches!(none, Answer::Parity { surface: 0, .. }),
            "{none:?}"
        );
        let Answer::Refused { faults, .. } = unlistable else {
            panic!("not refused: {unlistable:?}");
        };
        assert_eq!(faults[0].code, Refusal::Io, "{faults:?}");
        assert!(faults[0].message.contains("qa/flows"), "{faults:?}");
    }
}
