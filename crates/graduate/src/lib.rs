//! The `graduate` binary: it parses a command into a `Request`, carries it
//! to `handle` (in-process, the feature `local`), and prints its `Answer`
//! with the exit code the answer derives.

use std::{
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

use agent_help::Help;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand, error::ErrorKind};

// Apart from the imports above, so its place does not hang on the name.
use graduate_core::{Answer, Catalog, Formats, Model, Refusal, Request, catalog, init};
#[cfg(feature = "local")]
use graduate_service as service;

#[cfg(not(feature = "local"))]
compile_error!("no transport: build with the feature `local`");

/// What `--version` says: the release `packaging/release.sh` stamps,
/// `GRADUATE_RELEASE`, else Cargo.toml's version.
const VERSION: &str = match option_env!("GRADUATE_RELEASE") {
    Some(release) => release,
    None => env!("CARGO_PKG_VERSION"),
};

/// graduate: holds a product to account for the demo it graduates from, so every thing the demo does is taken over, dropped by a decision, or owed by an issue.
///
/// Every command prints one JSON object on stdout. A refused command prints `{"error": "…", "faults": [{"code", "message", "fix"}]}` and exits non-zero; its codes:
///
/// {table:refusal}
///
/// Read [the model](help:model), [the files](help:formats) and [the catalog](help:catalog) first. Run `graduate <command> --help` before a command's first run; start with `graduate doctor`, then `graduate init` in the product's repository.
#[derive(Parser)]
#[command(name = "graduate", version = VERSION)]
#[command(verbatim_doc_comment, disable_help_subcommand = true)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Reads everything graduate needs, changes nothing, and names the fix of each finding.
    ///
    /// It reads the machine `handle` runs on. It answers `{"findings": [{"finding": "…", "fix": "…"}]}`, an empty list when all is well, and exits 0 either way.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Doctor,
    /// Lists the catalog: what every product needs before it ships, each entry with why and how it counts as done.
    ///
    /// It reads nothing and changes nothing: the catalog is compiled into graduate. What the catalog is, how a product answers it, and how an entry is added are [the catalog](help:catalog).
    ///
    /// ## What it answers
    ///
    /// ```json
    /// {"version": 1, "entries": [{"id": "account/apple", "domain": "account", "title": "Sign in with Apple", "why": "App Store review requires it of an iOS app that offers another third-party sign-in.", "done": "A user signs in with Apple on a device, including with a hidden relay address, and the server verifies Apple's identity token.", "since": 1}]}
    /// ```
    ///
    /// - `version`: the catalog version this graduate holds.
    /// - `entries`: every entry, grouped by domain; `since` is the version that added it.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Catalog,
    /// Pins the demo in the product's repository, writes graduate's files where they are absent, and checks the demo out.
    ///
    /// Run it once, in the product's repository, before an agent writes the inventory. It reads `--dir` and clones `--demo`'s URL with `git`; it writes `{const:CONFIG}` and the empty `{const:INVENTORY}`, `{const:PARITY}` and `{const:IGNORE}` ([the files](help:formats)), adds `.work/` to `.gitignore`, and checks the demo out at its commit under `{const:CHECKOUTS}/<commit>/`, where nothing commits it. It writes only what is absent, so run again it changes nothing; it never rewrites a file that exists.
    ///
    /// ## What it answers
    ///
    /// ```json
    /// {"changed": true, "dry_run": false, "wrote": ["{const:CONFIG}", "{const:INVENTORY}", "{const:PARITY}", "{const:IGNORE}", ".gitignore"], "fetched": true, "demo": {"url": "https://github.com/someone/mealdemo", "commit": "0123456789abcdef0123456789abcdef01234567", "checkout": "{const:CHECKOUTS}/0123456789abcdef0123456789abcdef01234567"}}
    /// ```
    ///
    /// - `changed`: whether it wrote a file or fetched the demo; `false` on a product it initialised already.
    /// - `dry_run`: whether it only said what it would do.
    /// - `wrote`: the files it wrote (or would), relative to `--dir`.
    /// - `fetched`: whether it cloned the demo (or would); `false` where the checkout is at the commit already.
    /// - `demo`: the URL and commit pinned, and the checkout, relative to `--dir`.
    ///
    /// ## What trips you up
    ///
    /// - The commit is given in full, as `git rev-parse <commit>` prints it: a branch or a short commit is refused, so the pin never moves under you.
    /// - A demo that has no such commit is refused before anything is written.
    /// - A `{const:CONFIG}` that pins another demo or commit is refused: to move the pin, edit that file.
    /// - `--dry-run` decides from the files alone: it neither clones nor checks that the commit exists.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Init {
        /// The demo, as `<git-url>@<commit>`: any URL `git clone` takes, and the commit in full.
        #[arg(long, verbatim_doc_comment)]
        demo: String,
        /// The product's repository.
        #[arg(long, default_value = ".", verbatim_doc_comment)]
        dir: String,
        #[command(flatten)]
        dry_run: agent_help::DryRun,
    },
    /// Shows one topic of this manual, or all of it.
    ///
    /// `graduate help all` shows the whole manual. With no topic it answers what `graduate --help` does.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Help {
        /// The topic, or `all`.
        #[arg(verbatim_doc_comment)]
        topic: Option<String>,
    },
}

