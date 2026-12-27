//! The real binary: what it prints on stdout and how it exits.

use std::process::Command;

/// The binary cargo built for these tests.
const BINARY: &str = env!("CARGO_BIN_EXE_graduate");

/// The binary, to run with `args`.
fn binary(args: &[&str]) -> Command {
    let mut command = Command::new(BINARY);
    command.args(args);
    command
}

/// Runs `command`: its stdout, as JSON, and its exit code.
fn run(mut command: Command) -> (serde_json::Value, i32) {
    let output = command.output().expect("the binary runs");
    let stdout = String::from_utf8(output.stdout).expect("stdout is UTF-8");
    let answer = serde_json::from_str(&stdout).expect("one JSON object");
    (answer, output.status.code().expect("the binary exits"))
}

#[test]
fn doctor_answers_its_findings_and_exits_0() {
    let answer = run(binary(&["doctor"]));
    assert_eq!(answer, (serde_json::json!({ "findings": [] }), 0));
}

#[test]
fn doctor_without_git_finds_it_missing_with_its_fix() {
    let empty = scratch("nogit");
    let mut command = binary(&["doctor"]);
    command.env("PATH", &empty);
    let (answer, code) = run(command);
    assert_eq!(code, 0, "{answer}");
    let finding = &answer["findings"][0];
    assert!(
        finding["finding"]
            .as_str()
            .unwrap()
            .contains("git --version"),
        "{answer}"
    );
    assert!(
        finding["fix"].as_str().unwrap().contains("install git"),
        "{answer}"
    );
}

