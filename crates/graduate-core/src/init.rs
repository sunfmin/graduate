//! What `graduate init` decides: the demo a `--demo` names, the text of
//! `graduate/graduate.toml` and of each empty file, and which of them a
//! product still lacks. The effect crate reads the product and fetches the
//! demo; this module only decides from what it read.

use serde::{Deserialize, Serialize};

use crate::{Fault, Refusal};

/// The file that pins the demo: its URL and commit.
pub const CONFIG: &str = "graduate/graduate.toml";
/// The demo's inventory: its items, each with its evidence.
pub const INVENTORY: &str = "graduate/inventory/demo.yaml";
/// The parity map: where each item goes.
pub const PARITY: &str = "graduate/parity.yaml";
/// The demo's files no item cites, each glob with why.
pub const IGNORE: &str = "graduate/ignore.yaml";
/// Where the demo is checked out, one directory per commit, never committed.
pub const CHECKOUTS: &str = ".work/demo";
/// The product's ignore file, which keeps the checkouts out of git.
pub const GITIGNORE: &str = ".gitignore";
/// The line of `.gitignore` that keeps the checkouts out of git.
pub const WORK_IGNORED: &str = ".work/";

/// The files `init` writes empty, each path with its text.
pub const EMPTY: [(&str, &str); 3] = [
    (
        INVENTORY,
        "# The demo's items, each with its evidence: `graduate help formats`.\nitems: []\n",
    ),
    (
        PARITY,
        "# Where each item goes: `graduate help formats`.\ndemo: {}\nproduct: {}\ncatalog: {}\n",
    ),
    (
        IGNORE,
        "# The demo's files no item cites, each with why: `graduate help formats`.\nignore: []\n",
    ),
];

/// A demo pinned to one commit: what `--demo <git-url>@<commit>` names and
/// `graduate.toml` holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Demo {
    url: String,
    commit: Commit,
}

impl Demo {
    /// Reads `<git-url>@<commit>`, split at its last `@`, so a URL such as
    /// `git@host:a/b.git` keeps its own. The commit is a full object name:
    /// 40 or 64 lowercase hex digits.
    pub fn parse(spec: &str) -> Result<Demo, Fault> {
        let Some((url, commit)) = spec.rsplit_once('@') else {
            return Err(demo_fault(format!(
                "`{spec}` names no commit: it has no `@`"
            )));
        };
        Demo::new(url, commit).map_err(demo_fault)
    }

    /// A demo from its two parts, or why they are not one.
    fn new(url: &str, commit: &str) -> Result<Demo, String> {
        if !url_is_plain(url) {
            return Err(format!(
                "`{url}` is no git URL: it is empty or holds a space, a quote, a backslash or a control character"
            ));
        }
        let Some(commit) = Commit::new(commit) else {
            return Err(format!(
                "`{commit}` is no full commit: it is 40 (or 64) lowercase hex digits, as `git rev-parse <commit>` prints it"
            ));
        };
        Ok(Demo {
            url: url.to_owned(),
            commit,
        })
    }

    /// The demo's git URL.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The commit it is pinned to.
    pub fn commit(&self) -> &str {
        self.commit.as_str()
    }

    /// Where the product keeps the demo checked out at its commit.
    pub fn checkout(&self) -> String {
        format!("{CHECKOUTS}/{}", self.commit.as_str())
    }

    /// `graduate.toml`, as `init` writes it.
    pub fn config(&self) -> String {
        format!(
            "# The demo this product graduates from: `graduate help formats`.\n[demo]\nurl = \"{}\"\ncommit = \"{}\"\n",
            self.url,
            self.commit.as_str()
        )
    }
}

/// `graduate.toml` as read: the demo it pins, the catalog version the
/// product has answered, where it says one (`graduate help catalog`), and
/// the commands that answer its surface, and the paths whose change since a
/// trot flow's check leaves it current (`graduate coverage --help`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub demo: Demo,
    pub catalog: Option<u32>,
    pub surface: Sources,
    pub inert: Vec<String>,
}

/// `[surface]`: the command that answers the server's OpenAPI document,
/// and the one that answers the app's inventory, each where it is set.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Sources {
    pub server: Option<String>,
    pub app: Option<String>,
}

