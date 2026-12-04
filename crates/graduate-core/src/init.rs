//! What `graduate init` decides: the text of each empty file, and which of
//! them, of `graduate/graduate.toml` and of `.gitignore`'s line a product
//! still lacks. The effect crate reads the product and fetches the demo;
//! this module only decides from what it read.

use crate::{
    Fault, Refusal,
    config::{CONFIG, Config, Demo, IGNORE, INVENTORY, PARITY},
};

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
                        pinned.url(),
                        pinned.commit(),
                        demo.url(),
                        demo.commit()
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
