//! `graduate parity`'s effects: it runs the commands `[surface]` names,
//! lists the product's trot flows, looks for each `adr:` file and asks the
//! tracker the state of each `later:` issue, then asks the pure crate.

use std::{
    ffi::OsString,
    fs, io,
    path::Path,
    process::{Command, Output},
};

use graduate_core::{
    Answer, Fault, Refusal,
    config::{self, Config},
    inventory::Inventory,
    parity::{self, Against, Issue, Parity, Seen},
    surface::{FLOWS, Surface},
};

use crate::{initialised, io_fault, product};

/// What `graduate parity` reads of a product: the pin, the inventory, the
/// map, the surface, and what it looked for and asked.
pub(crate) struct Read {
    pub config: Config,
    pub inventory: Inventory,
    pub parity: Parity,
    pub surface: Surface,
    seen: Seen,
}

impl Read {
    /// `parity`'s answer to what was read.
    pub fn check(&self) -> Answer {
        let demo: Vec<String> = self.inventory.items.iter().map(|i| i.id.clone()).collect();
        let against = Against {
            demo: &demo,
            surface: &self.surface,
            version: self.config.catalog,
            seen: &self.seen,
        };
        parity::check(&self.parity, &against)
    }
}

/// `graduate parity`: reads the product, then asks the pure crate.
pub fn check(dir: &Path) -> Result<Answer, Fault> {
    Ok(read(dir)?.check())
}

/// Reads the pin, the inventory and the map, reads the surface from the
/// product, looks for each `adr:`, and asks the tracker of each `later:`.
pub(crate) fn read(dir: &Path) -> Result<Read, Fault> {
    product(dir)?;
    let config = Config::read(&initialised(dir, config::CONFIG)?)?;
    let inventory = Inventory::read(&initialised(dir, config::INVENTORY)?)?;
    let parity = Parity::read(&initialised(dir, config::PARITY)?)?;
    let surface = surface(dir, &config.surface)?;
    let (adrs, issues) = parity.to_read();
    let mut seen = Seen::default();
    for adr in adrs {
        if dir.join(adr).is_file() {
            seen.adrs.insert(adr.to_owned());
        }
    }
    let tracker = std::env::var_os(parity::TRACKER_VAR)
        .filter(|tracker| !tracker.is_empty())
        .unwrap_or_else(|| OsString::from(parity::TRACKER));
    for issue in issues {
        let state = ask(&tracker, &issue)?;
        seen.issues.insert(issue, state);
    }
    Ok(Read {
        config,
        inventory,
        parity,
        surface,
        seen,
    })
}

/// What reads a command's answer into the surface.
type Add = fn(&mut Surface, &str) -> Result<(), String>;

/// The surface: the server's OpenAPI and the app's inventory, each from
/// the command `[surface]` names where it names one, and the flows of the
/// product's trot-cli ledger.
pub(crate) fn surface(dir: &Path, sources: &config::Sources) -> Result<Surface, Fault> {
    let mut surface = Surface::default();
    let commands: [(&str, &Option<String>, &str, Add); 2] = [
        ("server", &sources.server, "OpenAPI", Surface::add_openapi),
        ("app", &sources.app, "inventory", Surface::add_app),
    ];
    for (key, line, what, add) in commands {
        if let Some(line) = line {
            let text = run(dir, key, line)?;
            add(&mut surface, &text).map_err(|why| {
                unreadable(key, line, &format!("its {what} does not read: {why}"))
            })?;
        }
    }
    let flows = dir.join(FLOWS);
    let entries = match fs::read_dir(&flows) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(surface),
        Err(e) => return Err(io_fault(&flows, &e)),
    };
    for entry in entries {
        let entry = entry.map_err(|e| io_fault(&flows, &e))?;
        if entry.path().is_dir()
            && let Some(name) = entry.file_name().to_str()
        {
            surface.add_flow(name);
        }
    }
    Ok(surface)
}

/// Runs the command `line` of `[surface]`'s `key` in the product, its words
/// split at spaces, a program with a `/` in it taken from the product's
/// top: what it printed, refused where it fails.
fn run(dir: &Path, key: &str, line: &str) -> Result<String, Fault> {
    let mut words = line.split_whitespace();
    let Some(program) = words.next() else {
        return Err(unreadable(key, line, "it is empty"));
    };
    let program = if program.contains('/') {
        dir.join(program).into_os_string()
    } else {
        OsString::from(program)
    };
    let output = Command::new(program)
        .args(words)
        .current_dir(dir)
        .output()
        .map_err(|e| unreadable(key, line, &format!("it does not start: {e}")))?;
    if !output.status.success() {
        return Err(unreadable(
            key,
            line,
            &format!("it failed: {}", said(&output)),
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| unreadable(key, line, "it printed what is not UTF-8"))
}

/// Asks `tracker` the state of `issue`, refused where it cannot answer.
fn ask(tracker: &OsString, issue: &Issue) -> Result<parity::State, Fault> {
    let unreachable = |why: String| Fault {
        code: Refusal::TrackerUnreachable,
        message: format!(
            "the tracker `{}` could not say the state of {issue}: {why}",
            tracker.to_string_lossy()
        ),
        fix: format!(
            "run graduate where `{} issue show <checkout> <n> --brief` answers, or set {} to a tracker that answers so",
            parity::TRACKER,
            parity::TRACKER_VAR
        ),
    };
    let output = Command::new(tracker)
        .args([
            "issue",
            "show",
            &issue.checkout,
            &issue.number.to_string(),
            "--brief",
        ])
        .output()
        .map_err(|e| unreachable(format!("it does not start: {e}")))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    parity::state(&stdout)
        .ok_or_else(|| unreachable(format!("it answered no state: {}", said(&output))))
}

/// What a command said: its stderr, else its stdout, cut to a line's length.
fn said(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let text = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let text: String = text.trim().chars().take(300).collect();
    format!("{} ({})", text, output.status)
}

/// The refusal of a `[surface]` command that gave no surface.
fn unreadable(key: &str, line: &str, why: &str) -> Fault {
    Fault {
        code: Refusal::SurfaceUnreadable,
        message: format!("[surface] {key} = \"{line}\": {why}"),
        fix: format!(
            "make `{line}` answer in the product's directory, or correct `{key}` under `[surface]` in {}",
            config::CONFIG
        ),
    }
}