impl Config {
    /// Reads `graduate.toml`: a `[demo]` table with `url` and `commit`, each
    /// a plain quoted string, and an optional `[catalog]` table with
    /// `version`, a whole number, and an optional `[surface]` table with
    /// `server` and `app`, each a plain quoted string, and an optional
    /// `[coverage]` table with `inert`, a list of quoted globs on one line;
    /// comments and blank lines aside, nothing else.
    pub fn read(text: &str) -> Result<Config, Fault> {
        let mut table = "";
        let mut url = None;
        let mut commit = None;
        let mut catalog = None;
        let mut surface = Sources::default();
        let mut inert = None;
        for (at, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                table = line;
                continue;
            }
            let at = at.saturating_add(1);
            let bad = || config_fault(format!("its line {at} is `{line}`"));
            let Some((key, value)) = line.split_once('=') else {
                return Err(bad());
            };
            let value = value.trim();
            match (table, key.trim()) {
                ("[demo]", "url") if url.is_none() => url = Some(quoted(value).ok_or_else(bad)?),
                ("[demo]", "commit") if commit.is_none() => {
                    commit = Some(quoted(value).ok_or_else(bad)?)
                }
                ("[catalog]", "version") if catalog.is_none() => {
                    let version = value.parse::<u32>().map_err(|_| {
                        config_fault(format!(
                            "its line {at} is `{line}`: the version is a whole number"
                        ))
                    })?;
                    catalog = Some(version);
                }
                ("[surface]", "server") if surface.server.is_none() => {
                    surface.server = Some(quoted(value).ok_or_else(bad)?.to_owned())
                }
                ("[surface]", "app") if surface.app.is_none() => {
                    surface.app = Some(quoted(value).ok_or_else(bad)?.to_owned())
                }
                ("[coverage]", "inert") if inert.is_none() => {
                    let globs = globs(value)
                        .map_err(|why| config_fault(format!("its line {at} is `{line}`: {why}")))?;
                    inert = Some(globs);
                }
                _ => return Err(bad()),
            }
        }
        match (url, commit) {
            (Some(url), Some(commit)) => Ok(Config {
                demo: Demo::new(url, commit).map_err(config_fault)?,
                catalog,
                surface,
                inert: inert.unwrap_or_default(),
            }),
            _ => Err(config_fault(String::from(
                "it lacks `url` or `commit` under `[demo]`",
            ))),
        }
    }
}

/// `value` without the double quotes around it, where it has them.
fn quoted(value: &str) -> Option<&str> {
    value.strip_prefix('"')?.strip_suffix('"')
}

/// A list of globs, `["docs/**", "*.md"]`: each a plain quoted string with
/// no comma in it, and each a glob that parses.
fn globs(value: &str) -> Result<Vec<String>, String> {
    let not_list = || String::from("`inert` is a list of quoted globs, as `[\"docs/**\"]`");
    let inner = value
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .ok_or_else(not_list)?;
    let mut globs = Vec::new();
    for part in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let glob = quoted(part).ok_or_else(not_list)?;
        crate::inventory::matcher(glob)
            .map_err(|why| format!("the glob `{glob}` does not parse: {why}"))?;
        globs.push(glob.to_owned());
    }
    Ok(globs)
}

/// A git URL graduate writes as it is: not empty, and no space, quote,
/// backslash or control character in it.
fn url_is_plain(url: &str) -> bool {
    !url.is_empty()
        && !url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\\')
}

/// A commit in full, as `git rev-parse` prints it: 40 (SHA-1) or 64
/// (SHA-256) lowercase hex digits. Only `new` makes one, so a branch name or
/// a short commit never becomes a pin.
#[flux_rs::refined_by(len: int)]
#[flux_rs::invariant(len == 40 || len == 64)]
#[derive(Debug, PartialEq, Eq)]
pub struct Commit {
    text: String,
    #[field(usize[len])]
    len: usize,
}

impl Commit {
    /// `text` as a commit, where it is one in full.
    pub fn new(text: &str) -> Option<Commit> {
        let len = text.len();
        if !(len == 40 || len == 64) {
            return None;
        }
        if !text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return None;
        }
        Some(Commit {
            text: text.to_owned(),
            len,
        })
    }

    /// The commit's hex digits.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl Clone for Commit {
    // Written out: Flux cannot check a derive on a struct with an invariant.
    fn clone(&self) -> Commit {
        Commit {
            text: self.text.clone(),
            len: self.len,
        }
    }
}

