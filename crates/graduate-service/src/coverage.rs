//! `graduate coverage`'s effects: it reads the product's surface, the
//! product's commit, and the ledger of each trot flow a demo flow's `to:`
//! names, asks git how each check's commit stands to the product's, then
//! asks the pure crate.

use std::path::Path;

use graduate_core::{
    Answer, Fault, Refusal,
    coverage::{self, Check, EVIDENCE, META, Seen, Since},
    init::{self, Config},
    parity::{FLOWS, Parity},
};

use crate::{git, initialised, parity::surface, product, read};

/// `graduate coverage`: reads the pin, the map and the surface, the
/// product's commit, and each trot flow's last check.
pub fn check(dir: &Path) -> Result<Answer, Fault> {
    product(dir)?;
    let config = Config::read(&initialised(dir, init::CONFIG)?)?;
    let parity = Parity::read(&initialised(dir, init::PARITY)?)?;
    let surface = surface(dir, &config.surface)?;
    let Some(head) = git::head(dir) else {
        return Err(Fault {
            code: Refusal::NoCommit,
            message: format!("--dir {} is no git checkout with a commit", dir.display()),
            fix: String::from(
                "run graduate coverage at the top of the product's repository, with a commit checked out",
            ),
        });
    };
    let mut seen = Seen {
        head,
        ..Seen::default()
    };
    for flow in coverage::to_read(&parity) {
        let ledger = dir.join(FLOWS).join(flow);
        let Some(meta) = read(&ledger.join(META))? else {
            continue;
        };
        let evidence = read(&ledger.join(EVIDENCE))?;
        let check = Check::read(&meta, evidence.as_deref()).map_err(|why| Fault {
            code: Refusal::BadLedger,
            message: format!("the trot flow {FLOWS}/{flow}/: {why}"),
            fix: format!(
                "run the trot flow {FLOWS}/{flow}/ again, so trot writes its ledger afresh"
            ),
        })?;
        if let Some(commit) = check.commit.as_deref()
            && !seen.since.contains_key(commit)
        {
            let since = since(dir, commit, &seen.head)?;
            seen.since.insert(commit.to_owned(), since);
        }
        seen.checks.insert(flow.to_owned(), check);
    }
    Ok(coverage::check(&parity, &surface, &config.inert, &seen))
}

/// How `commit` stands to the product's `head`.
fn since(dir: &Path, commit: &str, head: &str) -> Result<Since, Fault> {
    if commit == head {
        return Ok(Since::Head);
    }
    if !git::is_ancestor(dir, commit, head) {
        return Ok(Since::Apart);
    }
    git::changed(dir, commit, head)
        .map(Since::Changed)
        .map_err(|why| Fault {
            code: Refusal::Io,
            message: format!(
                "git could not diff {commit} to {head} in {}: {why}",
                dir.display()
            ),
            fix: String::from(
                "make the product's repository readable by git, then run the command again",
            ),
        })
}
