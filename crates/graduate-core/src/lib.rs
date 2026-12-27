//! What `graduate` decides: each command as data (a `Request`), what it
//! answers (an `Answer`) and why it refuses (a `Refusal`). Pure: no I/O;
//! Flux checks every function, none trusted or ignored.

// Flux's refinements of the standard library: without them a slice has no
// length Flux knows of. Both are empty outside Flux.
extern crate flux_alloc;
extern crate flux_core;

use serde::{Deserialize, Serialize};

pub mod catalog;
pub mod config;
pub mod coverage;
pub mod init;
pub mod inventory;
pub mod next;
pub mod parity;
pub mod plan;
pub mod report;
pub mod surface;

/// The binary's name, as its messages write it.
pub const BINARY: &str = "graduate";

/// What `--version` says, and `next` answers as `by`: the release
/// `packaging/release.sh` stamps, `GRADUATE_RELEASE`, else Cargo.toml's
/// version.
pub const VERSION: &str = match option_env!("GRADUATE_RELEASE") {
    Some(release) => release,
    None => env!("CARGO_PKG_VERSION"),
};

agent_help::binary!(BINARY);

#[doc = include_str!("help/model.md")]
#[derive(agent_help::Topic)]
#[topic(name = "model")]
pub struct Model;

#[doc = include_str!("help/formats.md")]
#[derive(agent_help::Topic)]
#[topic(name = "formats")]
pub struct Formats;

#[doc = include_str!("help/catalog.md")]
#[derive(agent_help::Topic)]
#[topic(name = "catalog")]
pub struct Catalog;

/// A command's JSON, read as YAML, of which it is a part.
fn json(text: &str) -> Result<yaml_rust2::Yaml, String> {
    let documents = yaml_rust2::YamlLoader::load_from_str(text).map_err(|e| e.to_string())?;
    documents
        .into_iter()
        .next()
        .ok_or_else(|| String::from("it is empty"))
}

/// A command, as data: what the binary parsed, and the body of its HTTP call.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    /// `graduate doctor`.
    Doctor,
    /// `graduate catalog`.
    Catalog,
    /// `graduate init`: the demo to pin (none: the one `graduate.toml`
    /// pins), the product's directory, and whether only to say what it
    /// would do.
    Init {
        demo: Option<config::Demo>,
        dir: String,
        dry_run: bool,
    },
    /// `graduate inventory check`: the product's directory.
    InventoryCheck { dir: String },
    /// `graduate parity`: the product's directory.
    Parity { dir: String },
    /// `graduate parity --plan`: work owed by open issues.
    ParityPlan { dir: String },
    /// `graduate coverage`: the product's directory.
    Coverage { dir: String },
    /// `graduate report`: the product's directory, and the page to write,
    /// `report::OUT` under it where not given.
    Report { dir: String, out: Option<String> },
    /// `graduate next`: the product's directory, and whether every task.
    Next { dir: String, all: bool },
    /// `graduate next --plan`: all the tasks of `next --all`.
    NextPlan { dir: String },
}

