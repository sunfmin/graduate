//! What `graduate inventory check` decides: the inventory and the ignore
//! list as they read, and what is wrong with them against the demo's files
//! at its commit. The effect crate reads the files, lists the demo and
//! counts the lines of what is cited by line; this module only decides.

use std::collections::{BTreeMap, BTreeSet};

use globset::{GlobBuilder, GlobMatcher};
use serde::{Deserialize, Serialize, de::IntoDeserializer};
use yaml_rust2::{Yaml, YamlLoader};

use crate::{
    Answer, Fault, Refusal,
    config::{IGNORE, INVENTORY},
};

/// The directory of the product that holds its trot ledger: a `trot:`
/// evidence names a file under it.
pub const LEDGER: &str = "trot/";

/// What an item is: the part of its id before `/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, agent_help::Help)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A page or view a user sees.
    Screen,
    /// A path a user takes across screens to get something done.
    Flow,
    /// One operation a server answers.
    Endpoint,
    /// A kind of record the side stores.
    Data,
    /// A decision the side makes for the user (a limit, a default, a calculation).
    Rule,
    /// Another system the side calls or is called by.
    Integration,
    /// A setting the side is run with.
    Config,
}

impl Kind {
    /// The kind of an item named `<kind>/<name>`, where it is one.
    pub fn of(id: &str) -> Option<Kind> {
        let (kind, name) = id.split_once('/')?;
        if name.is_empty() {
            return None;
        }
        let kind: Result<Kind, serde::de::value::Error> =
            Kind::deserialize(kind.into_deserializer());
        kind.ok()
    }
}

/// What `graduate inventory check` finds wanting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, agent_help::Help)]
#[serde(rename_all = "snake_case")]
pub enum Flaw {
    /// Two items have one id.
    DuplicateId,
    /// An id is not `<kind>/<name>` with one of the kinds.
    UnknownKind,
    /// An item cites no evidence.
    NoEvidence,
    /// A cited file is not in the demo at its commit.
    NoFile,
    /// Cited lines are not within the file, or do not read as `<line>` or `<from>-<to>`.
    BadLine,
    /// A `trot:` evidence names no file of the product's trot ledger.
    NoTrot,
    /// A file of the demo is neither cited nor ignored.
    Uncovered,
    /// An ignore glob does not parse.
    BadGlob,
    /// An ignore glob matches no file of the demo.
    EmptyGlob,
    /// An ignore glob says no why.
    NoWhy,
}

/// One thing `check` found: its code, the item or file it is about, what
/// is wrong, and its fix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub code: Flaw,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub message: String,
    pub fix: String,
}

/// One citation of an item's evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// A file of the demo, whole.
    File(String),
    /// Lines of a file of the demo.
    Lines { path: String, span: Span },
    /// A file of the demo cited by lines that do not read: `spec` as given.
    BadLines { path: String, spec: String },
    /// A file of the product's trot ledger, its path from the product's top.
    Trot(String),
}

impl Evidence {
    /// Reads `<file>`, `<file>:<line>` or `<file>:<from>-<to>`. A suffix of
    /// digits and `-` after the last `:` is lines; any other text is a file.
    pub fn parse(text: &str) -> Evidence {
        if let Some((path, spec)) = text.rsplit_once(':')
            && !spec.is_empty()
            && spec.bytes().all(|b| b.is_ascii_digit() || b == b'-')
        {
            return match lines(spec) {
                Some(span) => Evidence::Lines {
                    path: path.to_owned(),
                    span,
                },
                None => Evidence::BadLines {
                    path: path.to_owned(),
                    spec: spec.to_owned(),
                },
            };
        }
        Evidence::File(text.to_owned())
    }

    /// The demo file it cites, where it cites one.
    fn demo_file(&self) -> Option<&str> {
        match self {
            Evidence::File(path)
            | Evidence::Lines { path, .. }
            | Evidence::BadLines { path, .. } => Some(path),
            Evidence::Trot(_) => None,
        }
    }
}

