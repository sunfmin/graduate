//! What `graduate report` decides: the one page of a product's account, its
//! numbers each the answer of `inventory check`, `parity` or `coverage`, or
//! the inventory's items counted by kind. The effect crate runs the three and
//! writes the page; this module only decides.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    Answer, catalog,
    config::Demo,
    coverage,
    inventory::{self, Inventory},
    parity::{self, Sides},
};

/// Where the page is written when `--out` is not given, under `--dir`:
/// beside the demo's checkout, which git ignores.
pub const OUT: &str = ".work/report.html";

/// What the three checks answered of a product, and the files they read:
/// what `report` and `next` both derive from.
pub struct Account {
    pub demo: Demo,
    pub inventory: Inventory,
    /// The `[catalog] version` the product answered.
    pub version: Option<u32>,
    /// `inventory check`'s answer.
    pub files: Answer,
    /// `parity`'s answer.
    pub places: Answer,
    /// `coverage`'s answer.
    pub coverage: Answer,
}

impl Account {
    /// `inventory check`'s findings.
    pub fn file_findings(&self) -> &[inventory::Found] {
        match &self.files {
            Answer::Inventory { findings, .. } => findings,
            _ => &[],
        }
    }

    /// `parity`'s findings.
    pub fn gaps(&self) -> &[parity::Found] {
        match &self.places {
            Answer::Parity { findings, .. } => findings,
            _ => &[],
        }
    }

    /// `coverage`'s items.
    pub fn covered(&self) -> &[coverage::Covered] {
        match &self.coverage {
            Answer::Coverage { items, .. } => items,
            _ => &[],
        }
    }
}

/// The demo's files, as `inventory check` counts them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Files {
    pub covered: usize,
    pub ignored: usize,
    pub uncovered: usize,
}

/// How many findings each check answered.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Findings {
    pub inventory: usize,
    pub parity: usize,
}

/// How many demo flows and screens `coverage` finds verified and declared.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verified {
    pub verified: usize,
    pub declared: usize,
}

/// The report's numbers: what `graduate report` answers, and its page shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub commit: String,
    pub files: Files,
    pub kinds: BTreeMap<String, usize>,
    pub places: Sides,
    pub catalog_version: u32,
    pub findings: Findings,
    pub coverage: Verified,
}

/// The report of `account`.
pub fn report(account: &Account) -> Report {
    let mut report = Report {
        catalog_version: account.version.unwrap_or(0),
        ..Report::default()
    };
    if let Answer::Inventory {
        covered,
        ignored,
        uncovered,
        findings,
    } = &account.files
    {
        report.files = Files {
            covered: *covered,
            ignored: *ignored,
            uncovered: *uncovered,
        };
        report.findings.inventory = findings.len();
    }
    if let Answer::Parity {
        findings, places, ..
    } = &account.places
    {
        report.findings.parity = findings.len();
        report.places = places.clone();
    }
    if let Answer::Coverage {
        commit,
        verified,
        declared,
        ..
    } = &account.coverage
    {
        report.commit = commit.clone();
        report.coverage = Verified {
            verified: *verified,
            declared: *declared,
        };
    }
    for item in &account.inventory.items {
        let n = report.kinds.entry(kind(&item.id).to_owned()).or_insert(0);
        *n = n.saturating_add(1);
    }
    report
}

/// The part of an id before `/`: an item's kind, a catalog entry's domain.
pub fn kind(id: &str) -> &str {
    id.split_once('/').map_or(id, |(kind, _)| kind)
}

