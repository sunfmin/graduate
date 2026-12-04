//! What `graduate coverage` decides: which demo flows and screens the
//! product's `to:` is verified for, and what each declared one lacks. A
//! flow is verified by the trot flows its `to:` names, each last checked
//! green on the product as it is; a screen by the app's inventory holding
//! the screens and identifiers its `to:` names. The effect crate reads the
//! trot ledger and asks git how each check's commit stands to the
//! product's; this module only decides.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    Answer,
    inventory::matcher,
    parity::{FLOWS, Parity, Surface, json},
};
use globset::GlobMatcher;
use serde::{Deserialize, Serialize};
use yaml_rust2::Yaml;

/// What a product's change since a check never makes it old: the trot
/// ledger and graduate's own files, beside `[coverage] inert`.
pub const ALWAYS_INERT: [&str; 2] = ["trot/**", "graduate/**"];
/// The file of a trot flow that records its last check.
pub const META: &str = "meta.json";
/// The file of a trot flow that records each assertion of its last check.
pub const EVIDENCE: &str = "evidence.json";

/// Whether a demo item's `to:` is verified or only declared.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Verified,
    Declared,
}

/// What a declared item lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, agent_help::Help)]
#[serde(rename_all = "snake_case")]
pub enum Lack {
    /// A flow's `to:` names no trot flow (`flow/<name>`), or a screen's no screen of the app.
    NoWalk,
    /// A trot flow named has no check recorded: no `meta.json` with `lastChecked`, or no assertion in `evidence.json`.
    Unchecked,
    /// A trot flow's last check ran on a commit the product has moved past, by a change outside the inert paths, or on one it does not have.
    Old,
    /// An assertion of a trot flow's last check is not `ok`.
    Red,
    /// A screen named is not in the app's inventory.
    NoScreen,
    /// An identifier named is not on its screen in the app's inventory.
    NoIdentifier,
}

/// One thing a declared item lacks: its code, the name of its `to:` it is
/// about, what is missing, and the walk that verifies it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Missing {
    pub code: Lack,
    pub name: String,
    pub message: String,
    pub fix: String,
}

/// One demo flow or screen with a `to:`: verified, or declared with what it
/// lacks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Covered {
    pub item: String,
    pub state: State,
    pub lacks: Vec<Missing>,
}

/// A trot flow's last check, as its ledger records it: the product's commit
/// it ran on, how many assertions it made, and the text of each that failed.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Check {
    pub commit: Option<String>,
    pub asserted: usize,
    pub red: Vec<String>,
}

impl Check {
    /// Reads a flow's `meta.json` and, where it has one, its
    /// `evidence.json`: `lastChecked.version`, the commit of the product
    /// (`"."`) or one commit; each assertion under each step, `ok` and
    /// `text`. What does not read so is the reason why.
    pub fn read(meta: &str, evidence: Option<&str>) -> Result<Check, String> {
        let mut check = Check {
            commit: last_checked(meta)?,
            asserted: 0,
            red: Vec::new(),
        };
        if let Some(evidence) = evidence {
            let evidence =
                json(evidence).map_err(|why| format!("{EVIDENCE} does not read: {why}"))?;
            let Some(steps) = evidence.as_hash() else {
                return Err(format!("{EVIDENCE} is not a mapping of steps"));
            };
            for (step, assertions) in steps {
                check.step(step.as_str().unwrap_or("?"), assertions)?;
            }
        }
        Ok(check)
    }

    /// Counts the assertions of one step, and keeps each that failed.
    fn step(&mut self, step: &str, assertions: &Yaml) -> Result<(), String> {
        let Some(assertions) = assertions.as_vec() else {
            return Err(format!("{EVIDENCE}: its step {step} is not a list"));
        };
        for assertion in assertions {
            let ok = match &assertion["ok"] {
                Yaml::Boolean(ok) => *ok,
                _ => return Err(format!("{EVIDENCE}: an assertion of {step} has no `ok`")),
            };
            self.asserted = self.asserted.saturating_add(1);
            if !ok {
                let text = assertion["text"].as_str().unwrap_or("an assertion");
                self.red.push(format!("{step}: {text}"));
            }
        }
        Ok(())
    }
}