/// `<line>` or `<from>-<to>`, where it names lines.
fn lines(spec: &str) -> Option<Span> {
    match spec.split_once('-') {
        Some((from, to)) => Span::new(from.parse().ok()?, to.parse().ok()?),
        None => {
            let line = spec.parse().ok()?;
            Span::new(line, line)
        }
    }
}

/// Cited lines: `from` to `to`, counted from 1, `from` no more than `to`.
/// Only `new` makes one, so a line 0 or a range backwards is never cited.
#[flux_rs::refined_by(from: int, to: int)]
#[flux_rs::invariant(1 <= from && from <= to)]
#[derive(Debug, PartialEq, Eq)]
pub struct Span {
    #[field(usize[from])]
    from: usize,
    #[field(usize[to])]
    to: usize,
}

impl Span {
    /// Lines `from` to `to`, where they are lines.
    pub fn new(from: usize, to: usize) -> Option<Span> {
        if from == 0 || from > to {
            return None;
        }
        Some(Span { from, to })
    }

    /// Whether the span ends within a file of `last` lines.
    #[flux_rs::sig(fn(&Span[@from, @to], last: usize) -> bool[to <= last])]
    pub fn within(&self, last: usize) -> bool {
        self.to <= last
    }
}

impl Clone for Span {
    // Written out: Flux cannot check a derive on a struct with an invariant.
    fn clone(&self) -> Span {
        Span {
            from: self.from,
            to: self.to,
        }
    }
}

impl std::fmt::Display for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}", self.from, self.to)
    }
}

/// One item of the inventory, as it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub evidence: Vec<Evidence>,
}

/// The inventory, `graduate/inventory/demo.yaml`, as it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inventory {
    pub items: Vec<Item>,
}

impl Inventory {
    /// Reads the inventory's text: a mapping whose `items` is a list, each
    /// item a mapping with an `id` and a list of `evidence`, each a string or
    /// a `trot:` mapping. What does not read so is refused, naming where.
    pub fn read(text: &str) -> Result<Inventory, Fault> {
        let top = document(INVENTORY, text)?;
        let Some(list) = top["items"].as_vec() else {
            return Err(bad_file(INVENTORY, String::from("it has no list `items`")));
        };
        let mut items = Vec::new();
        for (at, node) in list.iter().enumerate() {
            let at = at.saturating_add(1);
            let Some(id) = node["id"].as_str() else {
                return Err(bad_file(
                    INVENTORY,
                    format!("its item {at} has no string `id`"),
                ));
            };
            let evidence = match &node["evidence"] {
                Yaml::BadValue | Yaml::Null => Vec::new(),
                Yaml::Array(cited) => cited
                    .iter()
                    .map(cited_evidence)
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(|| {
                        bad_file(
                            INVENTORY,
                            format!(
                                "the evidence of {id} holds what is neither a string nor `trot: <path>`"
                            ),
                        )
                    })?,
                _ => {
                    return Err(bad_file(
                        INVENTORY,
                        format!("the evidence of {id} is not a list"),
                    ));
                }
            };
            items.push(Item {
                id: id.to_owned(),
                evidence,
            });
        }
        Ok(Inventory { items })
    }

    /// What the effect crate looks at for `check`: the demo files cited by
    /// lines, whose lines it counts, and the `trot:` paths that lie in the
    /// ledger, which it looks for in the product.
    pub fn to_read(&self) -> (BTreeSet<&str>, BTreeSet<&str>) {
        let mut by_line = BTreeSet::new();
        let mut trot = BTreeSet::new();
        for item in &self.items {
            for evidence in &item.evidence {
                match evidence {
                    Evidence::Lines { path, .. } => {
                        by_line.insert(path.as_str());
                    }
                    Evidence::Trot(path) if in_ledger(path) => {
                        trot.insert(path.as_str());
                    }
                    _ => {}
                }
            }
        }
        (by_line, trot)
    }
}