#[test]
fn an_unknown_argument_is_refused_with_its_fix_and_exits_2() {
    let (answer, code) = run(binary(&["doctor", "--nope"]));
    assert_eq!(code, 2);
    assert_eq!(answer["faults"][0]["code"], "usage");
    assert!(
        answer["error"].as_str().unwrap().contains("--nope"),
        "{answer}"
    );
    assert!(
        answer["faults"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("--help"),
        "{answer}"
    );
}

/// A directory of one test's own under the temporary directory, removed with
/// everything in it when the test drops it, passed or failed: a path in it,
/// held for the test's whole run.
struct Scratch {
    root: std::path::PathBuf,
    path: std::path::PathBuf,
}

impl Scratch {
    /// `sub`, in the same scratch directory, removed with it.
    fn within(mut self, sub: &str) -> Self {
        self.path = self.root.join(sub);
        self
    }
}

impl std::ops::Deref for Scratch {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::ffi::OsStr> for Scratch {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path.as_os_str()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A directory of its own for one test, empty.
fn scratch(name: &str) -> Scratch {
    let root = std::env::temp_dir().join(format!("graduate-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    Scratch {
        path: root.clone(),
        root,
    }
}

/// Runs `git` in `dir`, kept from the user's config and any enclosing repo:
/// its stdout, trimmed.
fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let output = isolated(Command::new("git"), dir)
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// Makes `dir` a repository whose one commit holds its files: the commit.
fn repo(dir: &std::path::Path) -> String {
    git(dir, &["init", "--quiet", "--template="]);
    git(dir, &["add", "."]);
    git(dir, &["commit", "--quiet", "-m", "first"]);
    git(dir, &["rev-parse", "HEAD"])
}

/// `command` with git kept from the user's config and the source tree, and
/// starting no maintenance after a commit.
fn isolated(mut command: Command, dir: &std::path::Path) -> Command {
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", "maintenance.auto")
        .env("GIT_CONFIG_VALUE_0", "false")
        .env("GIT_CEILING_DIRECTORIES", dir.parent().unwrap())
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com");
    command
}

/// A demo repository whose one commit holds `App.swift` (one line),
/// `ui/Plan.swift` (three lines) and `notes/a.md`, and an empty product
/// directory: the two and the demo's commit.
fn demo_and_product(name: &str) -> (std::path::PathBuf, Scratch, String) {
    let product = scratch(name).within("product");
    let demo = product.parent().unwrap().join("demo");
    for dir in [product.to_path_buf(), demo.join("ui"), demo.join("notes")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(demo.join("App.swift"), "struct App {}\n").unwrap();
    std::fs::write(demo.join("ui/Plan.swift"), "a\nb\nc").unwrap();
    std::fs::write(demo.join("notes/a.md"), "x\n").unwrap();
    let commit = repo(&demo);
    (demo, product, commit)
}

/// `graduate init` of `demo@commit` in `product`.
fn init(demo: &std::path::Path, commit: &str, product: &std::path::Path) -> Command {
    let spec = format!("{}@{commit}", demo.display());
    let mut command = isolated(binary(&["init", "--demo", &spec]), product);
    command.arg("--dir").arg(product);
    command
}

/// The product's files, each path relative to it with its text, but git's.
fn files(product: &std::path::Path) -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, top: &std::path::Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().unwrap() == ".git" {
                continue;
            }
            if path.is_dir() {
                walk(&path, top, out);
            } else {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                out.push((path.strip_prefix(top).unwrap().display().to_string(), text));
            }
        }
    }
    let mut out = Vec::new();
    walk(product, product, &mut out);
    out.sort();
    out
}

/// `graduate init` with no `--demo`, in `product`.
fn init_pinned(product: &std::path::Path) -> Command {
    let mut command = isolated(binary(&["init"]), product);
    command.arg("--dir").arg(product);
    command
}

#[test]
fn init_pins_the_demo_run_again_changes_nothing_and_without_a_demo_checks_the_pin_out() {
    // First run: pins the demo, writes the empty files, checks the demo out.
    let (demo, product, commit) = demo_and_product("init");
    git(&product, &["init", "--quiet", "--template="]);
    let (answer, code) = run(init(&demo, &commit, &product));
    assert_eq!(code, 0, "first init: {answer}");
    let checkout = format!(".work/demo/{commit}");
    assert_eq!(
        answer,
        serde_json::json!({
            "changed": true,
            "dry_run": false,
            "wrote": ["graduate/graduate.toml", "graduate/inventory/demo.yaml", "graduate/parity.yaml", "graduate/ignore.yaml", ".gitignore"],
            "fetched": true,
            "demo": {"url": demo.display().to_string(), "commit": commit, "checkout": checkout},
        }),
        "first init's answer"
    );
    let config = std::fs::read_to_string(product.join("graduate/graduate.toml")).unwrap();
    let pinned = format!("url = \"{}\"\ncommit = \"{commit}\"\n", demo.display());
    assert!(config.contains(&pinned), "first init pins: {config}");
    assert_eq!(
        git(&product.join(&checkout), &["rev-parse", "HEAD"]),
        commit,
        "first init checks the commit out"
    );
    assert!(
        product.join(&checkout).join("App.swift").is_file(),
        "first init checks the demo's files out"
    );
    // git shows each file written, uncommitted, and ignores the checkout.
    let status = git(
        &product,
        &["status", "--porcelain", "--untracked-files=all"],
    );
    assert_eq!(
        status,
        "?? .gitignore\n?? graduate/graduate.toml\n?? graduate/ignore.yaml\n?? graduate/inventory/demo.yaml\n?? graduate/parity.yaml",
        "first init leaves its files, and only them, to git"
    );

    // Run again: changes nothing.
    let before = files(&product);
    let (answer, code) = run(init(&demo, &commit, &product));
    assert_eq!(
        (
            answer["changed"].clone(),
            answer["wrote"].clone(),
            answer["fetched"].clone(),
            code
        ),
        (
            serde_json::json!(false),
            serde_json::json!([]),
            serde_json::json!(false),
            0
        ),
        "init run again"
    );
    assert_eq!(files(&product), before, "init run again writes no file");

    // Without --demo: checks the pinned demo out again and writes no file.
    std::fs::remove_dir_all(product.join(".work")).unwrap();
    std::fs::remove_file(product.join("graduate/parity.yaml")).unwrap();
    let before = files(&product);
    let (answer, code) = run(init_pinned(&product));
    assert_eq!(code, 0, "init without a demo: {answer}");
    assert_eq!(
        (
            answer["changed"].clone(),
            answer["wrote"].clone(),
            answer["fetched"].clone(),
            answer["demo"]["commit"].clone()
        ),
        (
            serde_json::json!(true),
            serde_json::json!([]),
            serde_json::json!(true),
            serde_json::json!(commit)
        ),
        "init without a demo"
    );
    let head = git(&product.join(&checkout), &["rev-parse", "HEAD"]);
    assert_eq!(head, commit, "init without a demo checks the pin out");
    let after: Vec<_> = files(&product)
        .into_iter()
        .filter(|(path, _)| !path.starts_with(".work"))
        .collect();
    assert_eq!(after, before, "init without a demo writes no file");
    let (answer, code) = run(init_pinned(&product));
    assert_eq!(
        (answer["changed"].clone(), code),
        (serde_json::json!(false), 0),
        "init without a demo, run again"
    );
}

#[test]
fn init_without_a_demo_or_a_pin_is_refused_with_its_fix() {
    let (_, product, _) = demo_and_product("unpinned");
    let (answer, code) = run(init_pinned(&product));
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("not_initialised"), 4),
        "{answer}"
    );
    assert!(
        answer["faults"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("--demo <git-url>@<commit>"),
        "{answer}"
    );
    assert_eq!(files(&product), Vec::<(String, String)>::new());
}

#[test]
fn init_of_a_commit_the_demo_lacks_is_refused_and_writes_nothing() {
    let (demo, product, _) = demo_and_product("nocommit");
    let missing = "0123456789abcdef0123456789abcdef01234567";
    let (answer, code) = run(init(&demo, missing, &product));
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("no_such_commit"), 3),
        "{answer}"
    );
    assert!(
        answer["error"].as_str().unwrap().contains(missing),
        "{answer}"
    );
    assert!(
        answer["faults"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("git log"),
        "{answer}"
    );
    assert_eq!(files(&product), Vec::new());
    // The clone it refused is gone too, .git and all.
    let partial = product.join(format!(".work/demo/.{missing}.partial"));
    assert!(!partial.exists(), "{}", partial.display());
}

#[test]
fn init_of_a_short_commit_is_refused_with_its_fix() {
    let (demo, product, commit) = demo_and_product("short");
    let (answer, code) = run(init(&demo, &commit[..7], &product));
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("demo_spec"), 2),
        "{answer}"
    );
    assert!(
        answer["faults"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("git rev-parse"),
        "{answer}"
    );
}

#[test]
fn init_dry_run_answers_what_it_would_and_writes_nothing() {
    let (demo, product, commit) = demo_and_product("dry");
    let mut command = init(&demo, &commit, &product);
    command.arg("--dry-run");
    let (answer, code) = run(command);
    assert_eq!(
        (answer["changed"].clone(), answer["dry_run"].clone(), code),
        (serde_json::json!(true), serde_json::json!(true), 0)
    );
    assert_eq!(files(&product), Vec::new());
}

/// `graduate inventory check` in `product`.
fn check(product: &std::path::Path) -> Command {
    let mut command = isolated(binary(&["inventory", "check", "--dir"]), product);
    command.arg(product);
    command
}