/// The commit a flow's `meta.json` says its last check ran on: its
/// `lastChecked.version`, one commit or the product's as `"."`.
fn last_checked(meta: &str) -> Result<Option<String>, String> {
    let meta = json(meta).map_err(|why| format!("{META} does not read: {why}"))?;
    let version = &meta["lastChecked"]["version"];
    let commit = match version {
        Yaml::String(commit) => Some(commit),
        _ => match &version["."] {
            Yaml::String(commit) => Some(commit),
            _ => None,
        },
    };
    Ok(commit.cloned())
}

/// How a check's commit stands to the product's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Since {
    /// It is the product's commit.
    Head,
    /// It is an ancestor of the product's commit; the paths changed since.
    Changed(Vec<String>),
    /// It is no ancestor of the product's commit, or no commit it has.
    Apart,
}

/// What the effect crate read for `check`: the product's commit, each
/// trot flow named that has a check, and how each check's commit stands.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Seen {
    pub head: String,
    pub checks: BTreeMap<String, Check>,
    pub since: BTreeMap<String, Since>,
}

/// The demo items `coverage` holds to account: each `flow/` or `screen/`
/// item placed with a `to:`, with what its `to:` names.
fn covered(parity: &Parity) -> Vec<(&str, &[String])> {
    let mut covered = Vec::new();
    for (id, entry) in &parity.demo {
        if let Some(to) = entry.to.as_deref()
            && (id.starts_with("flow/") || id.starts_with("screen/"))
        {
            covered.push((id.as_str(), to));
        }
    }
    covered
}

/// The trot flows whose ledgers the effect crate reads: each `flow/<name>`
/// a demo flow's `to:` names.
pub fn to_read(parity: &Parity) -> BTreeSet<&str> {
    let mut flows = BTreeSet::new();
    for (id, to) in covered(parity) {
        if id.starts_with("flow/") {
            for name in to {
                if let Some(flow) = name.strip_prefix("flow/") {
                    flows.insert(flow);
                }
            }
        }
    }
    flows
}

/// Decides each demo flow and screen with a `to:`: verified, or declared
/// with what it lacks; and how many of each. `inert` is `[coverage]
/// inert`, globs that `Config::read` has parsed.
pub fn check(parity: &Parity, surface: &Surface, inert: &[String], seen: &Seen) -> Answer {
    let globs: Vec<_> = ALWAYS_INERT
        .iter()
        .copied()
        .chain(inert.iter().map(String::as_str))
        .filter_map(|glob| matcher(glob).ok())
        .collect();
    let mut items = Vec::new();
    for (id, to) in covered(parity) {
        let lacks = if id.starts_with("flow/") {
            flow_lacks(to, seen, &globs)
        } else {
            screen_lacks(to, surface)
        };
        let state = if lacks.is_empty() {
            State::Verified
        } else {
            State::Declared
        };
        items.push(Covered {
            item: id.to_owned(),
            state,
            lacks,
        });
    }
    let verified = items.iter().filter(|c| c.state == State::Verified).count();
    let declared = items.len().saturating_sub(verified);
    Answer::Coverage {
        commit: seen.head.clone(),
        verified,
        declared,
        items,
    }
}