impl Serialize for Commit {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.text)
    }
}

impl<'de> Deserialize<'de> for Commit {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Commit, D::Error> {
        let text = String::deserialize(deserializer)?;
        match Commit::new(&text) {
            Some(commit) => Ok(commit),
            None => Err(serde::de::Error::custom("not a commit in full")),
        }
    }
}

/// The refusal of a `--demo` that does not read.
fn demo_fault(message: String) -> Fault {
    Fault {
        code: Refusal::DemoSpec,
        message,
        fix: String::from(
            "give `--demo <git-url>@<commit>`, the commit in full: `git rev-parse <commit>` in a clone of the demo prints it",
        ),
    }
}

/// The refusal of a `graduate.toml` that does not read.
fn config_fault(why: String) -> Fault {
    Fault {
        code: Refusal::BadConfig,
        message: format!("{CONFIG} does not read: {why}"),
        fix: format!(
            "write {CONFIG} as `graduate help formats` shows it: a `[demo]` table with `url` and `commit`"
        ),
    }
}

/// What the effect crate read of the product before `init`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// `graduate.toml`'s text, where it exists.
    pub config: Option<String>,
    /// Which of the empty files exist: the inventory, the parity map, the
    /// ignore list.
    pub files: [bool; 3],
    /// `.gitignore`'s text, where it exists.
    pub gitignore: Option<String>,
    /// The commit the demo's checkout is at, where it is a checkout.
    pub checkout_at: Option<String>,
}

/// A file `init` writes whole: its path in the product, and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    pub path: &'static str,
    pub text: String,
}

/// What `init` does: the files it writes, and whether it fetches the demo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub writes: Vec<Write>,
    pub fetch: bool,
}

impl Plan {
    /// Whether it changes anything.
    pub fn changes(&self) -> bool {
        self.fetch || !self.writes.is_empty()
    }
}

/// Decides `init` for `demo` on a product of which `seen` was read: each
/// file only where it is absent, `.gitignore` only where it does not keep
/// the checkouts out yet, the demo fetched only where it is not checked out
/// at its commit. A `graduate.toml` that pins another demo or commit is
/// refused, never rewritten.
pub fn plan(demo: &Demo, seen: &Seen) -> Result<Plan, Fault> {
    let mut writes = Vec::new();
    match &seen.config {
        None => writes.push(Write {
            path: CONFIG,
            text: demo.config(),
        }),
        Some(text) => {
            let pinned = Config::read(text)?.demo;
            if &pinned != demo {
                return Err(Fault {
                    code: Refusal::PinnedElsewhere,
                    message: format!(
                        "{CONFIG} pins {}@{}, not {}@{}",
                        pinned.url,
                        pinned.commit.as_str(),
                        demo.url,
                        demo.commit.as_str()
                    ),
                    fix: format!(
                        "run init with the demo {CONFIG} pins; to move the pin, edit {CONFIG} itself"
                    ),
                });
            }
        }
    }
    for ((path, text), present) in EMPTY.into_iter().zip(seen.files) {
        if !present {
            writes.push(Write {
                path,
                text: text.to_owned(),
            });
        }
    }
    if let Some(text) = gitignore(seen.gitignore.as_deref()) {
        writes.push(Write {
            path: GITIGNORE,
            text,
        });
    }
    let fetch = seen.checkout_at.as_deref() != Some(demo.commit());
    Ok(Plan { writes, fetch })
}

/// The demo `graduate.toml` pins, for an `init` given no `--demo`: refused
/// where the product has no `graduate.toml` yet, since nothing pins one.
pub fn pinned(config: Option<&str>) -> Result<Demo, Fault> {
    match config {
        Some(text) => Ok(Config::read(text)?.demo),
        None => Err(Fault {
            code: Refusal::NotInitialised,
            message: format!("{CONFIG} does not exist, so no demo is pinned"),
            fix: format!(
                "run `graduate init --demo <git-url>@<commit>` once, the commit in full, to write {CONFIG}; after that `graduate init` alone checks the demo out"
            ),
        }),
    }
}

