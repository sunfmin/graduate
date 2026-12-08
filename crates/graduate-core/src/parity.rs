//! What `graduate parity` decides: the parity map as it reads, the surface
//! as the product's own commands answer it, and what is unaccounted for.
//! The effect crate runs those commands, looks for each `adr:` file and asks
//! the tracker the state of each `later:` issue; this module only decides.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use yaml_rust2::{Yaml, YamlLoader};

use crate::{Answer, Fault, Refusal, catalog, config::PARITY};

/// The directory of the product's trot-cli ledger that holds its flows, one
/// directory each: each is the surface item `flow/<directory>`.
pub const FLOWS: &str = "qa/flows";
/// The environment variable that names the tracker in place of factorium.
pub const TRACKER_VAR: &str = "GRADUATE_TRACKER";
/// The tracker asked for each `later:` issue, where `TRACKER_VAR` is unset.
pub const TRACKER: &str = "factorium";
/// The health checks every agent-cli server answers outside its OpenAPI, on
/// purpose: each the name `endpoint/<path>` of a server's surface.
pub const PROBES: [&str; 2] = ["healthz", "readyz"];

/// What `graduate parity` finds unaccounted for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, agent_help::Help)]
#[serde(rename_all = "snake_case")]
pub enum Flaw {
    /// An item, a surface item or a catalog entry has no place in the map, or its `to:` is empty.
    NoPlace,
    /// An entry has more than one of `to:`, `dropped:`, `added:` and `later:`, or a surface item a `to:` names has an entry of its own too.
    TwoPlaces,
    /// A `to:` names nothing of the surface: no endpoint, field, screen, identifier or flow the product has.
    Stale,
    /// An entry is for an item its side lacks: no demo item of the inventory, no surface item, no catalog entry.
    NoItem,
    /// A place its side does not take: `added:` on a demo item or a catalog entry, `to:` or `dropped:` on a surface item.
    WrongSide,
    /// A `dropped:` or `added:` names no decision under `adr:`.
    NoAdr,
    /// An `adr:` names no file of the product.
    NoAdrFile,
    /// A `later:` is not an issue as `<checkout>#<n>`.
    BadLater,
    /// A `later:` issue is closed: the item takes its real place now.
    ClosedLater,
    /// The tracker has no such `later:` issue.
    NoIssue,
    /// A catalog entry is past the `[catalog] version` the product answered.
    Unanswered,
}

/// One thing `check` found: its code, the item it is about, what is
/// wrong, and its fix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub code: Flaw,
    pub item: String,
    pub message: String,
    pub fix: String,
}

/// A side of the map: the key its entries are under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Demo,
    Product,
    Catalog,
}

impl Side {
    /// Its key in the parity map.
    pub fn key(self) -> &'static str {
        match self {
            Side::Demo => "demo",
            Side::Product => "product",
            Side::Catalog => "catalog",
        }
    }
}

/// One entry of the map, as it reads: each place it gives, and its `adr:`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Entry {
    pub to: Option<Vec<String>>,
    pub dropped: bool,
    pub added: bool,
    pub adr: Option<String>,
    pub later: Option<String>,
}

/// The parity map, `graduate/parity.yaml`, as it reads: each side's
/// entries, each id with its entry, in the order written.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Parity {
    pub demo: Vec<(String, Entry)>,
    pub product: Vec<(String, Entry)>,
    pub catalog: Vec<(String, Entry)>,
}

impl Parity {
    /// Reads the map's text: a mapping whose `demo`, `product` and
    /// `catalog`, each where it is, map an id to its entry, a mapping of
    /// `to` (a list of names, or one), `dropped`, `added`, `adr` and
    /// `later`, each a string. What does not read so is refused,
    /// naming where.
    pub fn read(text: &str) -> Result<Parity, Fault> {
        let documents = YamlLoader::load_from_str(text).map_err(|e| bad_map(e.to_string()))?;
        let Some(top) = documents.into_iter().next() else {
            return Err(bad_map(String::from("it is empty")));
        };
        if top.as_hash().is_none() {
            return Err(bad_map(String::from("it is not a mapping")));
        }
        Ok(Parity {
            demo: side(&top, Side::Demo)?,
            product: side(&top, Side::Product)?,
            catalog: side(&top, Side::Catalog)?,
        })
    }

    /// What the effect crate looks at for `check`: each `adr:` path that
    /// lies in the product, which it looks for, and each `later:` issue that
    /// reads, whose state it asks the tracker.
    pub fn to_read(&self) -> (BTreeSet<&str>, BTreeSet<Issue>) {
        let mut adrs = BTreeSet::new();
        let mut issues = BTreeSet::new();
        for (_, (_, entry)) in self.entries() {
            if let Some(adr) = entry.adr.as_deref()
                && in_product(adr)
            {
                adrs.insert(adr);
            }
            if let Some(issue) = entry.later.as_deref().and_then(Issue::parse) {
                issues.insert(issue);
            }
        }
        (adrs, issues)
    }

