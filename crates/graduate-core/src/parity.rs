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

    /// Each catalog entry answered by an open issue.
    fn catalog_answered() -> String {
        catalog::ENTRIES
            .iter()
            .map(|e| format!("  {}:\n    later: product#1\n", e.id))
            .collect()
    }

    /// The demo's two items, and a map that places them and the surface.
    const DEMO: [&str; 2] = ["screen/meal-plan", "rule/servings"];
    const WHOLE: &str = "demo:\n  screen/meal-plan:\n    to: [screen/WeekPlan#plan.row, endpoint/meal/list, data/Meal#calories]\n  rule/servings:\n    dropped: Scaled on the server.\n    adr: docs/adr/0004-servings.md\nproduct:\n  flow/swap-meal:\n    added: A new flow.\n    adr: docs/adr/0005-swap.md\n";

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

    /// Checks `map` (without its `catalog:`, which is added answered) for
    /// the demo `DEMO`: each finding's code and item.
    fn check_map(map: &str) -> Vec<(Flaw, String)> {
        check_with(map, Some(1), true)
    }

    fn check_with(map: &str, version: Option<u32>, answered: bool) -> Vec<(Flaw, String)> {
        let Answer::Parity { findings, .. } = answer(map, version, answered) else {
            panic!("check answers parity");
        };
        findings.into_iter().map(|f| (f.code, f.item)).collect()
    }

    /// `check`'s answer to `map`, its catalog answered where `answered`.
    fn answer(map: &str, version: Option<u32>, answered: bool) -> Answer {
        let text = if answered {
            format!("{map}catalog:\n{}", catalog_answered())
        } else {
            map.to_owned()
        };
        let against = Against {
            demo: &DEMO.map(String::from),
            surface: &surface(),
            version,
            seen: &seen(),
        };
        check(&Parity::read(&text).unwrap(), &against)
    }

    fn one(code: Flaw, item: &str) -> Vec<(Flaw, String)> {
        vec![(code, item.to_owned())]
    }

    #[test]
    fn a_whole_map_finds_nothing_and_counts_each_side() {
        assert_eq!(check_map(WHOLE), []);
        let Answer::Parity {
            demo,
            surface,
            catalog,
            ..
        } = answer(WHOLE, Some(1), true)
        else {
            panic!("check answers parity");
        };
        assert_eq!((demo, surface, catalog), (2, 3, catalog::ENTRIES.len()));
    }

    #[test]
    fn each_side_counts_its_places_a_named_surface_item_at_to() {
        let places = |answer: Answer| match answer {
            Answer::Parity { places, .. } => places,
            _ => panic!("check answers parity"),
        };
        let at = |to, dropped, added, later, none| Places {
            to,
            dropped,
            added,
            later,
            none,
        };
        let n = catalog::ENTRIES.len();
        let whole = places(answer(WHOLE, Some(1), true));
        assert_eq!(
            (whole.demo, whole.product, whole.catalog),
            (at(1, 1, 0, 0, 0), at(2, 0, 1, 0, 0), at(0, 0, 0, n, 0))
        );
        let unanswered = places(answer(WHOLE, Some(0), true));
        assert_eq!(unanswered.catalog, at(0, 0, 0, 0, n));
        assert_eq!(
            (
                whole.demo.items(),
                whole.product.items(),
                unanswered.catalog.items()
            ),
            (2, 3, n)
        );
        let empty_to = WHOLE.replace(
            "    dropped: Scaled on the server.\n    adr: docs/adr/0004-servings.md\n",
            "    to: []\n",
        );
        assert_eq!(
            places(answer(&empty_to, Some(1), true)).demo,
            at(1, 0, 0, 0, 1)
        );
    }

    #[test]
    fn a_demo_item_with_no_entry_or_an_empty_to_has_no_place() {
        let map = WHOLE.replace("  rule/servings:\n    dropped: Scaled on the server.\n    adr: docs/adr/0004-servings.md\n", "");
        assert_eq!(check_map(&map), one(Flaw::NoPlace, "rule/servings"));
        let map = WHOLE.replace(
            "    dropped: Scaled on the server.\n    adr: docs/adr/0004-servings.md\n",
            "    to: []\n",
        );
        assert_eq!(check_map(&map), one(Flaw::NoPlace, "rule/servings"));
        let map = WHOLE.replace(
            "    dropped: Scaled on the server.\n    adr: docs/adr/0004-servings.md\n",
            "",
        );
        assert_eq!(check_map(&map), one(Flaw::NoPlace, "rule/servings"));
    }

    #[test]
    fn a_surface_item_no_to_names_and_with_no_entry_has_no_place() {
        let map = WHOLE.replace(
            "product:\n  flow/swap-meal:\n    added: A new flow.\n    adr: docs/adr/0005-swap.md\n",
            "",
        );
        assert_eq!(check_map(&map), one(Flaw::NoPlace, "flow/swap-meal"));
    }

    #[test]
    fn a_catalog_entry_with_no_entry_has_no_place() {
        let first = catalog::ENTRIES[0].id.as_ref();
        let answered =
            catalog_answered().replacen(&format!("  {first}:\n    later: product#1\n"), "", 1);
        let map = format!("{WHOLE}catalog:\n{answered}");
        assert_eq!(check_with(&map, Some(1), false), one(Flaw::NoPlace, first));
    }

    #[test]
    fn an_entry_with_two_places_has_two_places() {
        let map = WHOLE.replace(
            "    adr: docs/adr/0004-servings.md\n",
            "    adr: docs/adr/0004-servings.md\n    later: product#1\n",
        );
        assert_eq!(check_map(&map), one(Flaw::TwoPlaces, "rule/servings"));
    }

    #[test]
    fn a_surface_item_named_and_with_an_entry_has_two_places() {
        let map = format!("{WHOLE}  screen/WeekPlan:\n    later: product#1\n");
        assert_eq!(check_map(&map), one(Flaw::TwoPlaces, "screen/WeekPlan"));
    }

    #[test]
    fn a_to_naming_what_the_surface_lacks_is_stale() {
        for name in [
            "endpoint/meal/gone",
            "screen/WeekPlan#gone",
            "data/Meal#fat",
            "flow/gone",
            "screen/Gone",
        ] {
            let map = WHOLE.replace("data/Meal#calories", name);
            assert_eq!(
                check_map(&map),
                one(Flaw::Stale, "screen/meal-plan"),
                "{name}"
            );
        }
    }

    #[test]
    fn a_servers_health_checks_are_names_but_no_items() {
        for probe in ["endpoint/healthz", "endpoint/readyz"] {
            let map = WHOLE.replace("data/Meal#calories", probe);
            assert_eq!(check_map(&map), [], "{probe}");
            assert!(!surface().items.contains(probe), "{probe}");
        }
        let mut no_server = Surface::default();
        no_server.add_flow("swap-meal");
        assert!(!no_server.names.contains("endpoint/healthz"));
    }

    #[test]
    fn data_and_fields_of_a_variant_are_names() {
        let map = WHOLE.replace("data/Meal#calories", "data/Request#day");
        assert_eq!(check_map(&map), []);
        let map = WHOLE.replace("data/Meal#calories", "data/Meal");
        assert_eq!(check_map(&map), []);
    }

    #[test]
    fn an_entry_for_an_item_its_side_lacks_is_no_item() {
        let map = format!("{WHOLE}  endpoint/gone:\n    later: product#1\n");
        assert_eq!(check_map(&map), one(Flaw::NoItem, "endpoint/gone"));
        let map = WHOLE.replace(
            "product:\n",
            "  rule/gone:\n    later: product#1\nproduct:\n",
        );
        assert_eq!(check_map(&map), one(Flaw::NoItem, "rule/gone"));
        let map = format!(
            "{WHOLE}catalog:\n{}  account/gone:\n    later: product#1\n",
            catalog_answered()
        );
        assert_eq!(
            check_with(&map, Some(1), false),
            one(Flaw::NoItem, "account/gone")
        );
    }

    #[test]
    fn added_on_a_demo_item_or_dropped_on_a_surface_item_is_the_wrong_side() {
        let map = WHOLE.replace(
            "    dropped: Scaled on the server.",
            "    added: Scaled on the server.",
        );
        assert_eq!(check_map(&map), one(Flaw::WrongSide, "rule/servings"));
        let map = WHOLE.replace("    added: A new flow.", "    dropped: A new flow.");
        assert_eq!(check_map(&map), one(Flaw::WrongSide, "flow/swap-meal"));
    }

    #[test]
    fn dropped_or_added_with_no_adr_is_no_adr() {
        let map = WHOLE.replace("    adr: docs/adr/0004-servings.md\n", "");
        assert_eq!(check_map(&map), one(Flaw::NoAdr, "rule/servings"));
        let map = WHOLE.replace("    adr: docs/adr/0005-swap.md\n", "");
        assert_eq!(check_map(&map), one(Flaw::NoAdr, "flow/swap-meal"));
    }

    #[test]
    fn an_adr_the_product_lacks_is_no_adr_file() {
        for adr in ["docs/adr/0009-gone.md", "../docs/adr/0004-servings.md"] {
            let map = WHOLE.replace("docs/adr/0004-servings.md", adr);
            assert_eq!(
                check_map(&map),
                one(Flaw::NoAdrFile, "rule/servings"),
                "{adr}"
            );
        }
    }

    #[test]
    fn a_later_that_is_no_issue_is_a_bad_later() {
        for later in [
            "product",
            "product#",
            "#3",
            "product#0",
            "pro duct#1",
            "product#x",
        ] {
            let map = WHOLE.replace(
                "    dropped: Scaled on the server.\n    adr: docs/adr/0004-servings.md\n",
                &format!("    later: \"{later}\"\n"),
            );
            assert_eq!(
                check_map(&map),
                one(Flaw::BadLater, "rule/servings"),
                "{later}"
            );
        }
    }

    #[test]
    fn a_later_issue_closed_is_closed_later_and_one_missing_is_no_issue() {
        let later = |issue: &str| {
            WHOLE.replace(
                "    dropped: Scaled on the server.\n    adr: docs/adr/0004-servings.md\n",
                &format!("    later: {issue}\n"),
            )
        };
        assert_eq!(check_map(&later("product#1")), []);
        assert_eq!(
            check_map(&later("product#2")),
            one(Flaw::ClosedLater, "rule/servings")
        );
        assert_eq!(
            check_map(&later("product#3")),
            one(Flaw::NoIssue, "rule/servings")
        );
    }

    #[test]
    fn a_catalog_entry_past_the_version_answered_is_unanswered() {
        let found = check_with(WHOLE, None, false);
        assert_eq!(found.len(), catalog::ENTRIES.len());
        assert!(
            found.iter().all(|(code, _)| *code == Flaw::Unanswered),
            "{found:?}"
        );
        let found = check_with(
            &format!("{WHOLE}catalog:\n{}", catalog_answered()),
            Some(0),
            false,
        );
        assert_eq!(found.len(), catalog::ENTRIES.len());
    }

    #[test]
    fn a_catalog_entry_may_name_the_surface() {
        let first = catalog::ENTRIES[0].id.as_ref();
        let answered = catalog_answered().replacen(
            &format!("  {first}:\n    later: product#1\n"),
            &format!("  {first}:\n    to: screen/WeekPlan#plan.row\n"),
            1,
        );
        let map = format!("{WHOLE}catalog:\n{answered}");
        assert_eq!(check_with(&map, Some(1), false), []);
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

    #[test]
    fn findings_exit_1_and_none_exit_0() {
        let answer = |findings| Answer::Parity {
            findings,
            demo: 0,
            surface: 0,
            catalog: 0,
            places: Sides::default(),
        };
        let found = found(Flaw::Stale, "a/b", String::new(), "");
        assert_eq!(
            (
                answer(vec![]).exit_code().get(),
                answer(vec![found]).exit_code().get()
            ),
            (0, 1)
        );
    }
}