/// The manual: every command, and the refusal codes.
fn help() -> Help {
    Help::new(Cli::command())
        .table::<Refusal>("refusal")
        .topic::<Model>()
        .topic::<Formats>()
        .topic::<Catalog>()
        .constant("CONFIG", init::CONFIG)
        .constant("INVENTORY", init::INVENTORY)
        .constant("PARITY", init::PARITY)
        .constant("IGNORE", init::IGNORE)
        .constant("CHECKOUTS", init::CHECKOUTS)
        .constant("CATALOG_VERSION", catalog::VERSION)
}

/// What the binary prints: Markdown help, or one JSON answer.
enum Printed {
    Help(String),
    Answer(Answer),
}

/// Runs `graduate` with `args`, its own name first: prints its one answer on
/// stdout and returns its exit code.
pub fn main(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let (text, code) = match run(args) {
        Printed::Help(markdown) => (markdown, 0),
        Printed::Answer(answer) => (json(&answer), answer.exit_code().get()),
    };
    // A reader that closed early (a broken pipe) is a quiet end.
    let _ = write!(io::stdout().lock(), "{text}");
    ExitCode::from(code)
}

/// Parses `args` and answers them.
fn run(args: impl IntoIterator<Item = OsString>) -> Printed {
    let help = help();
    let command = match help.clap() {
        Ok(command) => command,
        Err(error) => return Printed::Answer(Answer::usage(error.to_string())),
    };
    let matches = match command.try_get_matches_from(args) {
        Ok(matches) => matches,
        // `--help` and `-h`, at any depth: clap answers from the manual.
        // `--version` and `-V`: `graduate <version>`.
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            return Printed::Help(error.to_string());
        }
        Err(error) => return usage(error),
    };
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(error) => return usage(error),
    };
    // Carries a request to `handle` in this process.
    #[cfg(feature = "local")]
    let local = service::handle;
    let transport = local;
    let request = match cli.command {
        Command::Help { topic } => {
            let markdown = match topic {
                None => help.index(),
                Some(topic) => help.topic_help(&topic),
            };
            return match markdown {
                Ok(markdown) => Printed::Help(markdown),
                Err(error) => Printed::Answer(Answer::usage(error.to_string())),
            };
        }
        Command::Doctor => Request::Doctor,
        Command::Catalog => Request::Catalog,
        Command::Init { demo, dir, dry_run } => match init::Demo::parse(&demo) {
            Ok(demo) => Request::Init {
                demo,
                dir,
                dry_run: dry_run.dry_run,
            },
            Err(fault) => return Printed::Answer(Answer::refused(vec![fault])),
        },
    };
    Printed::Answer(transport(request))
}

/// The answer to arguments clap refused.
fn usage(error: clap::Error) -> Printed {
    Printed::Answer(Answer::usage(error.to_string().trim_end().to_owned()))
}

/// `answer` as one line of JSON.
fn json(answer: &Answer) -> String {
    match serde_json::to_string(answer) {
        Ok(line) => format!("{line}\n"),
        Err(error) => format!("{{\"error\": \"{error}\"}}\n"),
    }
}

#[cfg(test)]
mod tests {
    /// The one test a tool needs for its manual.
    #[test]
    fn the_manual_is_whole() {
        agent_help::check(&super::help()).unwrap();
    }

    /// Every placeholder is replaced: none is left for a reader to see.
    #[test]
    fn no_placeholder_is_left_in_the_manual() {
        let manual = super::help().manual().unwrap();
        assert!(!manual.contains("{const:"), "{manual}");
    }

    /// The manual's `graduate.toml` is one graduate reads.
    #[test]
    fn the_manuals_config_reads() {
        let blocks = agent_help::code_blocks(&super::help(), "toml");
        assert_eq!(blocks.len(), 1);
        graduate_core::init::Config::read(&blocks[0].code).unwrap();
    }

    /// clap refuses a malformed command tree here, not when a run reaches it.
    #[test]
    fn the_command_tree_is_well_formed() {
        <super::Cli as clap::CommandFactory>::command().debug_assert();
    }
}