/// A product initialised on the demo of `demo_and_product`, whose
/// `ui/Plan.swift` holds a fourth line in the working tree only, with a
/// ledger file, and the inventory and ignore list written as given.
fn product_with(name: &str, items: &str, ignore: &str) -> Scratch {
    let (demo, product, commit) = demo_and_product(name);
    assert_eq!(run(init(&demo, &commit, &product)).1, 0);
    let checkout = product.join(format!(".work/demo/{commit}"));
    std::fs::write(checkout.join("ui/Plan.swift"), "a\nb\nc\nd\n").unwrap();
    std::fs::create_dir_all(product.join("qa/flows/plan")).unwrap();
    std::fs::write(product.join("qa/flows/plan/flow.json"), "").unwrap();
    std::fs::write(product.join("graduate/inventory/demo.yaml"), items).unwrap();
    std::fs::write(product.join("graduate/ignore.yaml"), ignore).unwrap();
    product
}

#[test]
fn inventory_check_of_a_whole_inventory_exits_0_and_counts_lines_at_the_commit_exiting_1_on_a_finding()
 {
    let items = "items:\n  - id: screen/plan\n    what: The plan.\n    evidence:\n      - ui/Plan.swift:1-3\n      - App.swift:1\n      - trot: qa/flows/plan/flow.json\n";
    let ignore = "ignore:\n  - glob: notes/**\n    why: Notes, not the app.\n";
    let product = product_with("check", items, ignore);
    assert_eq!(
        run(check(&product)),
        (
            serde_json::json!({"findings": [], "covered": 2, "ignored": 1, "uncovered": 0}),
            0
        ),
        "a whole inventory"
    );

    // Line 4 is in the working tree's copy only: at the commit the file has 3.
    let items = "items:\n  - id: screen/plan\n    evidence: [ui/Plan.swift:2-4]\n";
    std::fs::write(product.join("graduate/inventory/demo.yaml"), items).unwrap();
    std::fs::write(product.join("graduate/ignore.yaml"), "ignore: []\n").unwrap();
    let (answer, code) = run(check(&product));
    assert_eq!(code, 1, "an inventory with a finding: {answer}");
    let found: Vec<_> = answer["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["code"].clone(), f["item"].clone(), f["file"].clone()))
        .collect();
    assert_eq!(
        found,
        [
            (
                serde_json::json!("bad_line"),
                serde_json::json!("screen/plan"),
                serde_json::json!("ui/Plan.swift")
            ),
            (
                serde_json::json!("uncovered"),
                serde_json::Value::Null,
                serde_json::json!("App.swift")
            ),
            (
                serde_json::json!("uncovered"),
                serde_json::Value::Null,
                serde_json::json!("notes/a.md")
            ),
        ],
        "an inventory with a finding finds each",
    );
    assert!(
        answer["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("has 3 lines"),
        "{answer}"
    );
    assert_eq!(
        (&answer["covered"], &answer["ignored"], &answer["uncovered"]),
        (
            &serde_json::json!(1),
            &serde_json::json!(0),
            &serde_json::json!(2)
        ),
        "an inventory with a finding counts each",
    );
}

#[test]
fn inventory_check_of_a_product_not_initialised_is_refused_with_its_fix_and_an_unreadable_config_is_an_io_fault()
 {
    let (_, product, _) = demo_and_product("uninit");
    let (answer, code) = run(check(&product));
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("not_initialised"), 4),
        "{answer}"
    );
    assert!(
        answer["faults"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("graduate init"),
        "{answer}"
    );
    std::fs::create_dir_all(product.join("graduate/graduate.toml")).unwrap();
    let (answer, code) = run(check(&product));
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("io"), 5),
        "{answer}"
    );
}

#[test]
fn catalog_lists_the_catalog_it_was_built_with_and_exits_0() {
    use graduate_core::catalog::{ENTRIES, VERSION};
    let expected = serde_json::json!({ "version": VERSION, "entries": ENTRIES });
    assert_eq!(run(binary(&["catalog"])), (expected, 0));
}

/// Writes an executable shell script at `path` with `body`.
fn script(path: &std::path::Path, body: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The parity map's `catalog:`, each entry owed by the same GitHub issue.
fn catalog_later() -> String {
    let entries = graduate_core::catalog::ENTRIES.iter();
    let places = entries.map(|entry| format!("  {}:\n    later: team/product#1\n", entry.id));
    format!("catalog:\n{}", places.collect::<String>())
}

/// A product whose map places its one demo item, its surface (a server
/// script's one endpoint, one trot flow) and every catalog entry, each of
/// those by a `later:` of the first issue of `product`, and a tracker script that answers
/// that issue open and no other: the product, and the tracker.
fn parity_product(name: &str) -> (Scratch, std::path::PathBuf) {
    let product = scratch(name).within("product");
    let root = product.parent().unwrap().to_owned();
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let config = format!(
        "[demo]\nurl = \"https://h/demo\"\ncommit = \"{commit}\"\n[catalog]\nversion = 1\n[surface]\nserver = \"server/openapi --json\"\n"
    );
    std::fs::create_dir_all(product.join("graduate/inventory")).unwrap();
    std::fs::create_dir_all(product.join("qa/flows/swap-meal")).unwrap();
    std::fs::write(product.join("graduate/graduate.toml"), config).unwrap();
    std::fs::write(
        product.join("graduate/inventory/demo.yaml"),
        "items:\n  - id: screen/plan\n    evidence: [a.swift]\n",
    )
    .unwrap();
    script(
        &product.join("server/openapi"),
        r#"echo '{"paths": {"/meal/list": {"post": {"operationId": "/meal/list"}}}}'"#,
    );
    let map = format!(
        "demo:\n  screen/plan:\n    to: [endpoint/meal/list]\nproduct:\n  flow/swap-meal:\n    later: product#1\n{}",
        catalog_later()
    );
    std::fs::write(product.join("graduate/parity.yaml"), map).unwrap();
    let tracker = root.join("gh");
    script(
        &tracker,
        r#"[ -f graduate/parity.yaml ] || exit 1
case "$*" in
    "issue list --state all --json number,state --limit 10000"|"issue list --state all --json number,state --limit 10000 --repo team/product") echo '[{"number":1,"state":"OPEN"}]' ;;
    *) exit 1 ;;
esac"#,
    );
    (product, tracker)
}