/// What a command answers. The binary prints a plan as plain text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Answer {
    /// `inventory check`'s answer: every finding, and how many of the
    /// demo's files are covered, ignored and uncovered. Before `Doctor`, so
    /// an answer with no findings reads back as this one.
    Inventory {
        findings: Vec<inventory::Found>,
        covered: usize,
        ignored: usize,
        uncovered: usize,
    },
    /// `parity`'s answer: every finding, how many demo items, surface
    /// items and catalog entries the map accounts for, and each side's places.
    Parity {
        findings: Vec<parity::Found>,
        demo: usize,
        surface: usize,
        catalog: usize,
        places: parity::Sides,
    },
    /// `coverage`'s answer: the product's commit, how many demo flows and
    /// screens are verified and declared, and each with what it lacks.
    Coverage {
        commit: String,
        verified: usize,
        declared: usize,
        items: Vec<coverage::Covered>,
    },
    /// `report`'s answer: the page it wrote, and its numbers.
    Report {
        out: String,
        #[serde(flatten)]
        report: Box<report::Report>,
    },
    /// `next --all`'s answer: who answers, every task, how many of each
    /// kind, and what to do. Before `Next`, whose `task` may be absent.
    NextAll {
        by: String,
        tasks: Vec<next::Task>,
        counts: std::collections::BTreeMap<next::TaskKind, usize>,
        next: String,
    },
    /// `next`'s answer: as `next --all`'s, with the first task or none.
    Next {
        by: String,
        task: Option<next::Task>,
        counts: std::collections::BTreeMap<next::TaskKind, usize>,
        next: String,
    },
    /// A ringmaster plan, empty when there is no task.
    Plan { plan: String },
    /// `doctor`'s answer: each finding with its fix.
    Doctor { findings: Vec<Finding> },
    /// `init`'s answer: whether it changed the product, the files it wrote
    /// (or would), and where the demo is checked out.
    Init {
        changed: bool,
        dry_run: bool,
        wrote: Vec<String>,
        fetched: bool,
        demo: InitDemo,
    },
    /// `catalog`'s answer: the version graduate ships, and every entry.
    Catalog {
        version: u32,
        entries: Vec<catalog::Entry>,
    },
    /// A refused command: what went wrong, every fault at once.
    Refused { error: String, faults: Vec<Fault> },
}

/// The demo as `init` answers it: what it pinned, and where it is checked
/// out in the product.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitDemo {
    pub url: String,
    pub commit: String,
    pub checkout: String,
}

impl Answer {
    /// `init`'s answer to `plan` for `demo`.
    pub fn init(demo: &config::Demo, plan: &init::Plan, dry_run: bool) -> Answer {
        Answer::Init {
            changed: plan.changes(),
            dry_run,
            wrote: plan.writes.iter().map(|w| w.path.to_owned()).collect(),
            fetched: plan.fetch,
            demo: InitDemo {
                url: demo.url().to_owned(),
                commit: demo.commit().to_owned(),
                checkout: demo.checkout(),
            },
        }
    }
}

/// What `doctor` found, and the line that fixes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub finding: String,
    pub fix: String,
}

/// One reason a command was refused: its code, what happened, its fix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    pub code: Refusal,
    pub message: String,
    pub fix: String,
}

/// Why `graduate` refused a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, agent_help::Help)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The arguments do not parse: the message names what is wrong, and the command's `--help` says what it takes.
    Usage,
    /// `--demo` is not `<git-url>@<commit>` with the commit in full: the message says which part.
    DemoSpec,
    /// `--dir` is not a directory: graduate runs in a product that exists.
    NoProduct,
    /// The demo's URL could not be cloned: the message carries what git said.
    DemoUnreachable,
    /// The demo's repository has no such commit: nothing was written.
    NoSuchCommit,
    /// The product's `graduate/graduate.toml` does not read: the message names the line.
    BadConfig,
    /// The product's `graduate/graduate.toml` pins another demo or commit: init never moves a pin.
    PinnedElsewhere,
    /// The product has no `graduate/graduate.toml`, inventory or ignore list, or its demo is not checked out at the commit pinned: `graduate init` makes them.
    NotInitialised,
    /// The product's inventory or ignore list does not read as its format: the message names the file and where.
    BadFile,
    /// A file of the product could not be read or written: the message names it and what the system said.
    Io,
    /// A command `[surface]` names failed, or answered what does not read: the message names it and what it said.
    SurfaceUnreadable,
    /// `--dir` is no git checkout with a commit: a trot flow's replay is current only against the product's commit.
    NoCommit,
    /// A trot flow's `replay.json` does not read as trot-cli writes it: the message names the file and where.
    BadLedger,
    /// The tracker could not be asked the state of a `later:` issue, or answered what does not read: nothing is passed unasked.
    TrackerUnreachable,
}

impl Refusal {
    /// The exit code a command refused for this reason exits with.
    pub fn exit_code(self) -> ExitCode {
        match self {
            Refusal::Usage
            | Refusal::DemoSpec
            | Refusal::NoProduct
            | Refusal::TrackerUnreachable => ExitCode::new(2),
            Refusal::DemoUnreachable | Refusal::NoSuchCommit | Refusal::SurfaceUnreadable => {
                ExitCode::new(3)
            }
            Refusal::BadConfig | Refusal::PinnedElsewhere => ExitCode::new(4),
            Refusal::NotInitialised | Refusal::BadFile | Refusal::NoCommit | Refusal::BadLedger => {
                ExitCode::new(4)
            }
            Refusal::Io => ExitCode::new(5),
        }
    }
}