    /// Every entry of every side, with its side.
    fn entries(&self) -> impl Iterator<Item = (Side, &(String, Entry))> {
        let demo = self.demo.iter().map(|e| (Side::Demo, e));
        let product = self.product.iter().map(|e| (Side::Product, e));
        let catalog = self.catalog.iter().map(|e| (Side::Catalog, e));
        demo.chain(product).chain(catalog)
    }
}

/// The entries of one side of the map, where it has the side.
fn side(top: &Yaml, side: Side) -> Result<Vec<(String, Entry)>, Fault> {
    let key = side.key();
    let hash = match &top[key] {
        Yaml::BadValue | Yaml::Null => return Ok(Vec::new()),
        Yaml::Hash(hash) => hash,
        _ => return Err(bad_map(format!("its `{key}` is not a mapping"))),
    };
    let mut entries = Vec::new();
    for (id, node) in hash {
        let Some(id) = id.as_str() else {
            return Err(bad_map(format!("a key under `{key}` is not a string")));
        };
        entries.push((
            id.to_owned(),
            entry(node).map_err(|why| bad_map(format!("{key}: {id}: {why}")))?,
        ));
    }
    Ok(entries)
}

/// One entry: an empty one where it is null.
fn entry(node: &Yaml) -> Result<Entry, String> {
    let hash = match node {
        Yaml::Null => return Ok(Entry::default()),
        Yaml::Hash(hash) => hash,
        _ => return Err(String::from("it is not a mapping")),
    };
    let mut entry = Entry::default();
    for (key, value) in hash {
        let key = key.as_str().unwrap_or("a key that is not a string");
        if !matches!(key, "to" | "dropped" | "added" | "adr" | "later") {
            return Err(format!(
                "it has `{key}`, none of `to`, `dropped`, `added`, `adr` and `later`"
            ));
        }
        let not_text = || format!("its `{key}` is not a string");
        if key == "to" {
            entry.to = Some(names(value).ok_or_else(not_text)?);
            continue;
        }
        let text = value.as_str().ok_or_else(not_text)?;
        match key {
            "dropped" => entry.dropped = true,
            "added" => entry.added = true,
            "adr" => entry.adr = Some(text.to_owned()),
            "later" => entry.later = Some(text.to_owned()),
            _ => {}
        }
    }
    Ok(entry)
}

/// A `to:`: a list of names, or one name.
fn names(node: &Yaml) -> Option<Vec<String>> {
    if let Some(name) = node.as_str() {
        return Some(vec![name.to_owned()]);
    }
    node.as_vec()?
        .iter()
        .map(|name| name.as_str().map(str::to_owned))
        .collect()
}

/// A path from the product's top that climbs out of no directory.
fn in_product(path: &str) -> bool {
    !path.starts_with('/') && !path.split('/').any(|part| part == ".." || part.is_empty())
}

/// The refusal of a parity map that does not read as its format.
fn bad_map(why: String) -> Fault {
    Fault {
        code: Refusal::BadFile,
        message: format!("{PARITY} does not read: {why}"),
        fix: format!("write {PARITY} as `graduate help formats` shows it"),
    }
}

/// An issue of the tracker, as a `later:` names it: `<checkout>#<n>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Issue {
    pub checkout: String,
    pub number: u64,
}

impl Issue {
    /// Reads `<checkout>#<n>`: a checkout of letters, digits, `-`, `_` and
    /// `.`, and a number from 1.
    pub fn parse(text: &str) -> Option<Issue> {
        let (checkout, number) = text.trim().split_once('#')?;
        let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
        if checkout.is_empty() || !checkout.bytes().all(plain) {
            return None;
        }
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let number: u64 = number.parse().ok()?;
        if number == 0 {
            return None;
        }
        Some(Issue {
            checkout: checkout.to_owned(),
            number,
        })
    }
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}#{}", self.checkout, self.number)
    }
}

/// Where a `later:` issue stands, as the tracker answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Open,
    Closed,
    /// The tracker has no such issue.
    Missing,
}

/// The state in what the tracker printed for `issue show <checkout> <n>
/// --brief`: its `status`, `closed` or any other; or a refusal whose code is
/// `no_issue`. Anything else is no answer.
pub fn state(stdout: &str) -> Option<State> {
    let top = json(stdout).ok()?;
    if let Some(status) = top["status"].as_str() {
        return Some(if status == "closed" {
            State::Closed
        } else {
            State::Open
        });
    }
    let faults = top["faults"].as_vec()?;
    if faults
        .iter()
        .any(|f| f["code"].as_str() == Some("no_issue"))
    {
        return Some(State::Missing);
    }
    None
}