/// One evidence node: a string, or a mapping `trot: <path>` alone.
fn cited_evidence(node: &Yaml) -> Option<Evidence> {
    if let Some(text) = node.as_str() {
        return Some(Evidence::parse(text));
    }
    let hash = node.as_hash()?;
    if hash.len() != 1 {
        return None;
    }
    let path = node["trot"].as_str()?;
    Some(Evidence::Trot(path.to_owned()))
}

/// A path under the ledger that climbs out of no directory.
fn in_ledger(path: &str) -> bool {
    path.starts_with(LEDGER) && !path.split('/').any(|part| part == ".." || part.is_empty())
}

/// One glob of the ignore list, as it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ignored {
    pub glob: String,
    pub why: Option<String>,
}

/// The ignore list, `graduate/ignore.yaml`, as it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoreList {
    pub globs: Vec<Ignored>,
}

impl IgnoreList {
    /// Reads the ignore list's text: a mapping whose `ignore` is a list,
    /// each entry a mapping with a string `glob` and, where it has one, a
    /// string `why`.
    pub fn read(text: &str) -> Result<IgnoreList, Fault> {
        let top = document(IGNORE, text)?;
        let Some(list) = top["ignore"].as_vec() else {
            return Err(bad_file(IGNORE, String::from("it has no list `ignore`")));
        };
        let mut globs = Vec::new();
        for (at, node) in list.iter().enumerate() {
            let Some(glob) = node["glob"].as_str() else {
                return Err(bad_file(
                    IGNORE,
                    format!("its entry {} has no string `glob`", at.saturating_add(1)),
                ));
            };
            let why = node["why"]
                .as_str()
                .map(str::trim)
                .filter(|why| !why.is_empty())
                .map(str::to_owned);
            globs.push(Ignored {
                glob: glob.to_owned(),
                why,
            });
        }
        Ok(IgnoreList { globs })
    }
}

/// The first YAML document of `text`, refused where it does not parse.
fn document(file: &str, text: &str) -> Result<Yaml, Fault> {
    let documents = YamlLoader::load_from_str(text).map_err(|e| bad_file(file, e.to_string()))?;
    match documents.into_iter().next() {
        Some(top) => Ok(top),
        None => Err(bad_file(file, String::from("it is empty"))),
    }
}

/// The refusal of a file that does not read as its format.
fn bad_file(file: &str, why: String) -> Fault {
    Fault {
        code: Refusal::BadFile,
        message: format!("{file} does not read: {why}"),
        fix: format!("write {file} as `graduate help formats` shows it"),
    }
}

/// What the effect crate read of the demo and the product for `check`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Seen {
    /// Every file of the demo at its commit, as `git ls-tree -r` lists it.
    pub files: Vec<String>,
    /// The number of lines of each file of the demo cited by lines.
    pub lines: BTreeMap<String, usize>,
    /// The ledger files cited by `trot:` that the product has.
    pub trot: BTreeSet<String>,
}

/// The number of lines of a file's bytes: its newlines, and one more where
/// the last line has none.
pub fn line_count(bytes: &[u8]) -> usize {
    let newlines = bytes.iter().filter(|b| **b == b'\n').count();
    match bytes.last() {
        Some(b'\n') | None => newlines,
        Some(_) => newlines.saturating_add(1),
    }
}

