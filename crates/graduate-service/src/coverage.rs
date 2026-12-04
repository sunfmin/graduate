//! `graduate coverage`'s effects: it reads the product's surface, the
//! product's commit, and the ledger of each trot flow a demo flow's `to:`
//! names, asks git how each check's commit stands to the product's, then
//! asks the pure crate.

use std::path::Path;

use graduate_core::{
    Answer, Fault, Refusal,
    config::{self, Config},
    coverage::{self, Check, EVIDENCE, META, Seen},
    parity::{FLOWS, Parity, Surface},
};

use crate::{git, initialised, parity::surface, product, read};

/// `graduate coverage`: reads the pin, the map and the surface, the
/// product's commit, and each trot flow's last check.
pub fn check(dir: &Path) -> Result<Answer, Fault> {
    product(dir)?;
    let config = Config::read(&initialised(dir, config::CONFIG)?)?;
    let parity = Parity::read(&initialised(dir, config::PARITY)?)?;
    let surface = surface(dir, &config.surface)?;
    checked(dir, &config, &parity, &surface)
}

/// `graduate coverage` of what was read already: reads the product's
/// commit and each trot flow's last check.
pub(crate) fn checked(
    dir: &Path,
    config: &Config,
    parity: &Parity,
    surface: &Surface,
) -> Result<Answer, Fault> {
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
    for flow in coverage::to_read(parity) {
        let ledger = dir.join(FLOWS).join(flow);
        let Some(meta) = read(&ledger.join(META))? else {
            continue;
        };
        let evidence = read(&ledger.join(EVIDENCE))?;
        let mut check = Check::read(&meta, evidence.as_deref()).map_err(|why| Fault {
            code: Refusal::BadLedger,
            message: format!("the trot flow {FLOWS}/{flow}/: {why}"),
            fix: format!(
                "run the trot flow {FLOWS}/{flow}/ again, so trot writes its ledger afresh"
            ),
        })?;
        let head = &seen.head;
        check.since = (check.commit.as_deref()).and_then(|c| git::changed_since(dir, c, head));
        seen.checks.insert(flow.to_owned(), check);
    }
    Ok(coverage::check(parity, surface, &config.inert, &seen))
}