/// `graduate parity` in `product`, asking `tracker`.
fn parity(product: &std::path::Path, tracker: &std::path::Path) -> Command {
    let mut command = binary(&["parity", "--dir"]);
    command.arg(product).env("GRADUATE_TRACKER", tracker);
    command
}

#[test]
fn parity_of_a_whole_map_exits_0_and_finds_a_closed_later_and_a_stale_to_exiting_1() {
    let (product, tracker) = parity_product("parity-whole");
    let mut command = parity(&product, &tracker);
    command
        .env_remove("GRADUATE_TRACKER")
        .env("PATH", tracker.parent().unwrap());
    let (answer, code) = run(command);
    assert_eq!(code, 0, "a whole map: {answer}");
    assert_eq!(answer["findings"], serde_json::json!([]), "a whole map");
    assert_eq!(
        (answer["demo"].clone(), answer["surface"].clone()),
        (serde_json::json!(1), serde_json::json!(2)),
        "a whole map counts each side"
    );

    std::fs::create_dir_all(product.join("qa/flows/sign-in")).unwrap();
    let map = product.join("graduate/parity.yaml");
    let text = std::fs::read_to_string(&map).unwrap();
    let text = text
        .replace("endpoint/meal/list", "endpoint/meal/gone")
        .replacen("later: product#1", "later: product#2", 1);
    std::fs::write(&map, text).unwrap();
    let (answer, code) = run(parity(&product, &tracker));
    assert_eq!(
        code, 1,
        "a map with a missing issue and a stale to: {answer}"
    );
    let codes: Vec<_> = answer["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["code"].as_str().unwrap().to_owned(),
                f["item"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    let expect = |code: &str, item: &str| (code.to_owned(), item.to_owned());
    assert_eq!(
        codes,
        [
            expect("stale", "screen/plan"),
            expect("no_issue", "flow/swap-meal"),
            expect("no_place", "endpoint/meal/list"),
            expect("no_place", "flow/sign-in"),
        ],
        "a map with a missing issue and a stale to finds each",
    );
    assert!(
        answer["findings"][1]["fix"]
            .as_str()
            .unwrap()
            .contains("gh issue list")
    );
}

#[test]
fn parity_resolves_the_same_number_in_different_repositories_and_reads_old_references() {
    let (product, tracker) = parity_product("parity-repos");
    let map = product.join("graduate/parity.yaml");
    let text = std::fs::read_to_string(&map).unwrap();
    std::fs::write(
        &map,
        text.replace("later: product#1", "later: team/other#1"),
    )
    .unwrap();
    script(
        &tracker,
        r#"case "$*" in
    *" --repo team/product") echo '[{"number":1,"state":"OPEN"}]' ;;
    *" --repo team/other") echo '[{"number":1,"state":"CLOSED"}]' ;;
    *) exit 1 ;;
esac"#,
    );
    let (answer, code) = run(parity(&product, &tracker));
    assert_eq!(code, 1, "{answer}");
    assert_eq!(answer["findings"].as_array().unwrap().len(), 1, "{answer}");
    assert_eq!(answer["findings"][0]["code"], "closed_later");
    assert!(
        answer["findings"][0]["message"]
            .as_str()
            .unwrap()
            .contains("team/other#1")
    );

    std::fs::write(&map, text.replace("team/product#1", "product#1")).unwrap();
    script(&tracker, r#"echo '[{"number":1,"state":"OPEN"}]'"#);
    assert_eq!(run(parity(&product, &tracker)).1, 0);
    script(&tracker, r#"echo '{"status":"working"}'"#);
    assert_eq!(run(parity(&product, &tracker)).1, 2);
}

#[test]
fn parity_at_the_issue_limit_knows_listed_issues_but_cannot_prove_an_absence() {
    let (product, tracker) = parity_product("parity-limit");
    let map = product.join("graduate/parity.yaml");
    let entries = std::fs::read_to_string(&map).unwrap().replace("team/", "");
    std::fs::write(&map, entries.replace("product#1", "product#2")).unwrap();
    let list = (2..=graduate_core::parity::ISSUE_LIMIT + 1)
        .map(|n| format!(r#"{{"number":{n},"state":"OPEN"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    script(&tracker, &format!("echo '[{list}]'"));
    assert_eq!(run(parity(&product, &tracker)).1, 0);
    std::fs::write(map, entries).unwrap();
    let (answer, code) = run(parity(&product, &tracker));
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["faults"][0]["code"], "tracker_unreachable");
}

#[test]
fn parity_with_a_tracker_that_cannot_answer_is_refused_and_exits_2() {
    let (product, tracker) = parity_product("parity-tracker");
    let missing = product.join("no-tracker");
    let (answer, code) = run(parity(&product, &missing));
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("tracker_unreachable"), 2),
        "{answer}"
    );
    script(&tracker, "echo '[]'; echo 'GitHub unavailable' >&2; exit 1");
    let (answer, code) = run(parity(&product, &tracker));
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("tracker_unreachable"), 2),
        "{answer}"
    );
    assert!(
        answer["error"]
            .as_str()
            .unwrap()
            .contains("GitHub unavailable"),
        "{answer}"
    );
    for malformed in [
        "not JSON",
        "[{}]",
        r#"[{"number":1,"state":"OTHER"}]"#,
        r#"[{"number":0,"state":"OPEN"}]"#,
        r#"[{"number":1,"state":"OPEN"},{"number":1,"state":"CLOSED"}]"#,
    ] {
        script(&tracker, &format!("echo '{malformed}'"));
        let (answer, code) = run(parity(&product, &tracker));
        assert_eq!(code, 2, "{answer}");
        assert_eq!(answer["faults"][0]["code"], "tracker_unreachable");
    }
}