/// The page of `report`, with the declared items of `account`.
pub fn html(report: &Report, account: &Account) -> String {
    let files = &report.files;
    let mut page = String::from(HEAD);
    page.push_str(&format!(
        "<h1>graduate report</h1>\n<p class=\"pin\">demo <code>{}</code> at <code>{}</code>; product at <code>{}</code></p>\n",
        escape(account.demo.url()),
        escape(account.demo.commit()),
        escape(&report.commit)
    ));
    page.push_str("<h2>Demo files</h2>\n");
    page.push_str(&bar(&[
        ("covered", files.covered),
        ("ignored", files.ignored),
        ("uncovered", files.uncovered),
    ]));
    page.push_str("<h2>Inventory, by kind</h2>\n<table><tr><th>kind</th><th>items</th></tr>\n");
    for (kind, n) in &report.kinds {
        page.push_str(&format!("<tr><td>{}</td><td>{n}</td></tr>\n", escape(kind)));
    }
    page.push_str("</table>\n<h2>Places in the parity map</h2>\n<table><tr><th>side</th><th>to</th><th>dropped</th><th>added</th><th>later</th><th>none</th><th>items</th></tr>\n");
    let sides = &report.places;
    for (side, p) in [
        ("demo", sides.demo),
        ("product", sides.product),
        ("catalog", sides.catalog),
    ] {
        page.push_str(&format!(
            "<tr><td>{side}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
            p.to, p.dropped, p.added, p.later, p.none, p.items()
        ));
    }
    page.push_str("</table>\n");
    let catalog = sides.catalog;
    page.push_str(&format!(
        "<h2>Catalog</h2>\n<p>{} of {} entries answered, at catalog version {} of {}.</p>\n",
        catalog.items().saturating_sub(catalog.none),
        catalog.items(),
        report.catalog_version,
        catalog::VERSION
    ));
    page.push_str(&bar(&[
        ("answered", catalog.items().saturating_sub(catalog.none)),
        ("unanswered", catalog.none),
    ]));
    page.push_str("<h2>Verified / declared</h2>\n");
    page.push_str(&bar(&[
        ("verified", report.coverage.verified),
        ("declared", report.coverage.declared),
    ]));
    let declared: Vec<_> = account
        .covered()
        .iter()
        .filter(|c| c.state == coverage::State::Declared)
        .collect();
    if !declared.is_empty() {
        page.push_str("<ul>\n");
        for c in declared {
            let lacks: Vec<_> = c.lacks.iter().map(|l| escape(&l.message)).collect();
            page.push_str(&format!(
                "<li><code>{}</code>: {}</li>\n",
                escape(&c.item),
                lacks.join("; ")
            ));
        }
        page.push_str("</ul>\n");
    }
    page.push_str(&format!(
        "<h2>Gaps</h2>\n<p><code>graduate inventory check</code> finds {}, <code>graduate parity</code> {}; <code>graduate next --all</code> answers each as a task.</p>\n</body>\n</html>\n",
        report.findings.inventory, report.findings.parity
    ));
    page
}

/// A bar of `parts`, each as wide as its count, with its legend.
fn bar(parts: &[(&str, usize)]) -> String {
    let mut bar = String::from("<div class=\"bar\">");
    let mut legend = String::from("<p class=\"legend\">");
    for (name, n) in parts {
        bar.push_str(&format!(
            "<span class=\"{name}\" style=\"flex-grow: {n}\"></span>"
        ));
        legend.push_str(&format!("<span class=\"{name}\">{name} {n}</span> "));
    }
    bar.push_str("</div>\n");
    legend.push_str("</p>\n");
    bar.push_str(&legend);
    bar
}

/// `text` with HTML's special characters escaped.
fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            _ => escaped.push(c),
        }
    }
    escaped
}