/// The product's surface: the items that need a place (its endpoints,
/// screens and flows), and every name a `to:` may use (those items, its
/// data, and their parts as `<item>#<part>`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Surface {
    pub items: BTreeSet<String>,
    pub names: BTreeSet<String>,
}

impl Surface {
    /// An item that needs a place.
    fn item(&mut self, id: String) {
        self.names.insert(id.clone());
        self.items.insert(id);
    }

    /// Adds the server's OpenAPI document: each operation the endpoint
    /// `endpoint/<operationId>` (its leading `/` dropped), each schema the
    /// name `data/<schema>` and each of its fields (its own properties, and
    /// those of each `oneOf`, `anyOf` and `allOf`) `data/<schema>#<field>`;
    /// and the health checks `PROBES`, which the server, an agent-cli tool,
    /// answers outside its OpenAPI, each a name `endpoint/<probe>` but no
    /// item, since no product chose them.
    pub fn add_openapi(&mut self, text: &str) -> Result<(), String> {
        let top = json(text)?;
        let Some(paths) = top["paths"].as_hash() else {
            return Err(String::from("it has no mapping `paths`"));
        };
        for (path, methods) in paths {
            let path = path.as_str().unwrap_or("?");
            let Some(methods) = methods.as_hash() else {
                return Err(format!("its path {path} is not a mapping"));
            };
            for (method, operation) in methods {
                let Some(id) = operation["operationId"].as_str() else {
                    let method = method.as_str().unwrap_or("?");
                    return Err(format!("the operation {method} {path} has no operationId"));
                };
                self.item(format!("endpoint/{}", id.trim_start_matches('/')));
            }
        }
        if let Some(schemas) = top["components"]["schemas"].as_hash() {
            for (name, schema) in schemas {
                let Some(name) = name.as_str() else { continue };
                self.names.insert(format!("data/{name}"));
                for field in fields(schema) {
                    self.names.insert(format!("data/{name}#{field}"));
                }
            }
        }
        for probe in PROBES {
            self.names.insert(format!("endpoint/{probe}"));
        }
        Ok(())
    }

    /// Adds the app's inventory, `{"screens": [{"name", "identifiers"}]}`:
    /// each screen the item `screen/<name>`, each of its accessibility
    /// identifiers the name `screen/<name>#<identifier>`.
    pub fn add_app(&mut self, text: &str) -> Result<(), String> {
        let top = json(text)?;
        let Some(screens) = top["screens"].as_vec() else {
            return Err(String::from("it has no list `screens`"));
        };
        for (at, screen) in screens.iter().enumerate() {
            let Some(name) = screen["name"].as_str() else {
                let at = at.saturating_add(1);
                return Err(format!("its screen {at} has no string `name`"));
            };
            self.item(format!("screen/{name}"));
            for identifier in screen["identifiers"].as_vec().into_iter().flatten() {
                if let Some(identifier) = identifier.as_str() {
                    self.names.insert(format!("screen/{name}#{identifier}"));
                }
            }
        }
        Ok(())
    }

    /// Adds a flow of the product's trot-cli ledger: the item `flow/<name>`.
    pub fn add_flow(&mut self, name: &str) {
        self.item(format!("flow/{name}"));
    }
}

/// A command's JSON, read as YAML, of which it is a part.
pub(crate) fn json(text: &str) -> Result<Yaml, String> {
    let documents = YamlLoader::load_from_str(text).map_err(|e| e.to_string())?;
    documents
        .into_iter()
        .next()
        .ok_or_else(|| String::from("it is empty"))
}

/// The fields of a schema: its own properties, and those of each schema of
/// its `oneOf`, `anyOf` and `allOf`.
fn fields(schema: &Yaml) -> BTreeSet<&str> {
    let mut fields = BTreeSet::new();
    let mut schemas = vec![schema];
    for key in ["oneOf", "anyOf", "allOf"] {
        schemas.extend(schema[key].as_vec().into_iter().flatten());
    }
    for schema in schemas {
        if let Some(properties) = schema["properties"].as_hash() {
            fields.extend(properties.keys().filter_map(Yaml::as_str));
        }
    }
    fields
}

/// What the effect crate read of the product and the tracker for `check`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Seen {
    /// The `adr:` paths that are files of the product.
    pub adrs: BTreeSet<String>,
    /// The state of each `later:` issue, as the tracker answered.
    pub issues: BTreeMap<Issue, State>,
}