/// What a flow's `to:` lacks: a trot flow, or for each it names, a check
/// that is current and green.
fn flow_lacks(to: &[String], seen: &Seen, inert: &[GlobMatcher]) -> Vec<Missing> {
    let flows: Vec<&str> = to.iter().filter_map(|n| n.strip_prefix("flow/")).collect();
    if flows.is_empty() {
        return vec![missing(
            Lack::NoWalk,
            "",
            String::from("its `to:` names no trot flow"),
            &format!(
                "write a trot flow under {FLOWS}/<name>/ that walks it on the product, and name it in its `to:` as `flow/<name>`"
            ),
        )];
    }
    let mut lacks = Vec::new();
    for flow in flows {
        let name = format!("flow/{flow}");
        let walk = format!(
            "run the trot flow {FLOWS}/{flow}/ on the product as it is now, and commit its ledger"
        );
        let check = seen.checks.get(flow).filter(|c| c.asserted > 0);
        let Some((check, commit)) = check.and_then(|c| Some((c, c.commit.as_deref()?))) else {
            lacks.push(missing(
                Lack::Unchecked,
                &name,
                format!("{name} has no check recorded"),
                &walk,
            ));
            continue;
        };
        if let Some(why) = old(commit, seen, inert) {
            lacks.push(missing(
                Lack::Old,
                &name,
                format!("{name} was last checked on {commit}: {why}"),
                &walk,
            ));
        }
        for text in &check.red {
            lacks.push(missing(
                Lack::Red,
                &name,
                format!("{name}'s last check failed {text}"),
                &format!("make the product pass it, then {walk}"),
            ));
        }
    }
    lacks
}

/// Why a check on `commit` is old, where it is: the product does not
/// descend from it, or paths no glob of `inert` matches changed since.
fn old(commit: &str, seen: &Seen, inert: &[GlobMatcher]) -> Option<String> {
    let paths = match seen.since.get(commit) {
        Some(Since::Head) => return None,
        Some(Since::Changed(paths)) => paths,
        Some(Since::Apart) | None => {
            return Some(format!(
                "the product's {} does not descend from it",
                seen.head
            ));
        }
    };
    let changed: Vec<&String> = paths
        .iter()
        .filter(|p| !inert.iter().any(|glob| glob.is_match(p)))
        .collect();
    let first = changed.first()?;
    Some(format!(
        "{} paths changed since, {first} first",
        changed.len()
    ))
}

/// What a screen's `to:` lacks: a screen, or each screen and identifier it
/// names that the app's inventory does not have.
fn screen_lacks(to: &[String], surface: &Surface) -> Vec<Missing> {
    let screens: Vec<&String> = to.iter().filter(|n| n.starts_with("screen/")).collect();
    let fix = "build the app so `agent-xcode inventory` lists the screen with each identifier its `to:` names";
    if screens.is_empty() {
        return vec![missing(
            Lack::NoWalk,
            "",
            String::from("its `to:` names no screen of the app"),
            fix,
        )];
    }
    let mut lacks = Vec::new();
    for name in screens {
        let screen = name.split_once('#').map_or(name.as_str(), |(s, _)| s);
        if !surface.items.contains(screen) {
            lacks.push(missing(
                Lack::NoScreen,
                name,
                format!("the app's inventory has no {screen}"),
                fix,
            ));
        } else if !surface.names.contains(name) {
            lacks.push(missing(
                Lack::NoIdentifier,
                name,
                format!("the app's inventory has {screen} without {name}"),
                fix,
            ));
        }
    }
    lacks
}