/// Checks the inventory and the ignore list against what was seen: every
/// finding, and how many of the demo's files are covered (cited), ignored
/// (not cited, but matched by a glob) and uncovered (neither).
pub fn check(inventory: &Inventory, ignore: &IgnoreList, seen: &Seen) -> Answer {
    let files: BTreeSet<&str> = seen.files.iter().map(String::as_str).collect();
    let mut findings = Vec::new();
    let mut ids = BTreeSet::new();
    let mut cited = BTreeSet::new();
    for item in &inventory.items {
        check_item(item, &files, seen, &mut ids, &mut cited, &mut findings);
    }
    let mut globs = Vec::new();
    for ignored in &ignore.globs {
        if ignored.why.is_none() {
            findings.push(on_glob(
                Flaw::NoWhy,
                ignored,
                "says no why",
                "say under `why:` why no item cites the files it matches",
            ));
        }
        match matcher(&ignored.glob) {
            Ok(matcher) => globs.push((ignored, matcher, false)),
            Err(why) => findings.push(on_glob(
                Flaw::BadGlob,
                ignored,
                &format!("does not parse: {why}"),
                "write it with `*` within a directory and `**` across them",
            )),
        }
    }
    let mut covered = 0usize;
    let mut ignored = 0usize;
    let mut uncovered = Vec::new();
    for file in &seen.files {
        let mut matched = false;
        for (_, matcher, hit) in globs.iter_mut() {
            if matcher.is_match(file) {
                *hit = true;
                matched = true;
            }
        }
        if cited.contains(file.as_str()) {
            covered = covered.saturating_add(1);
        } else if matched {
            ignored = ignored.saturating_add(1);
        } else {
            uncovered.push(file);
        }
    }
    for (glob, _, hit) in &globs {
        if !hit {
            findings.push(on_glob(
                Flaw::EmptyGlob,
                glob,
                "matches no file of the demo",
                "delete it, or correct it to match the files it was meant for",
            ));
        }
    }
    for file in &uncovered {
        findings.push(Found {
            code: Flaw::Uncovered,
            item: None,
            file: Some((*file).to_owned()),
            message: format!("{file} is neither cited nor ignored"),
            fix: format!(
                "cite it, or lines of it, in some item's evidence in {INVENTORY}, or ignore it with why in {IGNORE}"
            ),
        });
    }
    Answer::Inventory {
        findings,
        covered,
        ignored,
        uncovered: uncovered.len(),
    }
}

/// The findings of one item: its id, against those before it, and each
/// evidence; each demo file it cites that the demo has goes in `cited`.
fn check_item<'a>(
    item: &'a Item,
    files: &BTreeSet<&str>,
    seen: &Seen,
    ids: &mut BTreeSet<&'a str>,
    cited: &mut BTreeSet<&'a str>,
    findings: &mut Vec<Found>,
) {
    let id = item.id.as_str();
    if !ids.insert(id) {
        findings.push(on_item(
            Flaw::DuplicateId,
            id,
            None,
            format!("{id} is the id of an item before it"),
            "give each item its own id: merge the two, or rename one",
        ));
    }
    if Kind::of(id).is_none() {
        findings.push(on_item(
            Flaw::UnknownKind,
            id,
            None,
            format!("{id} is not `<kind>/<name>` with a kind graduate knows"),
            "name it `<kind>/<name>`, its kind one `graduate help model` lists",
        ));
    }
    if item.evidence.is_empty() {
        findings.push(on_item(
            Flaw::NoEvidence,
            id,
            None,
            format!("{id} cites no evidence"),
            "cite the files of the demo, or lines of them, that show it, under `evidence:`",
        ));
    }
    for evidence in &item.evidence {
        if let Some(path) = evidence.demo_file()
            && files.contains(path)
        {
            cited.insert(path);
        }
        if let Some(found) = check_evidence(id, evidence, files, seen) {
            findings.push(found);
        }
    }
}

/// What is wrong with one evidence of the item `id`, where anything is.
fn check_evidence(
    id: &str,
    evidence: &Evidence,
    files: &BTreeSet<&str>,
    seen: &Seen,
) -> Option<Found> {
    if let Evidence::Trot(path) = evidence {
        if seen.trot.contains(path) {
            return None;
        }
        return Some(on_item(
            Flaw::NoTrot,
            id,
            Some(path),
            format!("{id} cites trot: {path}, no file of the product's trot ledger"),
            "cite a file the product has under trot/, its path from the product's top",
        ));
    }
    let path = evidence.demo_file()?;
    if !files.contains(path) {
        return Some(on_item(
            Flaw::NoFile,
            id,
            Some(path),
            format!("{id} cites {path}, which the demo does not have at its commit"),
            "cite a file the demo has: `git ls-tree -r --name-only HEAD` in its checkout lists them",
        ));
    }
    let message = match evidence {
        Evidence::Lines { span, .. } => {
            let last = seen.lines.get(path).copied().unwrap_or(0);
            if span.within(last) {
                return None;
            }
            format!("{id} cites {path}:{span}, but the file has {last} lines")
        }
        Evidence::BadLines { spec, .. } => {
            format!("{id} cites {path}:{spec}, which names no lines: from 0, or past to")
        }
        _ => return None,
    };
    Some(on_item(
        Flaw::BadLine,
        id,
        Some(path),
        message,
        "cite lines from 1 to the file's last, as `<file>:<line>` or `<file>:<from>-<to>`, from no more than to",
    ))
}