/// What `check` holds the map against: the demo items' ids, the surface,
/// the catalog version the product answered, and what was seen.
pub struct Against<'a> {
    pub demo: &'a [String],
    pub surface: &'a Surface,
    pub version: Option<u32>,
    pub seen: &'a Seen,
}

/// Checks the map: every finding, and how many demo items, surface items
/// and catalog entries it accounts for.
pub fn check(parity: &Parity, against: &Against) -> Answer {
    let mut findings = Vec::new();
    let mut named = BTreeSet::new();
    let demo: BTreeSet<&str> = against.demo.iter().map(String::as_str).collect();
    let entries: BTreeSet<&str> = catalog::ENTRIES.iter().map(|e| e.id.as_ref()).collect();
    for (side, (id, entry)) in parity.entries() {
        let known = match side {
            Side::Demo => demo.contains(id.as_str()),
            Side::Product => against.surface.items.contains(id),
            Side::Catalog => entries.contains(id.as_str()),
        };
        if !known {
            findings.push(no_item(side, id));
        }
        check_entry(side, id, entry, against, &mut named, &mut findings);
    }
    let mut places = Sides::default();
    for id in &demo {
        let entry = entry_of(&parity.demo, id);
        places.demo.count(entry);
        if entry.is_none() {
            findings.push(no_place(Side::Demo, id));
        }
    }
    for id in &against.surface.items {
        let entry = entry_of(&parity.product, id);
        let is_named = named.contains(id.as_str());
        if is_named {
            places.product.to = places.product.to.saturating_add(1);
        } else {
            places.product.count(entry);
        }
        match (is_named, entry.is_some()) {
            (true, true) => findings.push(found(
                Flaw::TwoPlaces,
                id,
                format!(
                    "{id} is named by a demo item's `to:` and has an entry under `product:` too"
                ),
                "delete its entry under `product:`: a surface item a `to:` names is placed",
            )),
            (false, false) => findings.push(no_place(Side::Product, id)),
            _ => {}
        }
    }
    let version = against.version.unwrap_or(0);
    for entry in catalog::ENTRIES {
        let id = entry.id.as_ref();
        if entry.since > version {
            places.catalog.count(None);
            findings.push(found(
                Flaw::Unanswered,
                id,
                format!("{id} is in catalog version {}, past the version {version} the product answered", entry.since),
                "answer it under `catalog:`, then raise `[catalog] version` in graduate/graduate.toml",
            ));
            continue;
        }
        let answered = entry_of(&parity.catalog, id);
        places.catalog.count(answered);
        if answered.is_none() {
            findings.push(no_place(Side::Catalog, id));
        }
    }
    Answer::Parity {
        findings,
        demo: demo.len(),
        surface: against.surface.items.len(),
        catalog: catalog::ENTRIES.len(),
        places,
    }
}

/// The entry of `id` among `entries`, where it has one.
fn entry_of<'a>(entries: &'a [(String, Entry)], id: &str) -> Option<&'a Entry> {
    for (e, entry) in entries {
        if e == id {
            return Some(entry);
        }
    }
    None
}

/// How many items of one side have each place, and how many none: an
/// entry with two places counts as its first of `to:`, `dropped:`, `added:`
/// and `later:`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Places {
    pub to: usize,
    pub dropped: usize,
    pub added: usize,
    pub later: usize,
    pub none: usize,
}

impl Places {
    /// Counts one more item at `place`.
    fn count(&mut self, place: Option<&Entry>) {
        let n = match place {
            Some(e) if e.to.as_ref().is_some_and(|to| !to.is_empty()) => &mut self.to,
            Some(e) if e.dropped => &mut self.dropped,
            Some(e) if e.added => &mut self.added,
            Some(e) if e.later.is_some() => &mut self.later,
            _ => &mut self.none,
        };
        *n = n.saturating_add(1);
    }

    /// How many items the side has.
    pub fn items(&self) -> usize {
        [self.to, self.dropped, self.added, self.later, self.none]
            .iter()
            .fold(0, |sum, n| sum.saturating_add(*n))
    }
}

/// The places of each side's items: each demo item, each surface item (one
/// a `to:` names at `to`), each catalog entry (one past the version answered
/// at `none`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sides {
    pub demo: Places,
    pub product: Places,
    pub catalog: Places,
}