/// One lack.
fn missing(code: Lack, name: &str, message: String, fix: &str) -> Missing {
    Missing {
        code,
        name: name.to_owned(),
        message,
        fix: fix.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "1111111111111111111111111111111111111111";
    const OLD: &str = "2222222222222222222222222222222222222222";
    const ELSE: &str = "3333333333333333333333333333333333333333";

    /// The map: one flow walked by the trot flow `swap-meal`, one screen.
    const MAP: &str = "demo:\n  flow/swap:\n    to: [flow/swap-meal, screen/WeekPlan]\n  screen/plan:\n    to: [screen/WeekPlan#plan.row, endpoint/meal/list]\n  rule/servings:\n    later: product#1\n";

    fn surface() -> Surface {
        let mut surface = Surface::default();
        surface
            .add_app(r#"{"screens": [{"name": "WeekPlan", "identifiers": ["plan.row"]}]}"#)
            .unwrap();
        surface.add_flow("swap-meal");
        surface
    }

    fn meta(commit: &str) -> String {
        format!(
            r#"{{"lastChecked": {{"version": {{".": "{commit}"}}, "at": "2026-12-02T14:45:53Z"}}}}"#
        )
    }

    const GREEN: &str =
        r#"{"swapped": [{"ok": true, "text": "The row shows the new meal", "snapshots": []}]}"#;
    const RED: &str = r#"{"swapped": [{"ok": true, "text": "The row shows the new meal"}, {"ok": false, "text": "A message says it was swapped", "actual": "not found"}]}"#;

    /// What was seen: the trot flow `swap-meal` checked on `commit` with
    /// `evidence`, where it is given; `OLD` with `changed` since; `ELSE` apart.
    fn seen(check: Option<(&str, &str)>, changed: &[&str]) -> Seen {
        let mut seen = Seen {
            head: HEAD.to_owned(),
            ..Seen::default()
        };
        if let Some((commit, evidence)) = check {
            let check = Check::read(&meta(commit), Some(evidence)).unwrap();
            seen.checks.insert(String::from("swap-meal"), check);
        }
        seen.since.insert(HEAD.to_owned(), Since::Head);
        seen.since.insert(
            OLD.to_owned(),
            Since::Changed(changed.iter().map(|p| (*p).to_owned()).collect()),
        );
        seen.since.insert(ELSE.to_owned(), Since::Apart);
        seen
    }

    /// An item, its state and the codes of its lacks.
    type Decided = (String, State, Vec<Lack>);

    /// Each item's state and the codes of its lacks, and the two counts.
    fn decide(map: &str, inert: &[&str], seen: &Seen) -> (Vec<Decided>, usize, usize) {
        let inert: Vec<String> = inert.iter().map(|g| (*g).to_owned()).collect();
        let Answer::Coverage {
            items,
            verified,
            declared,
            ..
        } = check(&Parity::read(map).unwrap(), &surface(), &inert, seen)
        else {
            panic!("check answers coverage");
        };
        let items = items
            .into_iter()
            .map(|c| {
                (
                    c.item,
                    c.state,
                    c.lacks.into_iter().map(|l| l.code).collect(),
                )
            })
            .collect();
        (items, verified, declared)
    }

    /// The flow's state and the codes of its lacks.
    fn flow(seen: &Seen, inert: &[&str]) -> (State, Vec<Lack>) {
        let (items, _, _) = decide(MAP, inert, seen);
        let (_, state, lacks) = items.into_iter().next().unwrap();
        (state, lacks)
    }

    #[test]
    fn a_flow_checked_green_on_the_products_commit_is_verified() {
        let (items, verified, declared) = decide(MAP, &[], &seen(Some((HEAD, GREEN)), &[]));
        assert_eq!(
            items,
            [
                (String::from("flow/swap"), State::Verified, vec![]),
                (String::from("screen/plan"), State::Verified, vec![]),
            ]
        );
        assert_eq!((verified, declared), (2, 0));
    }

    #[test]
    fn a_flow_checked_on_an_older_commit_is_old_unless_only_inert_paths_changed() {
        let changed = ["server/src/meal.rs", "trot/flows/swap-meal/meta.json"];
        assert_eq!(
            flow(&seen(Some((OLD, GREEN)), &changed), &[]),
            (State::Declared, vec![Lack::Old])
        );
        assert_eq!(
            flow(&seen(Some((OLD, GREEN)), &changed), &["server/**"]),
            (State::Verified, vec![])
        );
        let inert = ["trot/flows/swap-meal/meta.json", "graduate/parity.yaml"];
        assert_eq!(
            flow(&seen(Some((OLD, GREEN)), &inert), &[]),
            (State::Verified, vec![])
        );
        assert_eq!(
            flow(&seen(Some((ELSE, GREEN)), &[]), &[]),
            (State::Declared, vec![Lack::Old])
        );
    }

    #[test]
    fn a_flow_whose_last_check_has_a_red_assertion_is_declared_naming_it() {
        let seen = seen(Some((HEAD, RED)), &[]);
        let Answer::Coverage { items, .. } =
            check(&Parity::read(MAP).unwrap(), &surface(), &[], &seen)
        else {
            panic!("check answers coverage");
        };
        let lacks = &items[0].lacks;
        assert_eq!(lacks.len(), 1, "{lacks:?}");
        assert_eq!(lacks[0].code, Lack::Red);
        assert!(
            lacks[0]
                .message
                .contains("swapped: A message says it was swapped"),
            "{}",
            lacks[0].message
        );
    }

    #[test]
    fn a_flow_with_no_check_or_no_trot_flow_is_declared() {
        assert_eq!(
            flow(&seen(None, &[]), &[]),
            (State::Declared, vec![Lack::Unchecked])
        );
        assert_eq!(
            flow(&seen(Some((HEAD, "{}")), &[]), &[]),
            (State::Declared, vec![Lack::Unchecked])
        );
        let mut unversioned = seen(None, &[]);
        unversioned.checks.insert(
            String::from("swap-meal"),
            Check::read("{}", Some(GREEN)).unwrap(),
        );
        assert_eq!(
            flow(&unversioned, &[]),
            (State::Declared, vec![Lack::Unchecked])
        );
        let map = MAP.replace("flow/swap-meal, ", "");
        let (items, _, _) = decide(&map, &[], &seen(Some((HEAD, GREEN)), &[]));
        assert_eq!(items[0].2, [Lack::NoWalk]);
    }

    #[test]
    fn a_screen_is_verified_once_the_app_has_it_and_each_identifier_named() {
        let seen = seen(Some((HEAD, GREEN)), &[]);
        let screen = |map: &str| decide(map, &[], &seen).0.remove(1).2;
        assert_eq!(
            screen(&MAP.replace("plan.row", "plan.gone")),
            [Lack::NoIdentifier]
        );
        assert_eq!(screen(&MAP.replace("WeekPlan#", "Gone#")), [Lack::NoScreen]);
        assert_eq!(
            screen(&MAP.replace("screen/WeekPlan#plan.row, ", "")),
            [Lack::NoWalk]
        );
    }

    #[test]
    fn the_flows_to_read_are_those_a_demo_flows_to_names() {
        let map = format!(
            "{MAP}  flow/other:\n    to: [flow/b, endpoint/x]\n  screen/x:\n    to: [flow/c]\n"
        );
        let parity = Parity::read(&map).unwrap();
        assert_eq!(
            to_read(&parity).into_iter().collect::<Vec<_>>(),
            ["b", "swap-meal"]
        );
    }

    #[test]
    fn a_ledger_that_does_not_read_says_why() {
        assert!(Check::read("{", None).unwrap_err().contains(META));
        let meta = meta(HEAD);
        for (evidence, says) in [
            ("[1]", "not a mapping"),
            (r#"{"a": 1}"#, "step a is not a list"),
            (r#"{"a": [{"text": "x"}]}"#, "has no `ok`"),
        ] {
            let why = Check::read(&meta, Some(evidence)).unwrap_err();
            assert!(why.contains(says), "{evidence}: {why}");
        }
        let one = Check::read(r#"{"lastChecked": {"version": "abc"}}"#, None).unwrap();
        assert_eq!(one.commit.as_deref(), Some("abc"));
    }

    #[test]
    fn declared_items_fail_nothing() {
        let answer = Answer::Coverage {
            commit: String::new(),
            verified: 0,
            declared: 1,
            items: vec![],
        };
        assert_eq!(answer.exit_code().get(), 0);
    }
}