/// A glob as a matcher: `*` within a directory, `**` across them.
pub(crate) fn matcher(glob: &str) -> Result<GlobMatcher, String> {
    match GlobBuilder::new(glob).literal_separator(true).build() {
        Ok(glob) => Ok(glob.compile_matcher()),
        Err(error) => Err(error.kind().to_string()),
    }
}

/// A finding about an item, and the file it names where it names one.
fn on_item(code: Flaw, id: &str, file: Option<&str>, message: String, fix: &str) -> Found {
    Found {
        code,
        item: Some(id.to_owned()),
        file: file.map(str::to_owned),
        message,
        fix: fix.to_owned(),
    }
}

/// A finding about a glob of the ignore list.
fn on_glob(code: Flaw, glob: &Ignored, why: &str, fix: &str) -> Found {
    Found {
        code,
        item: None,
        file: None,
        message: format!("{IGNORE}: the glob `{}` {why}", glob.glob),
        fix: fix.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The demo every fixture is checked against: three files, `a.swift`
    /// of 10 lines, and one ledger file in the product.
    fn seen() -> Seen {
        Seen {
            files: ["a.swift", "b/c.swift", "docs/x.md"]
                .map(String::from)
                .to_vec(),
            lines: BTreeMap::from([(String::from("a.swift"), 10)]),
            trot: BTreeSet::from([String::from("trot/flows/plan/flow.js")]),
        }
    }

    /// Checks the inventory `items` and the ignore list `ignore`, each the
    /// YAML under its key: the findings' codes, and the three counts.
    fn check_yaml(items: &str, ignore: &str) -> (Vec<(Flaw, Option<String>)>, [usize; 3]) {
        let inventory = Inventory::read(&format!("items:\n{items}")).unwrap();
        let ignore = IgnoreList::read(&format!("ignore:\n{ignore}")).unwrap();
        let mut seen = seen();
        seen.lines = BTreeMap::new();
        for path in inventory.to_read().0 {
            if let Some(lines) = self::seen().lines.get(path) {
                seen.lines.insert(path.to_owned(), *lines);
            }
        }
        let Answer::Inventory {
            findings,
            covered,
            ignored,
            uncovered,
        } = check(&inventory, &ignore, &seen)
        else {
            panic!("check answers an inventory");
        };
        let codes = findings
            .into_iter()
            .map(|f| (f.code, f.item.or(f.file)))
            .collect();
        (codes, [covered, ignored, uncovered])
    }

    /// An ignore list that covers what the fixtures do not cite.
    const REST: &str = "  - glob: b/**\n    why: b is old\n  - glob: docs/*.md\n    why: notes\n";

    #[test]
    fn a_whole_inventory_finds_nothing_and_counts_each_file() {
        let items = "  - id: screen/plan\n    what: The plan.\n    evidence:\n      - a.swift:3-10\n      - trot: trot/flows/plan/flow.js\n";
        assert_eq!(check_yaml(items, REST), (vec![], [1, 2, 0]));
    }

    #[test]
    fn lines_past_the_last_are_a_bad_line() {
        let items = "  - id: screen/plan\n    evidence: [a.swift:9-11]\n";
        assert_eq!(
            check_yaml(items, REST),
            (
                vec![(Flaw::BadLine, Some(String::from("screen/plan")))],
                [1, 2, 0]
            )
        );
    }

    #[test]
    fn a_line_0_or_a_range_backwards_is_a_bad_line() {
        for cite in ["a.swift:0", "a.swift:5-3", "a.swift:-"] {
            let items = format!("  - id: screen/plan\n    evidence: [\"{cite}\"]\n");
            let (found, _) = check_yaml(&items, REST);
            assert_eq!(
                found,
                [(Flaw::BadLine, Some(String::from("screen/plan")))],
                "{cite}"
            );
        }
    }

    #[test]
    fn a_file_the_demo_lacks_is_no_file() {
        let items = "  - id: screen/plan\n    evidence: [a.swift, gone.swift:1]\n";
        assert_eq!(
            check_yaml(items, REST).0,
            [(Flaw::NoFile, Some(String::from("screen/plan")))]
        );
    }

    #[test]
    fn a_trot_file_the_ledger_lacks_is_no_trot() {
        for path in [
            "trot/flows/gone/flow.js",
            "apps/trot/x.js",
            "trot/../a.swift",
        ] {
            let items = format!(
                "  - id: flow/plan\n    evidence:\n      - a.swift\n      - trot: {path}\n"
            );
            assert_eq!(
                check_yaml(&items, REST).0,
                [(Flaw::NoTrot, Some(String::from("flow/plan")))],
                "{path}"
            );
        }
    }

    #[test]
    fn only_trot_paths_inside_the_ledger_are_read() {
        let mut items = String::from("items:\n  - id: flow/plan\n    evidence:\n");
        for path in [
            "trot/flows/plan/flow.js",
            "trot/../a.swift",
            "trot//x.js",
            "apps/trot/x.js",
        ] {
            items.push_str(&format!("      - trot: {path}\n"));
        }
        let inventory = Inventory::read(&items).unwrap();
        assert_eq!(
            inventory.to_read().1.into_iter().collect::<Vec<_>>(),
            ["trot/flows/plan/flow.js"]
        );
    }

    #[test]
    fn a_second_item_of_one_id_is_a_duplicate_id() {
        let items = "  - id: rule/servings\n    evidence: [a.swift]\n  - id: rule/servings\n    evidence: [a.swift:1]\n";
        assert_eq!(
            check_yaml(items, REST).0,
            [(Flaw::DuplicateId, Some(String::from("rule/servings")))]
        );
    }

    #[test]
    fn an_id_of_no_known_kind_is_an_unknown_kind() {
        for id in ["widget/plan", "plan", "screen/", "Screen/plan"] {
            let items = format!("  - id: \"{id}\"\n    evidence: [a.swift]\n");
            assert_eq!(
                check_yaml(&items, REST).0,
                [(Flaw::UnknownKind, Some(id.to_owned()))],
                "{id}"
            );
        }
    }

    #[test]
    fn an_item_with_no_evidence_is_no_evidence() {
        for evidence in ["", "    evidence: []\n"] {
            let items = format!(
                "  - id: config/region\n{evidence}  - id: screen/plan\n    evidence: [a.swift]\n"
            );
            assert_eq!(
                check_yaml(&items, REST).0,
                [(Flaw::NoEvidence, Some(String::from("config/region")))],
            );
        }
    }

    #[test]
    fn a_file_neither_cited_nor_ignored_is_uncovered() {
        let items = "  - id: screen/plan\n    evidence: [a.swift]\n";
        let ignore = "  - glob: b/**\n    why: b is old\n";
        assert_eq!(
            check_yaml(items, ignore),
            (
                vec![(Flaw::Uncovered, Some(String::from("docs/x.md")))],
                [1, 1, 1]
            )
        );
    }

    #[test]
    fn a_glob_that_matches_nothing_is_an_empty_glob() {
        // `*` stays within a directory, so `*.swift` misses b/c.swift.
        let ignore = format!("{REST}  - glob: \"*.kt\"\n    why: android\n");
        let items = "  - id: screen/plan\n    evidence: [a.swift]\n";
        assert_eq!(
            check_yaml(items, &ignore),
            (vec![(Flaw::EmptyGlob, None)], [1, 2, 0])
        );
    }

    #[test]
    fn a_star_stays_within_a_directory() {
        let ignore =
            "  - glob: \"*.swift\"\n    why: all swift\n  - glob: docs/*\n    why: notes\n";
        let (found, counts) = check_yaml("  []\n", ignore);
        assert_eq!(
            (found, counts),
            (
                vec![(Flaw::Uncovered, Some(String::from("b/c.swift")))],
                [0, 2, 1]
            )
        );
    }

    #[test]
    fn a_glob_with_no_why_is_no_why() {
        for why in ["", "    why: \"  \"\n"] {
            let ignore = format!("  - glob: b/**\n{why}  - glob: docs/*.md\n    why: notes\n");
            let items = "  - id: screen/plan\n    evidence: [a.swift]\n";
            assert_eq!(check_yaml(items, &ignore).0, [(Flaw::NoWhy, None)]);
        }
    }

    #[test]
    fn a_glob_that_does_not_parse_is_a_bad_glob() {
        let ignore = format!("{REST}  - glob: \"a[\"\n    why: broken\n");
        let items = "  - id: screen/plan\n    evidence: [a.swift]\n";
        assert_eq!(check_yaml(items, &ignore).0, [(Flaw::BadGlob, None)]);
    }

    #[test]
    fn an_inventory_that_does_not_read_is_refused_naming_where() {
        for (text, says) in [
            ("items: [", "demo.yaml does not read"),
            ("item: []", "no list `items`"),
            ("items:\n  - what: x\n", "item 1 has no string `id`"),
            (
                "items:\n  - id: screen/a\n    evidence: a.swift\n",
                "evidence of screen/a is not a list",
            ),
            (
                "items:\n  - id: screen/a\n    evidence: [{x: 1}]\n",
                "neither a string",
            ),
        ] {
            let fault = Inventory::read(text).unwrap_err();
            assert_eq!(fault.code, Refusal::BadFile, "{text}");
            assert!(fault.message.contains(says), "{}", fault.message);
        }
        let fault = IgnoreList::read("ignore:\n  - why: x\n").unwrap_err();
        assert!(
            fault.message.contains("entry 1 has no string `glob`"),
            "{}",
            fault.message
        );
    }

    #[test]
    fn evidence_reads_a_file_a_line_or_a_range() {
        let lines = |path: &str, from, to| Evidence::Lines {
            path: path.to_owned(),
            span: Span::new(from, to).unwrap(),
        };
        assert_eq!(Evidence::parse("a.swift:7"), lines("a.swift", 7, 7));
        assert_eq!(Evidence::parse("a:b.swift:2-9"), lines("a:b.swift", 2, 9));
        assert_eq!(
            Evidence::parse("a.swift"),
            Evidence::File(String::from("a.swift"))
        );
        assert_eq!(Evidence::parse("a:b"), Evidence::File(String::from("a:b")));
    }

    #[test]
    fn lines_count_the_last_line_without_its_newline() {
        assert_eq!(
            [b"".as_slice(), b"a", b"a\n", b"a\nb", b"\n\n"].map(line_count),
            [0, 1, 1, 2, 2]
        );
    }

    #[test]
    fn a_kind_is_the_part_of_the_id_before_its_slash() {
        assert_eq!(Kind::of("integration/push"), Some(Kind::Integration));
        assert_eq!(Kind::of("data/a/b"), Some(Kind::Data));
    }

    #[test]
    fn findings_with_findings_exit_1_and_without_exit_0() {
        let answer = |findings| Answer::Inventory {
            findings,
            covered: 0,
            ignored: 0,
            uncovered: 0,
        };
        let found = Found {
            code: Flaw::Uncovered,
            item: None,
            file: Some(String::from("a")),
            message: String::new(),
            fix: String::new(),
        };
        assert_eq!(
            (
                answer(vec![]).exit_code().get(),
                answer(vec![found]).exit_code().get()
            ),
            (0, 1)
        );
    }
}
