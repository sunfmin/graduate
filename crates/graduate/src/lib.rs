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
use graduate_core::{
    Answer, Catalog, ExitCode as Exit, Formats, Model, Refusal, Request, VERSION, catalog, config,
    coverage,
    inventory::{Flaw, Kind},
    next, parity, report, surface,
};
#[cfg(feature = "local")]
use graduate_service as service;

#[cfg(not(feature = "local"))]
compile_error!("no transport: build with the feature `local`");

/// graduate: holds a product to account for the demo it graduates from, so every thing the demo does is taken over, dropped by a decision, or owed by an issue.
///
/// Every command prints one JSON object on stdout. A refused command prints `{"error": "…", "faults": [{"code", "message", "fix"}]}` and exits non-zero; its codes:
///
/// {table:refusal}
///
/// A check that finds anything answers its findings, not a refusal, and exits {const:FOUND}.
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
    /// Run it once with `--demo`, in the product's repository, before an agent writes the inventory. It reads `--dir` and clones `--demo`'s URL with `git`; it writes `{const:CONFIG}` and the empty `{const:INVENTORY}`, `{const:PARITY}` and `{const:IGNORE}` ([the files](help:formats)), adds `.work/` to `.gitignore`, and checks the demo out at its commit under `{const:CHECKOUTS}/<commit>/`, where nothing commits it. It writes only what is absent, so run again it changes nothing; it never rewrites a file that exists.
    ///
    /// Run without `--demo`, it reads the demo `{const:CONFIG}` pins and only checks it out where it is not at its commit, writing no file; with no `{const:CONFIG}` it is refused (`not_initialised`). A gate, or a fresh clone of the product, needs only `graduate init && graduate inventory check`.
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
    /// - It answers no `undo`: everything it writes is uncommitted in the product's git, which takes it back (`git status`, then `git clean` or `git checkout`), and `.work/` is fetched again whenever it is missing. `agent-cli.toml` declares this as a departure from agent-cli's `state` rule, decided in `docs/adr/0003-init-is-undone-by-git.md`.
    /// - In a product that runs docfit, `{const:PARITY}`'s `later:` refs are red under its `local_ref`: ignore the map in `docfit.toml`, as [the files](help:formats) show.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Init {
        /// The demo, as `<git-url>@<commit>`: any URL `git clone` takes, and the commit in full. Without it, the demo `{const:CONFIG}` pins.
        #[arg(long, verbatim_doc_comment)]
        demo: Option<String>,
        /// The product's repository.
        #[arg(long, default_value = ".", verbatim_doc_comment)]
        dir: String,
        #[command(flatten)]
        dry_run: agent_help::DryRun,
    },
    /// Works on the demo's inventory, which an agent writes: `graduate inventory check` holds it to the demo.
    #[command(
        next_help_heading = "Run by the agent",
        verbatim_doc_comment,
        subcommand
    )]
    Inventory(InventoryCommand),
    /// Checks that every demo item, surface item and catalog entry has exactly one place in the parity map, and answers every finding with its fix.
    ///
    /// Run it once `graduate inventory check` finds nothing, and again after each change to `{const:PARITY}` or to the product, until it finds nothing. It reads, in `--dir`, `{const:CONFIG}`, `{const:INVENTORY}` and `{const:PARITY}` ([the files](help:formats)); it reads the product's **surface** by running the commands `[surface]` names in `--dir` (`server`, the server's OpenAPI document; `app`, the app's inventory) and listing the directories under `{const:FLOWS}/`; it looks for each `adr:` file, and asks the tracker, `{const:TRACKER} issue show <checkout> <n> --brief`, the state of each `later:` issue. It writes nothing.
    ///
    /// The surface's names, each one a `to:` may name ([the model](help:model)):
    ///
    /// - `endpoint/<operationId>`, each operation of the server's OpenAPI, its leading `/` dropped; `data/<schema>` and `data/<schema>#<field>`, each schema of it and each of its properties.
    /// - `endpoint/healthz` and `endpoint/readyz`, where `[surface]` names a server: the health checks an agent-cli server always answers, outside its OpenAPI on purpose (`agent-cli help all`), so no operation of it names them. They are names only: a `to:` may name them, and neither needs a place.
    /// - `screen/<name>` and `screen/<name>#<identifier>`, each screen of the app's inventory, `{"screens": [{"name": "WeekPlan", "identifiers": ["plan.row"]}]}`, and each of its accessibility identifiers.
    /// - `flow/<name>`, each directory under `{const:FLOWS}/`.
    ///
    /// Endpoints, screens and flows are surface items: each needs a place, a `to:` that names it or one of its parts, or an entry under `product:`. Data and the parts after `#` are names only.
    ///
    /// ## What it answers
    ///
    /// ```json
    /// {"findings": [{"code": "stale", "item": "screen/meal-plan", "message": "screen/meal-plan is `to:` screen/WeekPlan, which the product's surface does not have", "fix": "name what the product has: …"}], "demo": 40, "surface": 25, "catalog": 18, "places": {"demo": {"to": 37, "dropped": 1, "added": 0, "later": 1, "none": 1}, "product": {"to": 22, "dropped": 0, "added": 3, "later": 0, "none": 0}, "catalog": {"to": 2, "dropped": 0, "added": 0, "later": 10, "none": 6}}}
    /// ```
    ///
    /// - `findings`: each with its `code`, the `item` it is about (a demo item, a surface item or a catalog entry), `message` and `fix`; empty when all is well.
    /// - `demo`, `surface`, `catalog`: how many demo items, surface items and catalog entries it held to the map.
    /// - `places`: each side's items by their place, `none` where they have none, so each side sums to its count above: a surface item a `to:` names counts as `to`, a catalog entry past `[catalog] version` as `none`, and an entry with two places as its first of `to`, `dropped`, `added` and `later`.
    ///
    /// It exits 0 with no findings and {const:FOUND} with any. The codes of its findings:
    ///
    /// {table:parity_flaw}
    ///
    /// ## What trips you up
    ///
    /// - A tracker that cannot be asked, or answers no state, refuses the whole run (`tracker_unreachable`): a `later:` is never passed unasked. `{const:TRACKER_VAR}` names another tracker to ask in its place, a stand-in among them. It is run as `<tracker> issue show <checkout> <n> --brief`, and only the JSON object it prints on stdout is read, never its exit code: `{"status": "closed"}` is closed (`closed_later`), any other `status`, `{"status": "open"}` for one, is open, and `{"faults": [{"code": "no_issue"}]}` is an issue it lacks (`no_issue`). Anything else is no state. A stand-in that answers issue 7 closed, 9 missing and every other open:
    ///
    ///   ```sh
    ///   #!/bin/sh
    ///   # $1 $2 $3 $4 $5: issue show <checkout> <n> --brief
    ///   case "$4" in 7) echo '{"status": "closed"}';; 9) echo '{"faults": [{"code": "no_issue"}]}';; *) echo '{"status": "open"}';; esac
    ///   ```
    /// - A `[surface]` command runs with its words split at spaces, no shell; a program with a `/` in it is taken from the product's top. One that fails refuses the run (`surface_unreadable`); one not set adds nothing, so every `to:` of its kind is stale.
    /// - A catalog entry past `[catalog] version` is `unanswered` whatever its entry says: answer it, then raise the version.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Parity {
        /// The product's repository.
        #[arg(long, default_value = ".", verbatim_doc_comment)]
        dir: String,
    },
    /// Answers which demo flows and screens the product's `to:` is verified for, and what each declared one lacks.
    ///
    /// Run it once `graduate parity` finds nothing, and again after each `trot-cli replay` or build of the app. It reads, in `--dir`, `{const:CONFIG}` and `{const:PARITY}` ([the files](help:formats)); the app's inventory, by the command `[surface]` names, as `graduate parity` does; the product's commit, with `git`; and, for each trot flow a demo flow's `to:` names as `flow/<name>`, its last replay, `{const:FLOWS}/<name>/{const:REPLAY}`, as `trot-cli replay` writes it (`trot-cli help ledger`). It writes nothing.
    ///
    /// Each demo item under `demo:` whose kind is `flow` or `screen` and whose place is `to:` is one of two ([the model](help:model)):
    ///
    /// - A flow is **verified** when every trot flow its `to:` names has a last replay whose `verdict` is `green`, run on the product as it is: on its commit (the replay's `commit`), or on an ancestor of it from which only inert paths changed. The inert paths are `{const:ALWAYS_INERT}` and the globs of `[coverage] inert` in `{const:CONFIG}`, as `inert = ["docs/**"]`.
    /// - A screen is **verified** when the app's inventory has every screen its `to:` names, and every identifier it names on that screen.
    ///
    /// Any other is **declared**, with what it lacks.
    ///
    /// ## What it answers
    ///
    /// ```json
    /// {"commit": "9f84ebdc82bb8e4c08e36a6cd2c4c767d6d125e6", "verified": 1, "declared": 1, "items": [{"item": "screen/meal-plan", "state": "verified", "lacks": []}, {"item": "flow/swap-meal", "state": "declared", "lacks": [{"code": "red", "name": "flow/swap-meal", "message": "flow/swap-meal's last replay was red, failing swap-said", "fix": "make the product pass it, then run `trot-cli replay --flow swap-meal` on the product as it is now, and commit {const:FLOWS}/swap-meal/{const:REPLAY}"}]}]}
    /// ```
    ///
    /// - `commit`: the product's commit it held the replays to.
    /// - `verified`, `declared`: how many demo flows and screens are each.
    /// - `items`: each, in the map's order, with its `state` and, where declared, each `lacks` with its `code`, the `name` of its `to:` it is about (empty where it names none), `message` and `fix`.
    ///
    /// It exits 0 whatever it finds: a declared item fails nothing. The codes of what an item lacks:
    ///
    /// {table:coverage_lack}
    ///
    /// ## What it reads of a replay
    ///
    /// Of `{const:REPLAY}` it reads only `kind` (`trot-cli.replay`), `version` (`1`), `commit`, `verdict` and, of each of `findings`, its `id`, `result` and `commit`; anything else, as `pictures` or a finding's `red`, it passes over. A record of another kind or version, or without a string `commit` or `verdict`, a list `findings`, or a string `id` on each finding, is refused (`bad_ledger`), naming what is missing; a finding's `result` and `commit` may be null or absent.
    ///
    /// ```json
    /// {"kind": "trot-cli.replay", "version": 1, "commit": "<sha>", "verdict": "red", "findings": [{"id": "cart-total", "result": "failed", "commit": "<sha>"}, {"id": "swap-said", "result": null, "commit": null}]}
    /// ```
    ///
    /// - `verdict` alone decides: `green` passes, any other verdict is the lack `red`, whatever the findings say.
    /// - A finding is named as failing only where its `result` is `failed` and its `commit` is the replay's own: one this replay did not assert, with `result` null or kept from an earlier replay on another commit, is not named. So a `cutoff` replay may be red naming none.
    ///
    /// ## What trips you up
    ///
    /// - Committing a replay's record moves the product's commit past the replay's: that is why `{const:ALWAYS_INERT}` are always inert. A change anywhere else makes every replay before it old: the server's, a flow's script, and `qa/up.sh`, which starts the product and so is part of what was replayed.
    /// - A flow's `to:` may also name screens and endpoints; only its `flow/<name>` count here. A screen's `to:` counts only its `screen/` names.
    /// - Items `dropped:` or `later:` have no `to:`, so they are neither verified nor declared.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Coverage {
        /// The product's repository, at its top.
        #[arg(long, default_value = ".", verbatim_doc_comment)]
        dir: String,
    },
    /// Writes one page of the product's account, and answers its numbers.
    ///
    /// Run it whenever you want to see how far the product has come. It runs `graduate inventory check`, `graduate parity` and `graduate coverage` in `--dir`, reading what each reads (the surface and the tracker asked once), and is refused where any of them is. It writes the page, one HTML file that fetches nothing, to `--out`, `{const:REPORT_OUT}` under `--dir` where not given; nothing else.
    ///
    /// ## What it answers
    ///
    /// ```json
    /// {"out": "./{const:REPORT_OUT}", "commit": "9f84ebdc82bb8e4c08e36a6cd2c4c767d6d125e6", "files": {"covered": 90, "ignored": 1764, "uncovered": 1}, "kinds": {"flow": 4, "screen": 12}, "places": {"demo": {"to": 14, "dropped": 1, "added": 0, "later": 1, "none": 0}, "product": {"to": 20, "dropped": 0, "added": 3, "later": 0, "none": 2}, "catalog": {"to": 2, "dropped": 0, "added": 0, "later": 10, "none": 6}}, "catalog_version": 1, "findings": {"inventory": 1, "parity": 2}, "coverage": {"verified": 3, "declared": 1}}
    /// ```
    ///
    /// - `out`: the page it wrote.
    /// - `commit`: the product's commit, as `graduate coverage` answers it.
    /// - `files`: the demo's files, as `graduate inventory check` counts them.
    /// - `kinds`: the inventory's items, by kind.
    /// - `places`: each side's items by their place, as `graduate parity` answers them.
    /// - `catalog_version`: the `[catalog] version` the product answered, `0` where none.
    /// - `findings`: how many findings `graduate inventory check` and `graduate parity` answer.
    /// - `coverage`: `verified` and `declared`, as `graduate coverage` answers them.
    ///
    /// It exits 0 whatever it finds.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Report {
        /// The product's repository, at its top.
        #[arg(long, default_value = ".", verbatim_doc_comment)]
        dir: String,
        /// The page to write; `{const:REPORT_OUT}` under `--dir` where not given.
        #[arg(long, verbatim_doc_comment)]
        out: Option<String>,
    },
    /// Answers each gap as a task, in the form factorium's idle runs file; graduate never files one itself.
    ///
    /// Without `--all` it answers the first task only. It reads what `graduate report` reads, and writes nothing. In the product's `factorium.toml`, `[idle]` runs it beside the fits, which file each task as an issue:
    ///
    /// ```text
    /// [idle]
    /// tasks = "graduate --version && graduate next --all"
    /// ```
    ///
    /// A task is one change that lands alone. Its kinds, in the order answered:
    ///
    /// {table:task_kind}
    ///
    /// ## What it answers
    ///
    /// ```json
    /// {"by": "graduate 0.1.0", "tasks": [{"kind": "declared", "summary": "record the trot flow that walks flow/swap and replay it green on the product", "files": ["{const:FLOWS}/swap-meal/"], "evidence": ["flow/swap-meal has no replay recorded"], "steps": "explore it where it has no script yet (`trot-cli explore --help`), then run `trot-cli replay --flow swap-meal` on the product as it is now, and commit {const:FLOWS}/swap-meal/{const:REPLAY}; then run `graduate coverage` and commit", "accept": "`graduate coverage` answers flow/swap verified"}], "counts": {"uncovered": 0, "unplaced": 0, "declared": 1, "closed-later": 0}, "next": "do each task by its steps, then check its accept and commit"}
    /// ```
    ///
    /// - `by`: the graduate that answered.
    /// - `tasks` (with `--all`), else `task`, the first or `null`: each with its `kind`, `summary`, the product's `files` it changes, the `evidence` it answers (each finding's message), its `steps` and its `accept`. Empty where there is no gap.
    /// - `counts`: how many tasks of each kind.
    /// - `next`: what to do.
    ///
    /// It exits 0 whatever it finds.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Next {
        /// The product's repository, at its top.
        #[arg(long, default_value = ".", verbatim_doc_comment)]
        dir: String,
        #[command(flatten)]
        all: agent_help::All,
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