#[test]
fn parity_with_a_server_command_that_fails_is_refused_and_exits_3() {
    let (product, tracker) = parity_product("parity-server");
    script(
        &product.join("server/openapi"),
        "echo 'no such build' >&2; exit 1",
    );
    let (answer, code) = run(parity(&product, &tracker));
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("surface_unreadable"), 3),
        "{answer}"
    );
    assert!(
        answer["error"].as_str().unwrap().contains("no such build"),
        "{answer}"
    );
}

/// A product in git whose map has one demo flow, walked by the trot flow
/// `swap-meal`, and one demo screen, with an app script whose inventory has
/// that screen: the product, its first commit, and the flow's ledger.
fn coverage_product(name: &str) -> (Scratch, String, std::path::PathBuf) {
    let product = scratch(name).within("product");
    let ledger = product.join("qa/flows/swap-meal");
    std::fs::create_dir_all(&ledger).unwrap();
    std::fs::create_dir_all(product.join("graduate")).unwrap();
    let config = "[demo]\nurl = \"https://h/demo\"\ncommit = \"0123456789abcdef0123456789abcdef01234567\"\n[surface]\napp = \"apps/inventory\"\n";
    std::fs::write(product.join("graduate/graduate.toml"), config).unwrap();
    std::fs::write(
        product.join("graduate/parity.yaml"),
        "demo:\n  flow/swap:\n    to: [flow/swap-meal]\n  screen/plan:\n    to: [screen/WeekPlan#plan.row]\n",
    )
    .unwrap();
    script(
        &product.join("apps/inventory"),
        r#"echo '{"screens": [{"name": "WeekPlan", "identifiers": ["plan.row"]}]}'"#,
    );
    let commit = repo(&product);
    (product, commit, ledger)
}

/// A trot-cli 0.1.5 replay with verdict `red` and failed finding `cart-total`.
const REPLAY: &str = include_str!("../../graduate-core/testdata/trot-cli-replay.json");

/// Writes a green replay of the trot flow at `ledger` on `commit`.
fn write_replay(ledger: &std::path::Path, commit: &str) {
    let record = REPLAY
        .replace("<sha>", commit)
        .replace(r#""verdict": "red""#, r#""verdict": "green""#)
        .replace(r#""result": "failed""#, r#""result": "passed""#);
    std::fs::write(ledger.join("replay.json"), record).unwrap();
}

/// Records a green replay of the trot flow at `ledger` on `commit`, and
/// commits it.
fn record_replay(product: &std::path::Path, ledger: &std::path::Path, commit: &str) {
    write_replay(ledger, commit);
    git(product, &["add", "."]);
    git(product, &["commit", "--quiet", "-m", "ledger"]);
}

/// `graduate coverage` in `product`: each item's state and lack codes, and
/// the exit code.
fn coverage(product: &std::path::Path) -> (Vec<(String, String, Vec<String>)>, i32) {
    let mut command = binary(&["coverage", "--dir"]);
    command.arg(product);
    let (answer, code) = run(command);
    let items = answer["items"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|c| {
            let lacks = c["lacks"].as_array().unwrap();
            (
                c["item"].as_str().unwrap().to_owned(),
                c["state"].as_str().unwrap().to_owned(),
                lacks
                    .iter()
                    .map(|l| l["code"].as_str().unwrap().to_owned())
                    .collect(),
            )
        })
        .collect();
    (items, code)
}

/// What git answers of a replay's commit, each way; what coverage decides
/// of the answer is the pure crate's tests'.
#[test]
fn coverage_verifies_a_green_replay_whose_ledger_alone_was_committed_since() {
    let (product, commit, ledger) = coverage_product("coverage-green");
    let items = |flow: &str, lacks: &[&str]| {
        let lacks = lacks.iter().map(|l| (*l).to_owned()).collect();
        let item = |id: &str, state: &str, lacks| (id.to_owned(), state.to_owned(), lacks);
        let items = vec![
            item("flow/swap", flow, lacks),
            item("screen/plan", "verified", vec![]),
        ];
        (items, 0)
    };
    record_replay(&product, &ledger, &commit);
    assert_eq!(coverage(&product), items("verified", &[]), "ledger alone");
    std::fs::write(product.join("server.rs"), "fn main() {}\n").unwrap();
    git(&product, &["add", "."]);
    git(&product, &["commit", "--quiet", "-m", "server"]);
    assert_eq!(coverage(&product), items("declared", &["old"]), "server");
    write_replay(&ledger, &"f".repeat(40));
    assert_eq!(coverage(&product), items("declared", &["old"]), "no commit");
}

#[test]
fn coverage_of_a_ledger_that_does_not_read_is_refused_and_exits_4() {
    let (product, _, ledger) = coverage_product("coverage-badledger");
    std::fs::write(ledger.join("replay.json"), "{").unwrap();
    let mut command = binary(&["coverage", "--dir"]);
    command.arg(&product);
    let (answer, code) = run(command);
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("bad_ledger"), 4),
        "{answer}"
    );
    let fix = answer["faults"][0]["fix"].as_str().unwrap();
    assert!(fix.contains("qa/flows/swap-meal/replay.json"), "{fix}");
    assert!(fix.contains("graduate coverage --help"), "{fix}");
}