/// The page's head and style: one file, nothing fetched.
const HEAD: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>graduate report</title>
<style>
:root { --fg: #1d1d1f; --bg: #fff; --muted: #6e6e73; --good: #2f8f4e; --mid: #8e8e93; --bad: #c4452c; --line: #d2d2d7; }
@media (prefers-color-scheme: dark) { :root { --fg: #f5f5f7; --bg: #1c1c1e; --muted: #a1a1a6; --good: #4cc26f; --mid: #636366; --bad: #ff6a4d; --line: #3a3a3c; } }
body { font: 15px/1.5 -apple-system, system-ui, sans-serif; color: var(--fg); background: var(--bg); max-width: 760px; margin: 0 auto; padding: 16px; }
h2 { font-size: 1.1em; margin-top: 1.6em; }
.pin { color: var(--muted); overflow-wrap: anywhere; }
table { border-collapse: collapse; }
th, td { border-bottom: 1px solid var(--line); padding: 2px 12px 2px 0; text-align: left; }
.bar { display: flex; height: 14px; border-radius: 4px; overflow: hidden; background: var(--line); }
.covered, .answered, .verified { background: var(--good); }
.ignored { background: var(--mid); }
.uncovered, .unanswered, .declared { background: var(--bad); }
.legend span { background: none; margin-right: 1em; }
</style>
</head>
<body>
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::Item;

    /// An account of two demo items, and the three checks' answers.
    fn account() -> Account {
        let item = |id: &str| Item {
            id: id.to_owned(),
            evidence: Vec::new(),
        };
        Account {
            demo: Demo::parse("https://h/d@0123456789abcdef0123456789abcdef01234567").unwrap(),
            inventory: Inventory {
                items: vec![item("screen/plan"), item("flow/old")],
            },
            version: Some(1),
            files: Answer::Inventory {
                findings: Vec::new(),
                covered: 3,
                ignored: 2,
                uncovered: 0,
            },
            places: Answer::Parity {
                findings: Vec::new(),
                demo: 2,
                surface: 2,
                catalog: catalog::ENTRIES.len(),
                places: Sides::default(),
            },
            coverage: Answer::Coverage {
                commit: String::from("abc"),
                verified: 1,
                declared: 0,
                items: Vec::new(),
            },
        }
    }

    #[test]
    fn the_report_counts_the_inventory_by_kind_and_takes_the_checks_numbers() {
        let report = report(&account());
        assert_eq!(
            report.kinds,
            BTreeMap::from([(String::from("flow"), 1), (String::from("screen"), 1)])
        );
        assert_eq!(
            (
                report.files.covered,
                report.coverage.verified,
                report.catalog_version
            ),
            (3, 1, 1)
        );
    }

    #[test]
    fn each_bar_draws_its_parts_as_wide_as_their_counts_with_a_legend() {
        let account = account();
        let page = html(&report(&account), &account);
        for shown in [
            "<span class=\"covered\" style=\"flex-grow: 3\"></span>",
            "<span class=\"ignored\">ignored 2</span>",
            "<span class=\"verified\" style=\"flex-grow: 1\"></span>",
        ] {
            assert!(page.contains(shown), "{shown} missing from {page}");
        }
    }

    #[test]
    fn the_page_escapes_what_it_shows() {
        let mut account = account();
        account.demo =
            Demo::parse("https://h/<d>@0123456789abcdef0123456789abcdef01234567").unwrap();
        let page = html(&report(&account), &account);
        assert!(page.contains("https://h/&lt;d&gt;"), "{page}");
        assert!(page.starts_with("<!DOCTYPE html>"));
    }

    #[test]
    fn a_declared_item_shows_its_lacks_escaped() {
        let mut account = account();
        account.coverage = Answer::Coverage {
            commit: String::from("abc"),
            verified: 0,
            declared: 1,
            items: vec![coverage::Covered {
                item: String::from("flow/a&b"),
                state: coverage::State::Declared,
                lacks: vec![coverage::Missing {
                    code: coverage::Lack::Unchecked,
                    name: String::from("flow/a&b"),
                    message: String::from("no \"check\" of <a&b>"),
                    fix: String::new(),
                }],
            }],
        };
        let page = html(&report(&account), &account);
        let shown = "<li><code>flow/a&amp;b</code>: no &quot;check&quot; of &lt;a&amp;b&gt;</li>";
        assert!(page.contains(shown), "{shown} missing from {page}");
    }

    #[test]
    fn a_check_that_refused_counts_nothing_of_its_own() {
        let mut account = account();
        let refused = || Answer::refused(Vec::new());
        (account.files, account.places, account.coverage) = (refused(), refused(), refused());
        assert!(account.file_findings().is_empty());
        assert!(account.gaps().is_empty());
        assert!(account.covered().is_empty());
        let report = report(&account);
        assert_eq!((report.files.covered, report.coverage.verified), (0, 0));
        assert_eq!(report.kinds.values().sum::<usize>(), 2);
    }
}