/// `graduate inventory`'s commands.
#[derive(Subcommand)]
enum InventoryCommand {
    /// Checks the inventory and the ignore list against the demo at its commit, and answers every finding with its fix.
    ///
    /// Run it after `graduate init`, and again after each change to `{const:INVENTORY}` or `{const:IGNORE}` ([the files](help:formats)), until it finds nothing. It reads, in `--dir`, `{const:CONFIG}`, those two files, the demo's checkout under `{const:CHECKOUTS}/<commit>/` (with `git`, at the commit pinned, never its working files), and each `trot:` file under the product's `{const:FLOWS}/`; it writes nothing.
    ///
    /// It checks that each item has an id of its own, `<kind>/<name>` with a kind of [the model](help:model), and at least one evidence; that each cited file is in the demo at its commit, and cited lines are within it; that each `trot:` names a file of the product's trot-cli ledger; that each ignore glob says why and matches some file; and that every file of the demo is cited (whole or by lines) or matched by an ignore glob.
    ///
    /// ## What it answers
    ///
    /// ```json
    /// {"findings": [{"code": "uncovered", "file": "android/build.gradle", "message": "android/build.gradle is neither cited nor ignored", "fix": "cite it, or lines of it, in some item's evidence in {const:INVENTORY}, or ignore it with why in {const:IGNORE}"}], "covered": 90, "ignored": 1764, "uncovered": 1}
    /// ```
    ///
    /// - `findings`: each with its `code`, the `item` (its id) or `file` it is about where it is about one, `message` and `fix`; empty when all is well.
    /// - `covered`: the demo's files some evidence cites.
    /// - `ignored`: the files no evidence cites that an ignore glob matches.
    /// - `uncovered`: the files neither cited nor ignored, each also a finding.
    ///
    /// It exits 0 with no findings and {const:FOUND} with any. The codes of its findings:
    ///
    /// {table:flaw}
    ///
    /// ## What trips you up
    ///
    /// - Evidence is a path from the demo's top: `<file>`, `<file>:<line>` or `<file>:<from>-<to>`, lines counted from 1; a directory is not a file.
    /// - `*` matches within one directory and `**` across them: `docs/*` misses `docs/a/b.md`.
    /// - `trot: <path>` is a path from the product's top, under `{const:FLOWS}/`: a file of trot-cli's ledger.
    /// - A file both cited and ignored counts as covered; the glob still counts as matching.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Check {
        /// The product's repository.
        #[arg(long, default_value = ".", verbatim_doc_comment)]
        dir: String,
    },
}