#[test]
fn coverage_outside_a_git_checkout_is_refused_and_exits_4() {
    let (product, _, _) = coverage_product("coverage-nogit");
    std::fs::remove_dir_all(product.join(".git")).unwrap();
    let mut command = binary(&["coverage", "--dir"]);
    command.arg(&product);
    let (answer, code) = run(command);
    assert_eq!(
        (answer["faults"][0]["code"].clone(), code),
        (serde_json::json!("no_commit"), 4),
        "{answer}"
    );
}

/// A product in git on a demo of four files, with a gap of each kind:
/// `ui/Week.swift` neither cited nor ignored, `rule/limit` and the surface's
/// `screen/Settings` with no place, `flow/swap` declared (its trot flow never
/// run), and `flow/old` `later:` an issue the tracker answers closed. The
/// demo is committed where `init` checks it out, so nothing clones it. The
/// product, its commit, the tracker, and the flow's ledger.
fn account_product(name: &str) -> (Scratch, String, std::path::PathBuf, std::path::PathBuf) {
    let product = scratch(name).within("product");
    let demo = product.join(".work/demo/new");
    std::fs::create_dir_all(demo.join("ui")).unwrap();
    std::fs::create_dir_all(demo.join("notes")).unwrap();
    for file in ["App.swift", "ui/Plan.swift", "ui/Week.swift", "notes/a.md"] {
        std::fs::write(demo.join(file), "x\n").unwrap();
    }
    let commit = repo(&demo);
    std::fs::rename(&demo, demo.with_file_name(&commit)).unwrap();
    std::fs::write(product.join(".gitignore"), ".work/\n").unwrap();
    std::fs::create_dir_all(product.join("graduate/inventory")).unwrap();
    let config = format!(
        "[demo]\nurl = \"https://h/demo\"\ncommit = \"{commit}\"\n[catalog]\nversion = 1\n[surface]\napp = \"apps/inventory\"\n"
    );
    std::fs::write(product.join("graduate/graduate.toml"), config).unwrap();
    script(
        &product.join("apps/inventory"),
        r#"echo '{"screens": [{"name": "WeekPlan", "identifiers": ["plan.row"]}, {"name": "Settings", "identifiers": []}]}'"#,
    );
    let ledger = product.join("qa/flows/swap-meal");
    std::fs::create_dir_all(&ledger).unwrap();
    std::fs::write(ledger.join("flow.json"), "{}").unwrap();
    std::fs::create_dir_all(product.join("docs/adr")).unwrap();
    std::fs::write(product.join("docs/adr/1.md"), "# 1\n").unwrap();
    std::fs::write(
        product.join("graduate/inventory/demo.yaml"),
        "items:\n  - id: screen/plan\n    evidence: [ui/Plan.swift]\n  - id: flow/swap\n    evidence: [App.swift]\n  - id: flow/old\n    evidence: [App.swift]\n  - id: rule/limit\n    evidence: [App.swift]\n",
    )
    .unwrap();
    std::fs::write(
        product.join("graduate/ignore.yaml"),
        "ignore:\n  - glob: notes/**\n    why: Notes, not the app.\n",
    )
    .unwrap();
    let map = format!(
        "demo:\n  screen/plan:\n    to: [screen/WeekPlan#plan.row]\n  flow/swap:\n    to: [flow/swap-meal]\n  flow/old:\n    later: product#2\nproduct: {{}}\n{}",
        catalog_later()
    );
    std::fs::write(product.join("graduate/parity.yaml"), map).unwrap();
    let commit = repo(&product);
    let tracker = product.parent().unwrap().join("tracker");
    script(
        &tracker,
        r#"echo '[{"number":1,"state":"OPEN"},{"number":2,"state":"CLOSED"}]'"#,
    );
    (product, commit, tracker, ledger)
}

/// `graduate <args> --dir <product>`, asking `tracker`.
fn in_dir(args: &[&str], product: &std::path::Path, tracker: &std::path::Path) -> Command {
    let mut command = isolated(binary(args), product);
    command
        .arg("--dir")
        .arg(product)
        .env("GRADUATE_TRACKER", tracker);
    command
}

fn in_product(
    args: &[&str],
    product: &std::path::Path,
    tracker: &std::path::Path,
) -> (serde_json::Value, i32) {
    run(in_dir(args, product, tracker))
}