/// The findings of one entry; each surface item its `to:` names goes in
/// `named`.
fn check_entry<'a>(
    side: Side,
    id: &str,
    entry: &'a Entry,
    against: &Against,
    named: &mut BTreeSet<&'a str>,
    findings: &mut Vec<Found>,
) {
    let places = [
        entry.to.is_some(),
        entry.dropped,
        entry.added,
        entry.later.is_some(),
    ];
    let given = places.iter().filter(|p| **p).count();
    if given > 1 {
        findings.push(found(
            Flaw::TwoPlaces,
            id,
            format!("{id} has more than one of `to:`, `dropped:`, `added:` and `later:`"),
            "keep the one place it has, and delete the others",
        ));
    }
    if given == 0 || entry.to.as_ref().is_some_and(Vec::is_empty) {
        findings.push(no_place(side, id));
    }
    let wrong = match side {
        Side::Product => (entry.to.is_some() || entry.dropped)
            .then_some("a surface item takes `added:` with `adr:`, or `later:`"),
        Side::Demo | Side::Catalog => entry.added.then_some("only a surface item is `added:`; this one takes `to:`, `dropped:` with `adr:`, or `later:`"),
    };
    if let Some(fix) = wrong {
        findings.push(found(
            Flaw::WrongSide,
            id,
            format!(
                "{id}, under `{}:`, has a place its side does not take",
                side.key()
            ),
            fix,
        ));
    }
    for name in entry.to.iter().flatten() {
        if !against.surface.names.contains(name) {
            findings.push(found(
                Flaw::Stale,
                id,
                format!("{id} is `to:` {name}, which the product's surface does not have"),
                "name what the product has: its endpoints and fields from the server's OpenAPI, its screens and identifiers from the app's inventory, its flows under qa/flows/",
            ));
        }
        let item = name.split_once('#').map_or(name.as_str(), |(item, _)| item);
        if side != Side::Product && against.surface.items.contains(item) {
            named.insert(item);
        }
    }
    check_adr(id, entry, against.seen, findings);
    if let Some(later) = entry.later.as_deref() {
        check_later(id, later, against.seen, findings);
    }
}

/// The findings of an entry's `adr:`: none named where it is `dropped:` or
/// `added:`, or one that names no file of the product.
fn check_adr(id: &str, entry: &Entry, seen: &Seen, findings: &mut Vec<Found>) {
    match entry.adr.as_deref() {
        None if entry.dropped || entry.added => findings.push(found(
            Flaw::NoAdr,
            id,
            format!("{id} is dropped or added with no `adr:`"),
            "name under `adr:` the product's decision record that decided it, its path from the product's top",
        )),
        Some(adr) if !seen.adrs.contains(adr) => findings.push(found(
            Flaw::NoAdrFile,
            id,
            format!("{id} names `adr: {adr}`, no file of the product"),
            "write that decision record, or name the one that decided it, its path from the product's top",
        )),
        _ => {}
    }
}

/// The finding of a `later:`, where it has one: it does not read, the
/// tracker has no such issue, or the issue is closed.
fn check_later(id: &str, later: &str, seen: &Seen, findings: &mut Vec<Found>) {
    let Some(issue) = Issue::parse(later) else {
        findings.push(found(
            Flaw::BadLater,
            id,
            format!("{id} is `later: {later}`, not an issue as `<checkout>#<n>`"),
            "name the issue that brings it as `<checkout>#<n>`, as factorium numbers it",
        ));
        return;
    };
    match seen.issues.get(&issue) {
        Some(State::Closed) => findings.push(found(
            Flaw::ClosedLater,
            id,
            format!("{id} is `later: {issue}`, which is closed"),
            "give it its real place now: `to:` what the product has, or `dropped:` or `added:` with `adr:`",
        )),
        Some(State::Missing) => findings.push(found(
            Flaw::NoIssue,
            id,
            format!("{id} is `later: {issue}`, which the tracker does not have"),
            "name an issue the tracker has: `factorium issue list <checkout>` lists them",
        )),
        _ => {}
    }
}

/// The finding of an entry for an item its side lacks.
fn no_item(side: Side, id: &str) -> Found {
    let (lacks, fix) = match side {
        Side::Demo => (
            "the inventory has no such item",
            "delete the entry, or correct its id to the inventory's",
        ),
        Side::Product => (
            "the product's surface has no such item",
            "delete the entry, or correct its id to what the surface has",
        ),
        Side::Catalog => (
            "the catalog has no such entry",
            "delete the entry, or correct its id to one `graduate catalog` lists",
        ),
    };
    found(
        Flaw::NoItem,
        id,
        format!("{id} has an entry under `{}:`, but {lacks}", side.key()),
        fix,
    )
}

/// The finding of an item with no place.
fn no_place(side: Side, id: &str) -> Found {
    let fix = match side {
        Side::Demo | Side::Catalog => {
            "give it one place: `to:` what the product has, `dropped:` with `adr:`, or `later:` an issue"
        }
        Side::Product => {
            "name it in a demo item's `to:`, or give it an entry under `product:`: `added:` with `adr:`, or `later:` an issue"
        }
    };
    found(
        Flaw::NoPlace,
        id,
        format!("{id} has no place in {PARITY}"),
        fix,
    )
}

