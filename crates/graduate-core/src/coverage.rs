//! What `graduate coverage` decides: which demo flows and screens the
//! product's `to:` is verified for, and what each declared one lacks. A
//! flow is verified by the trot flows its `to:` names, each last replayed
//! green on the product as it is; a screen by the app's inventory holding
//! the screens and identifiers its `to:` names. The effect crate reads the
//! trot-cli ledger and asks git how each replay's commit stands to the
//! product's; this module only decides.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    Answer,
    inventory::matcher,
    json,
    parity::Parity,
    surface::{FLOWS, Surface, whole},
};
use globset::GlobMatcher;
use serde::{Deserialize, Serialize};

/// What a product's change since a replay never makes it old: the
/// flows of trot-cli's ledger and graduate's own files, beside `[coverage] inert`.
pub const ALWAYS_INERT: [&str; 2] = ["qa/flows/**", "graduate/**"];
/// The file of a trot flow that records its last replay.
pub const REPLAY: &str = "replay.json";
/// The verdict of a replay whose every assertion held.
const GREEN: &str = "green";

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
    /// A trot flow named has no replay recorded: no `replay.json`.
    Unchecked,
    /// A trot flow's last replay ran on a commit the product has moved past, by a change outside the inert paths, or on one it does not have.
    Old,
    /// A trot flow's last replay was not `green`: the message has its verdict (`red`, `cutoff` or `setup-failed`) and each finding that failed.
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

/// A trot flow's last replay, as `trot-cli replay` records it: the product's
/// commit it ran on, its verdict, and the id of each finding it saw fail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub commit: String,
    /// The paths changed from `commit` to the product's commit, which the
    /// effect crate sets: `None` where the product does not descend from it.
    pub since: Option<Vec<String>>,
    pub verdict: String,
    pub failed: Vec<String>,
}

impl Replay {
    /// Reads a flow's `replay.json` (`trot-cli help ledger`). A finding the
    /// last replay did not assert keeps the result of an earlier one, on
    /// that one's commit: it is not among `failed`. What does not read so is
    /// the reason why.
    pub fn read(text: &str) -> Result<Replay, String> {
        let record = json(text).map_err(|why| format!("{REPLAY} does not read: {why}"))?;
        if record["kind"].as_str() != Some("trot-cli.replay")
            || record["version"].as_i64() != Some(1)
        {
            return Err(format!(
                "{REPLAY} is not of kind `trot-cli.replay`, version 1"
            ));
        }
        let field = |name: &str| match record[name].as_str() {
            Some(text) => Ok(text.to_owned()),
            None => Err(format!("{REPLAY} has no string `{name}`")),
        };
        let commit = field("commit")?;
        let verdict = field("verdict")?;
        let Some(findings) = record["findings"].as_vec() else {
            return Err(format!("{REPLAY} has no list `findings`"));
        };
        let mut failed = Vec::new();
        for finding in findings {
            let Some(id) = finding["id"].as_str() else {
                return Err(format!("{REPLAY}: a finding has no string `id`"));
            };
            if finding["result"].as_str() == Some("failed")
                && finding["commit"].as_str() == Some(commit.as_str())
            {
                failed.push(id.to_owned());
            }
        }
        Ok(Replay {
            commit,
            since: None,
            verdict,
            failed,
        })
    }
}

/// What the effect crate read for `check`: the product's commit, and each
/// trot flow named that has a replay recorded.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Seen {
    pub head: String,
    pub replays: BTreeMap<String, Replay>,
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
            flows.extend(trot_flows(to));
        }
    }
    flows
}