/// Inspect the plan as text. Submitting it would start real workers.
fn plan(args: &[&str], product: &std::path::Path, tracker: &std::path::Path) -> String {
    let output = in_dir(args, product, tracker)
        .arg("--plan")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn next_plan_carries_every_json_task_in_order_with_unique_plain_names() {
    let (product, _, tracker, _) = account_product("next-plan");
    let (answer, code) = in_product(&["next", "--all"], &product, &tracker);
    assert_eq!(code, 0, "{answer}");
    let output = plan(&["next"], &product, &tracker);
    assert_eq!(output, plan(&["next", "--all"], &product, &tracker));
    assert!(output.contains("later: owner/repo#number"), "{output}");
    assert!(output.contains("replay `swap-meal`"), "{output}");
    assert!(
        output.contains("qa/flows/swap-meal/replay.json"),
        "{output}"
    );
    let tasks = answer["tasks"].as_array().unwrap();
    let blocks: Vec<_> = output
        .strip_prefix("=== ")
        .unwrap()
        .split("\n=== ")
        .collect();
    assert_eq!(blocks.len(), tasks.len(), "{output}");
    let mut names = std::collections::BTreeSet::new();
    for (block, task) in blocks.iter().zip(tasks) {
        let (head, body) = block.split_once("\n\n").unwrap();
        let mut lines = head.lines();
        let name = lines.next().unwrap();
        assert!(!name.is_empty() && names.insert(name), "{head}");
        assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        let files = task["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect::<Vec<_>>()
            .join(", ");
        assert_eq!(lines.next().unwrap(), format!("files: {files}"));
        assert_eq!(
            lines.next().unwrap(),
            format!("kind: {}", task["kind"].as_str().unwrap())
        );
        assert_eq!(lines.next(), None);
        assert!(
            body.contains("Read") && body.contains("graduate/"),
            "{body}"
        );
        for field in ["summary", "steps", "accept"] {
            assert!(body.contains(task[field].as_str().unwrap()), "{body}");
        }
        for item in task["evidence"].as_array().unwrap() {
            assert!(body.contains(item.as_str().unwrap()), "{body}");
        }
    }
}

#[test]
fn parity_plan_groups_open_items_by_issue_and_skips_closed_or_missing_issues() {
    let (product, tracker) = parity_product("parity-plan");
    let map = product.join("graduate/parity.yaml");
    let text = std::fs::read_to_string(&map).unwrap();
    let text = text.replace(
        "later: product#1",
        "later: https://github.com/team/product/issues/1",
    );
    std::fs::write(&map, &text).unwrap();
    let output = plan(&["parity"], &product, &tracker);
    assert_eq!(output.matches("=== ").count(), 1, "{output}");
    for part in [
        "files: graduate/parity.yaml\nkind: owed\n\n",
        "team/product#1",
        "gh issue view 1 --repo team/product",
        "flow/swap-meal",
        "account/apple",
        "graduate parity",
    ] {
        assert!(output.contains(part), "missing {part} in {output}");
    }
    script(&tracker, r#"echo '[{"number":1,"state":"CLOSED"}]'"#);
    assert_eq!(plan(&["parity"], &product, &tracker), "");
    script(&tracker, "echo '[]'");
    assert_eq!(plan(&["parity"], &product, &tracker), "");
    script(&tracker, "echo 'offline' >&2; exit 1");
    let refused = in_dir(&["parity", "--plan"], &product, &tracker)
        .output()
        .unwrap();
    assert_eq!(refused.status.code(), Some(2));
    assert!(refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("tracker_unreachable"));
    std::fs::write(&map, "demo: {}\n").unwrap();
    assert_eq!(plan(&["parity"], &product, &tracker), "");
    assert_eq!(run(parity(&product, &tracker)).1, 1);
}

#[test]
fn a_plan_pipe_never_receives_a_refusal() {
    for command in ["next", "parity"] {
        let output = binary(&[command, "--plan", "--unknown"]).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("usage"));
    }
}

#[test]
fn report_writes_the_page_with_the_numbers_the_three_checks_answer() {
    let (product, commit, tracker, _) = account_product("report");
    let (report, code) = in_product(&["report"], &product, &tracker);
    assert_eq!(code, 0, "{report}");
    assert_eq!(
        report["files"],
        serde_json::json!({"covered": 2, "ignored": 1, "uncovered": 1})
    );
    assert_eq!(
        report["findings"],
        serde_json::json!({"inventory": 1, "parity": 3})
    );
    assert_eq!(
        report["places"]["demo"],
        serde_json::json!({"to": 2, "dropped": 0, "added": 0, "later": 1, "none": 1})
    );
    assert_eq!(
        report["places"]["product"],
        serde_json::json!({"to": 2, "dropped": 0, "added": 0, "later": 0, "none": 1})
    );
    let entries = graduate_core::catalog::ENTRIES.len();
    assert_eq!(
        report["places"]["catalog"],
        serde_json::json!({"to": 0, "dropped": 0, "added": 0, "later": entries, "none": 0})
    );
    assert_eq!(
        report["coverage"],
        serde_json::json!({"verified": 1, "declared": 1})
    );
    assert_eq!(report["commit"], commit);
    assert_eq!(
        report["kinds"],
        serde_json::json!({"flow": 2, "rule": 1, "screen": 1})
    );
    let out = product.join(".work/report.html");
    assert_eq!(report["out"], out.display().to_string());
    let page = std::fs::read_to_string(&out).unwrap();
    assert!(page.starts_with("<!DOCTYPE html>"), "{page}");
    assert!(
        page.contains("flow/swap"),
        "the declared flow is listed: {page}"
    );
    let elsewhere = product.parent().unwrap().join("page.html");
    let mut command = isolated(binary(&["report", "--out"]), &product);
    command
        .arg(&elsewhere)
        .arg("--dir")
        .arg(&product)
        .env("GRADUATE_TRACKER", &tracker);
    assert_eq!(run(command).1, 0);
    assert!(elsewhere.is_file());
}

#[test]
fn next_all_answers_a_task_of_each_gap_and_none_once_all_are_closed() {
    let (product, commit, tracker, ledger) = account_product("next");
    let (answer, code) = in_product(&["next", "--all"], &product, &tracker);
    assert_eq!(code, 0, "{answer}");
    let tasks: Vec<_> = answer["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["kind"].as_str().unwrap().to_owned(),
                t["evidence"].as_array().unwrap().len(),
            )
        })
        .collect();
    let task = |kind: &str, evidence| (kind.to_owned(), evidence);
    assert_eq!(
        tasks,
        [
            task("uncovered", 1),
            task("unplaced", 1),
            task("unplaced", 1),
            task("declared", 1),
            task("closed-later", 1),
        ],
        "{answer}"
    );
    assert!(
        answer["tasks"][0]["summary"]
            .as_str()
            .unwrap()
            .contains("ui/"),
        "{answer}"
    );
    assert_eq!(
        answer["counts"],
        serde_json::json!({"uncovered": 1, "unplaced": 2, "declared": 1, "closed-later": 1})
    );
    let version = env!("CARGO_PKG_VERSION");
    let version = option_env!("GRADUATE_RELEASE").unwrap_or(version);
    assert_eq!(answer["by"], format!("graduate {version}"));
    let (first, _) = in_product(&["next"], &product, &tracker);
    assert_eq!(first["task"], answer["tasks"][0]);

    // Close every gap: cite the file, place the items, run the flow green.
    let inventory = product.join("graduate/inventory/demo.yaml");
    let text = std::fs::read_to_string(&inventory).unwrap();
    std::fs::write(
        &inventory,
        text.replace("[ui/Plan.swift]", "[ui/Plan.swift, ui/Week.swift]"),
    )
    .unwrap();
    let map = product.join("graduate/parity.yaml");
    let text = std::fs::read_to_string(&map).unwrap();
    let text = text
        .replace(
            "later: product#2",
            "dropped: no longer\n    adr: docs/adr/1.md\n  rule/limit:\n    dropped: no limit\n    adr: docs/adr/1.md",
        )
        .replace(
            "product: {}",
            "product:\n  screen/Settings:\n    added: settings\n    adr: docs/adr/1.md",
        );
    std::fs::write(&map, text).unwrap();
    write_replay(&ledger, &commit);
    let (answer, code) = in_product(&["next", "--all"], &product, &tracker);
    assert_eq!(
        (answer["tasks"].clone(), code),
        (serde_json::json!([]), 0),
        "{answer}"
    );
    assert_eq!(
        answer["counts"],
        serde_json::json!({"uncovered": 0, "unplaced": 0, "declared": 0, "closed-later": 0}),
        "no task counts none of any kind"
    );
    assert_eq!(plan(&["next"], &product, &tracker), "");
    assert!(
        answer["next"]
            .as_str()
            .unwrap()
            .starts_with("nothing to do"),
        "{answer}"
    );
}

