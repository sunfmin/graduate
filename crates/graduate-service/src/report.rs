//! `graduate report` and `graduate next`'s effects: each reads the product's
//! account by running `inventory check`, `parity` and `coverage` as those
//! commands do, the surface and the tracker asked once; `report` writes its
//! page.

use std::path::{Path, PathBuf};

use graduate_core::{
    Answer, BINARY, Fault, VERSION, next,
    report::{self, Account},
};

use crate::{check_inventory, coverage, parity, write_whole};

/// The account of the product in `dir`: what each of the three checks
/// answers, and the files they read.
fn account(dir: &Path) -> Result<Account, Fault> {
    let files = check_inventory(dir)?;
    let read = parity::read(dir)?;
    let places = read.check();
    let coverage = coverage::checked(dir, &read.config, &read.parity, &read.surface)?;
    Ok(Account {
        demo: read.config.demo,
        inventory: read.inventory,
        version: read.config.catalog,
        files,
        places,
        coverage,
    })
}

/// `graduate report`: writes the page to `out`, `report::OUT` under `dir`
/// where not given, and answers its numbers.
pub fn write(dir: &Path, out: Option<&str>) -> Result<Answer, Fault> {
    let account = account(dir)?;
    let report = report::report(&account);
    let out = out.map_or_else(|| dir.join(report::OUT), PathBuf::from);
    write_whole(&out, &report::html(&report, &account))?;
    Ok(Answer::Report {
        out: out.display().to_string(),
        report: Box::new(report),
    })
}

/// `graduate next`: every gap as a task, or with `all` false the first.
pub fn next(dir: &Path, all: bool) -> Result<Answer, Fault> {
    let tasks = next::tasks(&account(dir)?);
    Ok(next::answer(tasks, all, format!("{BINARY} {VERSION}")))
}

/// `graduate next --plan` uses the same tasks as `graduate next --all`.
pub fn plan(dir: &Path) -> Result<Answer, Fault> {
    Ok(Answer::Plan {
        plan: graduate_core::plan::gaps(&next::tasks(&account(dir)?)),
    })
}