/// The manual: every command, and the refusal codes.
fn help() -> Help {
    Help::new(Cli::command())
        .table::<Refusal>("refusal")
        .table::<Flaw>("flaw")
        .table::<parity::Flaw>("parity_flaw")
        .table::<Kind>("kind")
        .table::<coverage::Lack>("coverage_lack")
        .table::<next::TaskKind>("task_kind")
        .topic::<Model>()
        .topic::<Formats>()
        .topic::<Catalog>()
        .constant("CONFIG", config::CONFIG)
        .constant("INVENTORY", config::INVENTORY)
        .constant("PARITY", config::PARITY)
        .constant("IGNORE", config::IGNORE)
        .constant("CHECKOUTS", config::CHECKOUTS)
        .constant("FLOWS", surface::FLOWS)
        .constant("TRACKER", parity::TRACKER)
        .constant("TRACKER_VAR", parity::TRACKER_VAR)
        .constant("FOUND", Exit::FOUND.get())
        .constant("REPLAY", coverage::REPLAY)
        .constant("ALWAYS_INERT", coverage::ALWAYS_INERT.join("` and `"))
        .constant("CATALOG_VERSION", catalog::VERSION)
        .constant("REPORT_OUT", report::OUT)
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
        Command::Init { demo, dir, dry_run } => {
            match demo.as_deref().map(config::Demo::parse).transpose() {
                Ok(demo) => Request::Init {
                    demo,
                    dir,
                    dry_run: dry_run.dry_run,
                },
                Err(fault) => return Printed::Answer(Answer::refused(vec![fault])),
            }
        }
        Command::Inventory(InventoryCommand::Check { dir }) => Request::InventoryCheck { dir },
        Command::Parity { dir } => Request::Parity { dir },
        Command::Coverage { dir } => Request::Coverage { dir },
        Command::Report { dir, out } => Request::Report { dir, out },
        Command::Next { dir, all } => Request::Next { dir, all: all.all },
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
        let configs: Vec<_> = blocks
            .iter()
            .filter(|b| b.code.starts_with("[demo]"))
            .collect();
        assert_eq!(configs.len(), 1);
        graduate_core::config::Config::read(&configs[0].code).unwrap();
    }

    /// The manual's parity map is one graduate reads.
    #[test]
    fn the_manuals_parity_map_reads() {
        let blocks = agent_help::code_blocks(&super::help(), "yaml");
        let maps: Vec<_> = blocks
            .iter()
            .filter(|b| b.code.starts_with("demo:"))
            .collect();
        assert_eq!(maps.len(), 1);
        graduate_core::parity::Parity::read(&maps[0].code).unwrap();
    }

    /// clap refuses a malformed command tree here, not when a run reaches it.
    #[test]
    fn the_command_tree_is_well_formed() {
        <super::Cli as clap::CommandFactory>::command().debug_assert();
    }
}