/// A finding.
fn found(code: Flaw, id: &str, message: String, fix: &str) -> Found {
    Found {
        code,
        item: id.to_owned(),
        message,
        fix: fix.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The surface every fixture is held to: one endpoint with a schema,
    /// one screen with an identifier, one flow.
    fn surface() -> Surface {
        let mut surface = Surface::default();
        let openapi = r##"{"openapi": "3.1.0", "paths": {"/meal/list": {"post": {"operationId": "/meal/list"}}},
            "components": {"schemas": {"Meal": {"properties": {"calories": {}}}, "Request": {"oneOf": [{"properties": {"day": {}}}]}}}}"##;
        surface.add_openapi(openapi).unwrap();
        surface
            .add_app(r#"{"screens": [{"name": "WeekPlan", "identifiers": ["plan.row"]}]}"#)
            .unwrap();
        surface.add_flow("swap-meal");
        surface
    }

    /// `map` with each catalog entry answered by an open issue.
    fn answered(map: &str) -> String {
        let entries: String = catalog::ENTRIES
            .iter()
            .map(|e| format!("  {}:\n{LATER}", e.id))
            .collect();
        format!("{map}catalog:\n{entries}")
    }

    /// The demo's two items, and a map that places them and the surface.
    const DEMO: [&str; 2] = ["screen/meal-plan", "rule/servings"];
    const WHOLE: &str = "demo:\n  screen/meal-plan:\n    to: [screen/WeekPlan#plan.row, endpoint/meal/list, data/Meal#calories]\n  rule/servings:\n    dropped: Scaled on the server.\n    adr: docs/adr/0004-servings.md\nproduct:\n  flow/swap-meal:\n    added: A new flow.\n    adr: docs/adr/0005-swap.md\n";
    /// The place `WHOLE` gives `rule/servings`.
    const DROPPED: &str =
        "    dropped: Scaled on the server.\n    adr: docs/adr/0004-servings.md\n";
    /// The place of an entry an open issue brings.
    const LATER: &str = "    later: product#1\n";

    /// What was seen: two ADRs, and the tracker's answers.
    fn seen() -> Seen {
        Seen {
            adrs: ["docs/adr/0004-servings.md", "docs/adr/0005-swap.md"]
                .map(String::from)
                .into(),
            issues: [(1, State::Open), (2, State::Closed), (3, State::Missing)]
                .map(|(n, state)| (Issue::parse(&format!("product#{n}")).unwrap(), state))
                .into(),
        }
    }

    /// What `check` finds in `map` for the demo `DEMO`, how many items each
    /// side has, and their places.
    fn check_map(map: &str, version: Option<u32>) -> (Vec<Found>, [usize; 3], Sides) {
        let against = Against {
            demo: &DEMO.map(String::from),
            surface: &surface(),
            version,
            seen: &seen(),
        };
        let Answer::Parity {
            findings,
            demo,
            surface,
            catalog,
            places,
        } = check(&Parity::read(map).unwrap(), &against)
        else {
            panic!("check answers parity");
        };
        (findings, [demo, surface, catalog], places)
    }

    fn at(to: usize, dropped: usize, added: usize, later: usize, none: usize) -> Places {
        Places {
            to,
            dropped,
            added,
            later,
            none,
        }
    }

    #[test]
    fn a_whole_map_finds_nothing_and_counts_each_side_and_its_places() {
        let n = catalog::ENTRIES.len();
        let (findings, sides, places) = check_map(&answered(WHOLE), Some(1));
        assert_eq!(findings, []);
        assert_eq!(sides, [2, 3, n]);
        assert_eq!(
            (places.demo, places.product, places.catalog),
            (at(1, 1, 0, 0, 0), at(2, 0, 1, 0, 0), at(0, 0, 0, n, 0)),
            "a surface item a `to:` names counts at `to`"
        );
        assert_eq!((places.demo.items(), places.product.items()), (2, 3));
        let empty_to = answered(&WHOLE.replace(DROPPED, "    to: []\n"));
        let (_, _, places) = check_map(&empty_to, Some(1));
        assert_eq!(places.demo, at(1, 0, 0, 0, 1), "an empty `to:` is no place");
    }

    #[test]
    fn a_catalog_entry_past_the_version_answered_is_unanswered_and_has_no_place() {
        let n = catalog::ENTRIES.len();
        for (map, version) in [(WHOLE.to_owned(), None), (answered(WHOLE), Some(0))] {
            let (findings, _, places) = check_map(&map, version);
            assert_eq!(findings.len(), n, "{version:?}");
            assert!(
                findings.iter().all(|f| f.code == Flaw::Unanswered),
                "{version:?}: {findings:?}"
            );
            assert_eq!(places.catalog, at(0, 0, 0, 0, n), "{version:?}");
            assert_eq!(places.catalog.items(), n, "{version:?}");
        }
    }

    /// Each row is a map one edit from `WHOLE` and the one finding it has, or
    /// none. Every row is checked, and each that fails is named.
    #[test]
    fn a_map_finds_the_one_thing_it_leaves_unaccounted_for() {
        let servings = |place: &str| answered(&WHOLE.replace(DROPPED, place));
        let edited = |from: &str, to: &str| answered(&WHOLE.replace(from, to));
        let first = catalog::ENTRIES[0].id.as_ref();
        let first_entry =
            |entry: &str| answered(WHOLE).replacen(&format!("  {first}:\n{LATER}"), entry, 1);
        let swap =
            "product:\n  flow/swap-meal:\n    added: A new flow.\n    adr: docs/adr/0005-swap.md\n";
        let flaw = |code, item| Some((code, item));
        let mut rows = vec![
            (
                "a demo item with no entry",
                edited(&format!("  rule/servings:\n{DROPPED}"), ""),
                flaw(Flaw::NoPlace, "rule/servings"),
            ),
            (
                "a demo item with an empty to",
                servings("    to: []\n"),
                flaw(Flaw::NoPlace, "rule/servings"),
            ),
            (
                "a demo item with an empty entry",
                servings(""),
                flaw(Flaw::NoPlace, "rule/servings"),
            ),
            (
                "a surface item no to names and with no entry",
                edited(swap, ""),
                flaw(Flaw::NoPlace, "flow/swap-meal"),
            ),
            (
                "a catalog entry with no entry",
                first_entry(""),
                flaw(Flaw::NoPlace, first),
            ),
            (
                "a catalog entry that names the surface",
                first_entry(&format!("  {first}:\n    to: screen/WeekPlan#plan.row\n")),
                None,
            ),
            (
                "an entry with two places",
                servings(&format!("{DROPPED}{LATER}")),
                flaw(Flaw::TwoPlaces, "rule/servings"),
            ),
            (
                "a surface item named and with an entry",
                answered(&format!("{WHOLE}  screen/WeekPlan:\n{LATER}")),
                flaw(Flaw::TwoPlaces, "screen/WeekPlan"),
            ),
            (
                "an entry for an item the surface lacks",
                answered(&format!("{WHOLE}  endpoint/gone:\n{LATER}")),
                flaw(Flaw::NoItem, "endpoint/gone"),
            ),
            (
                "an entry for an item the demo lacks",
                edited("product:\n", &format!("  rule/gone:\n{LATER}product:\n")),
                flaw(Flaw::NoItem, "rule/gone"),
            ),
            (
                "an entry for an item the catalog lacks",
                format!("{}  account/gone:\n{LATER}", answered(WHOLE)),
                flaw(Flaw::NoItem, "account/gone"),
            ),
            (
                "added on a demo item",
                edited("    dropped: Scaled", "    added: Scaled"),
                flaw(Flaw::WrongSide, "rule/servings"),
            ),
            (
                "dropped on a surface item",
                edited("    added: A new flow.", "    dropped: A new flow."),
                flaw(Flaw::WrongSide, "flow/swap-meal"),
            ),
            (
                "dropped with no adr",
                edited("    adr: docs/adr/0004-servings.md\n", ""),
                flaw(Flaw::NoAdr, "rule/servings"),
            ),
            (
                "added with no adr",
                edited("    adr: docs/adr/0005-swap.md\n", ""),
                flaw(Flaw::NoAdr, "flow/swap-meal"),
            ),
            ("a later issue open", servings(LATER), None),
            (
                "a later issue closed",
                servings("    later: product#2\n"),
                flaw(Flaw::ClosedLater, "rule/servings"),
            ),
            (
                "a later issue the tracker lacks",
                servings("    later: product#3\n"),
                flaw(Flaw::NoIssue, "rule/servings"),
            ),
        ];
        for (name, found) in [
            ("endpoint/meal/gone", flaw(Flaw::Stale, "screen/meal-plan")),
            (
                "screen/WeekPlan#gone",
                flaw(Flaw::Stale, "screen/meal-plan"),
            ),
            ("data/Meal#fat", flaw(Flaw::Stale, "screen/meal-plan")),
            ("flow/gone", flaw(Flaw::Stale, "screen/meal-plan")),
            ("screen/Gone", flaw(Flaw::Stale, "screen/meal-plan")),
            ("data/Meal", None),
            // A field of a variant.
            ("data/Request#day", None),
            ("endpoint/healthz", None),
            ("endpoint/readyz", None),
        ] {
            rows.push((name, edited("data/Meal#calories", name), found));
        }
        // The health checks are names of a server's surface only, and no items.
        for probe in ["endpoint/healthz", "endpoint/readyz"] {
            assert!(!surface().items.contains(probe), "{probe} is an item");
        }
        let mut no_server = Surface::default();
        no_server.add_flow("swap-meal");
        assert!(
            !no_server.names.contains("endpoint/healthz"),
            "a product with no server has a health check"
        );
        for adr in ["docs/adr/0009-gone.md", "../docs/adr/0004-servings.md"] {
            let map = edited("docs/adr/0004-servings.md", adr);
            rows.push((adr, map, flaw(Flaw::NoAdrFile, "rule/servings")));
        }
        for later in [
            "product",
            "product#",
            "#3",
            "product#0",
            "pro duct#1",
            "product#x",
            "product#+1",
        ] {
            let map = servings(&format!("    later: \"{later}\"\n"));
            rows.push((later, map, flaw(Flaw::BadLater, "rule/servings")));
        }
        let mut wrong = Vec::new();
        for (case, map, expected) in &rows {
            let (findings, ..) = check_map(map, Some(1));
            let found: Vec<_> = findings.iter().map(|f| (f.code, f.item.as_str())).collect();
            if found != Vec::from_iter(*expected) {
                wrong.push(format!("{case}: found {found:?}, not {expected:?}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn the_issues_to_ask_are_those_that_read_and_the_adrs_those_in_the_product() {
        let parity = Parity::read("demo:\n  a/b:\n    later: x#2\n  a/c:\n    later: \"x#\"\n    adr: /etc/passwd\nproduct:\n  e/f:\n    adr: docs/a.md\n    later: x#2\n").unwrap();
        let (adrs, issues) = parity.to_read();
        assert_eq!(adrs.into_iter().collect::<Vec<_>>(), ["docs/a.md"]);
        let issues: Vec<String> = issues.iter().map(Issue::to_string).collect();
        assert_eq!(issues, ["x#2"]);
    }

    #[test]
    fn a_map_that_does_not_read_is_refused_naming_where() {
        for (text, says) in [
            ("demo: [", "parity.yaml does not read"),
            ("", "it is empty"),
            ("demo:\n  1: x\n", "a key under `demo` is not a string"),
            ("- a", "not a mapping"),
            ("demo: []", "`demo` is not a mapping"),
            ("demo:\n  a/b: x\n", "demo: a/b: it is not a mapping"),
            ("demo:\n  a/b:\n    too: [x]\n", "it has `too`"),
            ("demo:\n  a/b:\n    to: [{x: 1}]\n", "`to` is not a string"),
            ("product:\n  a/b:\n    adr: [x]\n", "`adr` is not a string"),
            (
                "demo:\n  a/b:\n    to: [x]\n  a/b:\n    later: y#1\n",
                "duplicated key",
            ),
        ] {
            let fault = Parity::read(text).unwrap_err();
            assert_eq!(fault.code, Refusal::BadFile, "{text}");
            assert!(fault.message.contains(says), "{text}: {}", fault.message);
        }
    }

    #[test]
    fn the_empty_map_init_writes_reads() {
        let text = crate::init::EMPTY[1].1;
        assert_eq!(Parity::read(text), Ok(Parity::default()));
    }

    #[test]
    fn the_tracker_answers_a_status_or_no_issue_and_nothing_else_is_a_state() {
        assert_eq!(
            state(r#"{"status": "closed", "number": 3}"#),
            Some(State::Closed)
        );
        assert_eq!(state(r#"{"status": "working"}"#), Some(State::Open));
        let refused =
            r#"{"error": "no", "faults": [{"code": "no_issue", "message": "", "fix": ""}]}"#;
        assert_eq!(state(refused), Some(State::Missing));
        for text in [
            "",
            "not json {",
            r#"{"faults": [{"code": "db_locked"}]}"#,
            "[1]",
        ] {
            assert_eq!(state(text), None, "{text}");
        }
    }

    #[test]
    fn a_surface_that_does_not_read_is_refused_naming_where() {
        let mut surface = Surface::default();
        assert!(surface.add_openapi("{}").unwrap_err().contains("paths"));
        let missing = r#"{"paths": {"/a": {"post": {}}}}"#;
        assert!(
            surface
                .add_openapi(missing)
                .unwrap_err()
                .contains("operationId")
        );
        assert!(
            surface
                .add_app(r#"{"screens": [{}]}"#)
                .unwrap_err()
                .contains("screen 1")
        );
        assert!(surface.add_app("{}").unwrap_err().contains("screens"));
    }
}