/// An exit code: 0 for an answer, 1 to 125 for a refusal, so it never
/// reads as a signal or a shell's own code.
#[flux_rs::refined_by(code: int)]
#[flux_rs::invariant(code <= 125)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitCode {
    #[field(u8[code])]
    code: u8,
}

impl ExitCode {
    /// What every answer that is not a refusal exits with.
    pub const ANSWERED: ExitCode = ExitCode { code: 0 };

    /// What a check exits with when it found anything: an answer with
    /// findings, not a refusal.
    pub const FOUND: ExitCode = ExitCode { code: 1 };

    /// The only way to make an exit code: Flux refuses one past 125.
    #[flux_rs::sig(fn(code: u8{code <= 125}) -> ExitCode[code])]
    pub const fn new(code: u8) -> ExitCode {
        ExitCode { code }
    }

    /// The code, for the process to exit with.
    pub fn get(self) -> u8 {
        self.code
    }
}

impl Answer {
    /// The answer when the arguments did not parse: `message` says why.
    pub fn usage(message: String) -> Answer {
        let fault = Fault {
            code: Refusal::Usage,
            message,
            fix: format!("run `{BINARY} --help`, then the command with what it takes"),
        };
        Answer::refused(vec![fault])
    }

    /// A refusal naming every fault at once.
    pub fn refused(faults: Vec<Fault>) -> Answer {
        let error = match (faults.len(), faults.first()) {
            (1, Some(fault)) => fault.message.clone(),
            _ => String::from("the command was refused: see each fault"),
        };
        Answer::Refused { error, faults }
    }

    /// The exit code: derived here, so a local run and a remote call exit
    /// the same.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Answer::Refused { faults, .. } => match faults.first() {
                Some(fault) => fault.code.exit_code(),
                None => ExitCode::new(1),
            },
            Answer::Inventory { findings, .. } if !findings.is_empty() => ExitCode::FOUND,
            Answer::Parity { findings, .. } if !findings.is_empty() => ExitCode::FOUND,
            _ => ExitCode::ANSWERED,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_exits_with_the_code_of_its_class() {
        let exits = |refusals: &[Refusal]| -> Vec<u8> {
            refusals.iter().map(|r| r.exit_code().get()).collect()
        };
        assert_eq!(
            exits(&[Refusal::Usage, Refusal::TrackerUnreachable]),
            [2, 2]
        );
        assert_eq!(
            exits(&[Refusal::DemoUnreachable, Refusal::SurfaceUnreadable]),
            [3, 3]
        );
        assert_eq!(
            exits(&[
                Refusal::BadConfig,
                Refusal::PinnedElsewhere,
                Refusal::BadLedger
            ]),
            [4, 4, 4]
        );
        assert_eq!(exits(&[Refusal::Io]), [5]);
    }

    #[test]
    fn an_init_request_carries_its_commit_as_text_and_takes_only_a_full_one() {
        let body = |commit: &str| {
            serde_json::json!({
                "command": "init",
                "demo": {"url": "https://h/demo", "commit": commit},
                "dir": ".",
                "dry_run": false,
            })
        };
        let full = "0123456789abcdef0123456789abcdef01234567";
        let request = Request::Init {
            demo: Some(config::Demo::parse(&format!("https://h/demo@{full}")).unwrap()),
            dir: String::from("."),
            dry_run: false,
        };
        assert_eq!(serde_json::to_value(&request).unwrap(), body(full));
        assert_eq!(
            serde_json::from_value::<Request>(body(full)).unwrap(),
            request
        );
        for commit in ["main", "0123abc"] {
            let refused = serde_json::from_value::<Request>(body(commit)).unwrap_err();
            assert_eq!(refused.to_string(), "not a commit in full", "{commit}");
        }
    }
}