/// Decides `init` with no `--demo`, on a product whose `graduate.toml`
/// pins `demo`: no file written, the demo fetched only where `checkout_at`
/// is not its commit.
pub fn fetch_only(demo: &Demo, checkout_at: Option<&str>) -> Plan {
    Plan {
        writes: Vec::new(),
        fetch: checkout_at != Some(demo.commit()),
    }
}

/// `.gitignore` with `.work/` added, or `None` where it ignores `.work`
/// already, by any of the lines that do.
fn gitignore(text: Option<&str>) -> Option<String> {
    let text = text.unwrap_or("");
    let ignored = text
        .lines()
        .map(str::trim)
        .any(|line| matches!(line, ".work" | ".work/" | "/.work" | "/.work/"));
    if ignored {
        return None;
    }
    let newline = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    Some(format!("{text}{newline}{WORK_IGNORED}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    fn demo() -> Demo {
        Demo::parse(&format!("git@github.com:o/demo.git@{COMMIT}")).unwrap()
    }

    fn seen() -> Seen {
        Seen {
            config: None,
            files: [false; 3],
            gitignore: None,
            checkout_at: None,
        }
    }

    #[test]
    fn a_demo_splits_at_its_last_at() {
        let demo = demo();
        assert_eq!(
            (demo.url(), demo.commit(), demo.checkout().as_str()),
            (
                "git@github.com:o/demo.git",
                COMMIT,
                ".work/demo/0123456789abcdef0123456789abcdef01234567"
            )
        );
    }

    #[test]
    fn a_short_or_missing_commit_is_refused() {
        for spec in ["https://h/demo", "https://h/demo@0123abc", "@@"] {
            let fault = Demo::parse(spec).unwrap_err();
            assert_eq!(fault.code, Refusal::DemoSpec, "{spec}");
        }
    }

    #[test]
    fn the_config_reads_back_as_the_demo_it_pins() {
        assert_eq!(
            Config::read(&demo().config()),
            Ok(Config {
                demo: demo(),
                catalog: None,
                surface: Sources::default(),
                inert: Vec::new(),
            })
        );
    }

    #[test]
    fn a_config_with_another_key_is_refused_naming_its_line() {
        let text = format!("{}name = \"x\"\n", demo().config());
        let fault = Config::read(&text).unwrap_err();
        assert_eq!(fault.code, Refusal::BadConfig);
        assert!(fault.message.contains("line 5"), "{}", fault.message);
    }

    #[test]
    fn a_config_reads_the_catalog_version_the_product_answered() {
        let text = format!("{}\n[catalog]\nversion = 1\n", demo().config());
        assert_eq!(Config::read(&text).map(|c| c.catalog), Ok(Some(1)));
        let text = format!("{}[catalog]\nversion = \"1\"\n", demo().config());
        let fault = Config::read(&text).unwrap_err();
        assert!(fault.message.contains("whole number"), "{}", fault.message);
    }

    #[test]
    fn a_config_reads_the_commands_of_the_surface() {
        let text = format!(
            "{}[surface]\nserver = \"server/x help openapi\"\napp = \"agent-xcode inventory\"\n",
            demo().config()
        );
        let surface = Config::read(&text).unwrap().surface;
        assert_eq!(
            (surface.server.as_deref(), surface.app.as_deref()),
            (Some("server/x help openapi"), Some("agent-xcode inventory"))
        );
    }

    #[test]
    fn a_config_reads_the_inert_globs_and_refuses_one_that_does_not_parse() {
        let text = format!(
            "{}[coverage]\ninert = [\"docs/**\", \"*.md\"]\n",
            demo().config()
        );
        assert_eq!(
            Config::read(&text).map(|c| c.inert),
            Ok(vec![String::from("docs/**"), String::from("*.md")])
        );
        for (value, says) in [
            ("\"docs/**\"", "list"),
            ("[docs]", "list"),
            ("[\"a[\"]", "does not parse"),
        ] {
            let text = format!("{}[coverage]\ninert = {value}\n", demo().config());
            let fault = Config::read(&text).unwrap_err();
            assert_eq!(fault.code, Refusal::BadConfig, "{value}");
            assert!(fault.message.contains(says), "{value}: {}", fault.message);
        }
    }

    #[test]
    fn a_config_with_a_second_inert_list_is_refused_naming_its_line() {
        let text = format!(
            "{}[coverage]\ninert = [\"docs/**\"]\ninert = [\"*.md\"]\n",
            demo().config()
        );
        let fault = Config::read(&text).unwrap_err();
        assert_eq!(fault.code, Refusal::BadConfig);
        assert!(fault.message.contains("line 7"), "{}", fault.message);
    }

    #[test]
    fn a_config_with_a_second_commit_is_refused_naming_its_line() {
        let text = format!("{}commit = \"{}\"\n", demo().config(), "f".repeat(40));
        let fault = Config::read(&text).unwrap_err();
        assert_eq!(fault.code, Refusal::BadConfig);
        assert!(fault.message.contains("line 5"), "{}", fault.message);
    }

    #[test]
    fn an_empty_or_unplain_url_is_refused_beside_a_full_commit() {
        for url in [
            "",
            "https://h/a demo",
            "https://h/\"demo",
            "https://h/\\demo",
        ] {
            let fault = Demo::parse(&format!("{url}@{COMMIT}")).unwrap_err();
            assert_eq!(fault.code, Refusal::DemoSpec, "{url}");
        }
    }

    #[test]
    fn a_plan_that_only_fetches_or_only_writes_changes() {
        let write = Write {
            path: CONFIG,
            text: String::new(),
        };
        let fetch_only = Plan {
            writes: Vec::new(),
            fetch: true,
        };
        let write_only = Plan {
            writes: vec![write],
            fetch: false,
        };
        assert_eq!((fetch_only.changes(), write_only.changes()), (true, true));
    }

    #[test]
    fn an_empty_product_gets_every_file_and_the_demo() {
        let plan = plan(&demo(), &seen()).unwrap();
        let paths: Vec<_> = plan.writes.iter().map(|w| w.path).collect();
        assert_eq!(
            paths,
            [
                "graduate/graduate.toml",
                "graduate/inventory/demo.yaml",
                "graduate/parity.yaml",
                "graduate/ignore.yaml",
                ".gitignore"
            ]
        );
        assert!(plan.fetch);
    }

    #[test]
    fn a_product_initialised_already_changes_nothing() {
        let seen = Seen {
            config: Some(demo().config()),
            files: [true; 3],
            gitignore: Some(String::from("target/\n/.work\n")),
            checkout_at: Some(COMMIT.to_owned()),
        };
        let plan = plan(&demo(), &seen).unwrap();
        assert!(!plan.changes(), "{plan:?}");
    }

    #[test]
    fn another_pin_is_refused_not_rewritten() {
        let other = Demo::parse(&format!("https://h/other@{COMMIT}")).unwrap();
        let seen = Seen {
            config: Some(other.config()),
            ..seen()
        };
        let fault = plan(&demo(), &seen).unwrap_err();
        assert_eq!(fault.code, Refusal::PinnedElsewhere);
    }

    #[test]
    fn no_demo_takes_the_pin_or_is_refused_without_one() {
        assert_eq!(pinned(Some(&demo().config())), Ok(demo()));
        let fault = pinned(None).unwrap_err();
        assert_eq!(fault.code, Refusal::NotInitialised);
        assert!(
            fault.fix.contains("--demo <git-url>@<commit>"),
            "{}",
            fault.fix
        );
    }

    #[test]
    fn fetch_only_writes_nothing_and_fetches_where_the_checkout_is_elsewhere() {
        let at = |checkout_at| fetch_only(&demo(), checkout_at);
        assert_eq!(
            (at(None), at(Some(COMMIT)).changes(), at(Some("x")).fetch),
            (
                Plan {
                    writes: Vec::new(),
                    fetch: true
                },
                false,
                true
            )
        );
    }

    #[test]
    fn gitignore_gains_its_line_after_a_newline() {
        assert_eq!(
            gitignore(Some("target/")),
            Some(String::from("target/\n.work/\n"))
        );
        assert_eq!(gitignore(None), Some(String::from(".work/\n")));
    }
}