/// What `--version` and the help say: the release it was built as; how
/// `parity` asks the tracker and what answer it reads; and, in a product
/// that also runs docfit, the `docfit.toml` line that keeps the map's
/// `later:` refs from its `local_ref`.
#[test]
fn version_and_help_say_the_release_the_tracker_and_the_docfit_ignore() {
    let said = |args: &[&str]| {
        let output = binary(args).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{args:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let formats = said(&["help", "formats"]);
    assert!(
        formats.contains(r#"ignore = ["graduate/parity.yaml"]"#),
        "{formats}"
    );
    assert!(formats.contains("local_ref"), "{formats}");
    let init = said(&["init", "--help"]);
    assert!(init.contains("docfit"), "{init}");
    for command in ["next", "parity"] {
        let help = said(&[command, "--help"]);
        assert!(
            help.contains(&format!(
                "graduate {command} --plan | ringmaster plan --crew '"
            )),
            "{help}"
        );
        assert!(help.contains("--plan-file -"), "{help}");
    }
    let parity = said(&["parity", "--help"]);
    for said in [
        "GRADUATE_TRACKER",
        "gh issue list --state all --json number,state --limit 10000",
        "--repo",
        r#"{"number": 7, "state": "CLOSED"}"#,
        r#"{"number": 1, "state": "OPEN"}"#,
        "no_issue",
    ] {
        assert!(
            parity.contains(said),
            "parity --help lacks {said}: {parity}"
        );
    }
    let release = option_env!("GRADUATE_RELEASE").unwrap_or(env!("CARGO_PKG_VERSION"));
    let version = said(&["--version"]);
    assert_eq!(version, format!("graduate {release}\n"), "--version");
}

/// The stand-in tracker `graduate parity --help` gives, run as it is: an
/// agent that copies it has a tracker graduate accepts.
#[test]
fn parity_help_s_stand_in_tracker_is_accepted() {
    let output = binary(&["parity", "--help"])
        .output()
        .expect("the binary runs");
    let help = String::from_utf8(output.stdout).expect("stdout is UTF-8");
    let stub = help
        .split_once("```sh\n")
        .and_then(|(_, rest)| rest.split_once("```"))
        .map(|(stub, _)| stub)
        .unwrap_or_else(|| panic!("parity --help gives no stand-in tracker: {help}"));
    let stub: String = stub
        .trim_end()
        .lines()
        .map(|line| format!("{}\n", line.trim_start()))
        .collect();
    assert_eq!(stub.lines().count(), 3, "a three-line stand-in: {stub}");
    let (product, tracker) = parity_product("parity-help-stub");
    std::fs::write(&tracker, stub).unwrap();
    let (answer, code) = run(parity(&product, &tracker));
    assert_eq!(code, 0, "the help's stand-in, every issue open: {answer}");
    assert_eq!(answer["findings"], serde_json::json!([]), "{answer}");
}