/// The trot flows a `to:` names, each `flow/<name>` as its name.
fn trot_flows(to: &[String]) -> Vec<&str> {
    let mut flows = Vec::new();
    for name in to {
        if let Some(flow) = name.strip_prefix("flow/") {
            flows.push(flow);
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

/// What a flow's `to:` lacks: a trot flow, or for each it names, a replay
/// that is current and green.
fn flow_lacks(to: &[String], seen: &Seen, inert: &[GlobMatcher]) -> Vec<Missing> {
    let flows = trot_flows(to);
    if flows.is_empty() {
        return vec![missing(
            Lack::NoWalk,
            "",
            String::from("its `to:` names no trot flow"),
            &format!(
                "record a flow that walks it on the product with trot-cli (`trot-cli explore --help`), under {FLOWS}/<name>/, and name it in its `to:` as `flow/<name>`"
            ),
        )];
    }
    let mut lacks = Vec::new();
    for flow in flows {
        let name = format!("flow/{flow}");
        let walk = format!(
            "run `trot-cli replay --flow {flow}` on the product as it is now, and commit {FLOWS}/{flow}/{REPLAY}"
        );
        let Some(replay) = seen.replays.get(flow) else {
            lacks.push(missing(
                Lack::Unchecked,
                &name,
                format!("{name} has no replay recorded"),
                &format!(
                    "explore it where it has no script yet (`trot-cli explore --help`), then {walk}"
                ),
            ));
            continue;
        };
        if let Some(why) = old(replay, &seen.head, inert) {
            lacks.push(missing(
                Lack::Old,
                &name,
                format!("{name} was last replayed on {}: {why}", replay.commit),
                &walk,
            ));
        }
        if replay.verdict != GREEN {
            let mut message = format!("{name}'s last replay was {}", replay.verdict);
            if !replay.failed.is_empty() {
                message.push_str(&format!(", failing {}", replay.failed.join(", ")));
            }
            lacks.push(missing(
                Lack::Red,
                &name,
                message,
                &format!("make the product pass it, then {walk}"),
            ));
        }
    }
    lacks
}

/// Why `replay` is old, where it is: the product does not
/// descend from it, or paths no glob of `inert` matches changed since.
fn old(replay: &Replay, head: &str, inert: &[GlobMatcher]) -> Option<String> {
    let Some(paths) = &replay.since else {
        return Some(format!("the product's {head} does not descend from it"));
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
        let screen = whole(name);
        if !surface.items().contains(screen) {
            lacks.push(missing(
                Lack::NoScreen,
                name,
                format!("the app's inventory has no {screen}"),
                fix,
            ));
        } else if !surface.has(name) {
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

    /// The replay record `trot-cli help ledger` (0.1.5) shows, as it prints
    /// it: verdict `red`, its finding `cart-total` failed.
    const RECORD: &str = include_str!("../testdata/trot-cli-replay.json");

    /// `RECORD` on `commit`, with `verdict`; its finding passed where green.
    fn record(commit: &str, verdict: &str) -> String {
        let record = RECORD
            .replace("<sha>", commit)
            .replace(r#""verdict": "red""#, &format!(r#""verdict": "{verdict}""#));
        match verdict {
            GREEN => record.replace(r#""result": "failed""#, r#""result": "passed""#),
            _ => record,
        }
    }

    /// What was seen: the trot flow `swap-meal` replayed on a commit with a
    /// verdict, where given; `OLD` with `changed` since; `ELSE` apart.
    fn seen(replay: Option<(&str, &str)>, changed: &[&str]) -> Seen {
        let mut seen = Seen {
            head: HEAD.to_owned(),
            ..Seen::default()
        };
        if let Some((commit, verdict)) = replay {
            let mut replay = Replay::read(&record(commit, verdict)).unwrap();
            replay.since = match commit {
                HEAD => Some(Vec::new()),
                OLD => Some(changed.iter().map(|p| (*p).to_owned()).collect()),
                _ => None,
            };
            seen.replays.insert(String::from("swap-meal"), replay);
        }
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
    fn a_flow_replayed_green_on_the_products_commit_is_verified() {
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
    fn a_flow_replayed_on_an_older_commit_is_old_unless_only_inert_paths_changed() {
        let changed = ["server/src/meal.rs", "qa/flows/swap-meal/replay.json"];
        assert_eq!(
            flow(&seen(Some((OLD, GREEN)), &changed), &[]),
            (State::Declared, vec![Lack::Old])
        );
        assert_eq!(
            flow(&seen(Some((OLD, GREEN)), &changed), &["server/**"]),
            (State::Verified, vec![])
        );
        // What starts the product is the product's, not a replay's.
        assert_eq!(
            flow(&seen(Some((OLD, GREEN)), &["qa/up.sh"]), &[]),
            (State::Declared, vec![Lack::Old])
        );
        let inert = ["qa/flows/swap-meal/replay.json", "graduate/parity.yaml"];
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
    fn a_flow_whose_last_replay_is_not_green_is_red_naming_what_failed() {
        let red = |seen: &Seen| {
            let Answer::Coverage { mut items, .. } =
                check(&Parity::read(MAP).unwrap(), &surface(), &[], seen)
            else {
                panic!("check answers coverage");
            };
            let lacks = items.remove(0).lacks;
            assert_eq!(lacks.len(), 1, "{lacks:?}");
            assert_eq!(lacks[0].code, Lack::Red);
            assert!(
                lacks[0].fix.contains("`trot-cli replay --flow swap-meal`"),
                "{}",
                lacks[0].fix
            );
            lacks[0].message.clone()
        };
        assert_eq!(
            red(&seen(Some((HEAD, "red")), &[])),
            "flow/swap-meal's last replay was red, failing cart-total"
        );
        // Cut off before it asserted the finding, which an earlier replay,
        // on another commit, saw fail.
        let cutoff = record(HEAD, "cutoff").replace(
            &format!(r#""result": "failed", "commit": "{HEAD}""#),
            &format!(r#""result": "failed", "commit": "{OLD}""#),
        );
        let mut replay = Replay::read(&cutoff).unwrap();
        replay.since = Some(Vec::new());
        let mut seen = seen(None, &[]);
        seen.replays.insert(String::from("swap-meal"), replay);
        assert_eq!(red(&seen), "flow/swap-meal's last replay was cutoff");
    }

    #[test]
    fn a_flow_with_no_replay_or_no_trot_flow_is_declared() {
        assert_eq!(
            flow(&seen(None, &[]), &[]),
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
    fn a_replay_record_that_does_not_read_says_why() {
        assert!(Replay::read("{").unwrap_err().contains(REPLAY));
        for (from, to, says) in [
            ("trot-cli.replay", "trot-cli.trial", "not of kind"),
            (r#""version": 1"#, r#""version": 2"#, "not of kind"),
            (r#""verdict": "red""#, r#""verdict": 1"#, "`verdict`"),
            (r#""findings""#, r#""found""#, "`findings`"),
            (r#""id""#, r#""name""#, "`id`"),
        ] {
            let why = Replay::read(&RECORD.replacen(from, to, 1)).unwrap_err();
            assert!(why.contains(says), "{to}: {why}");
        }
        let why = Replay::read(&RECORD.replace(r#""commit""#, r#""at""#)).unwrap_err();
        assert!(why.contains("`commit`"), "{why}");
    }

    /// The record `graduate coverage --help` shows: a finding this replay
    /// did not assert, its `result` null, is not named as failing.
    #[test]
    fn a_finding_not_asserted_is_not_named_failing() {
        let text = r#"{"kind": "trot-cli.replay", "version": 1, "commit": "<sha>", "verdict": "red", "findings": [{"id": "cart-total", "result": "failed", "commit": "<sha>"}, {"id": "swap-said", "result": null, "commit": null}]}"#;
        let replay = Replay::read(text).unwrap();
        assert_eq!(replay.verdict, "red");
        assert_eq!(replay.failed, vec![String::from("cart-total")]);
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
