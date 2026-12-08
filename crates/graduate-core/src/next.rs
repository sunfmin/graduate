//! What `graduate next` decides: each gap of a product's account as a task,
//! in the form factorium's idle runs file. graduate never files one itself.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    Answer, catalog,
    config::{IGNORE, INVENTORY, PARITY},
    coverage, inventory, parity,
    report::{Account, kind},
    surface::FLOWS,
};

/// What a task is for.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, agent_help::Help,
)]
#[serde(rename_all = "kebab-case")]
pub enum TaskKind {
    /// Demo files of one directory neither cited nor ignored: inventory them.
    Uncovered,
    /// Items of one kind (or the catalog's entries) `graduate parity` finds a gap in, but a closed `later:`: give each its place.
    Unplaced,
    /// A demo flow whose `to:` is declared, not verified: record its trot flow and replay it green.
    Declared,
    /// An item whose `later:` issue is closed: change it to `to:` or `dropped:`.
    ClosedLater,
}

impl TaskKind {
    /// Every kind, in the order tasks are answered.
    pub const ALL: [TaskKind; 4] = [
        TaskKind::Uncovered,
        TaskKind::Unplaced,
        TaskKind::Declared,
        TaskKind::ClosedLater,
    ];
}

/// One change that lands alone: what it is for, what it touches, the
/// findings it answers, how to do it and how to know it is done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub kind: TaskKind,
    pub summary: String,
    pub files: Vec<String>,
    pub evidence: Vec<String>,
    pub steps: String,
    pub accept: String,
}

/// Every gap of `account` as a task, kind by kind in `TaskKind::ALL`'s
/// order.
pub fn tasks(account: &Account) -> Vec<Task> {
    let mut tasks = uncovered(account.file_findings());
    tasks.extend(unplaced(account.gaps()));
    tasks.extend(declared(account.covered()));
    tasks.extend(closed(account.gaps()));
    tasks
}

/// `next`'s answer: every task with `all`, else the first; how many of
/// each kind; and what to do. `by` is the graduate that answers.
pub fn answer(tasks: Vec<Task>, all: bool, by: String) -> Answer {
    let mut counts = BTreeMap::new();
    for kind in TaskKind::ALL {
        counts.insert(kind, tasks.iter().filter(|t| t.kind == kind).count());
    }
    let next = String::from(if tasks.is_empty() {
        "nothing to do: graduate finds no gap"
    } else {
        "do each task by its steps, then check its accept and commit"
    });
    if all {
        Answer::NextAll {
            by,
            tasks,
            counts,
            next,
        }
    } else {
        Answer::Next {
            by,
            task: tasks.into_iter().next(),
            counts,
            next,
        }
    }
}

/// A task of each directory with uncovered files.
fn uncovered(findings: &[inventory::Found]) -> Vec<Task> {
    let mut dirs: BTreeMap<&str, Vec<&inventory::Found>> = BTreeMap::new();
    for found in findings {
        if found.code == inventory::Flaw::Uncovered
            && let Some(file) = found.file.as_deref()
        {
            let dir = file.rsplit_once('/').map_or(".", |(dir, _)| dir);
            dirs.entry(dir).or_default().push(found);
        }
    }
    dirs.into_iter()
        .map(|(dir, found)| Task {
            kind: TaskKind::Uncovered,
            summary: format!(
                "inventory the {} demo files of {dir}/ that are neither cited nor ignored",
                found.len()
            ),
            files: vec![INVENTORY.to_owned(), IGNORE.to_owned()],
            evidence: found.iter().map(|f| f.message.clone()).collect(),
            steps: format!(
                "read each file in the demo's checkout; cite it, or lines of it, in an item's evidence in {INVENTORY} (a new item where it shows one the inventory lacks), or ignore it with why in {IGNORE}; run `graduate inventory check` and commit"
            ),
            accept: format!("`graduate inventory check` finds no file of {dir}/ uncovered"),
        })
        .collect()
}

/// A task of each kind (the catalog's entries as one) with a gap but a
/// closed `later:`.
fn unplaced(findings: &[parity::Found]) -> Vec<Task> {
    let mut kinds: BTreeMap<&str, Vec<&parity::Found>> = BTreeMap::new();
    for found in findings {
        if found.code != parity::Flaw::ClosedLater {
            let group = if catalog::ENTRIES.iter().any(|e| e.id == found.item) {
                "catalog"
            } else {
                kind(&found.item)
            };
            kinds.entry(group).or_default().push(found);
        }
    }
    kinds
        .into_iter()
        .map(|(kind, found)| {
            let what = if kind == "catalog" {
                String::from("catalog entries")
            } else {
                format!("{kind} items")
            };
            Task {
                kind: TaskKind::Unplaced,
                summary: format!("give the {} {what} `graduate parity` finds a gap in their place", found.len()),
                files: vec![PARITY.to_owned()],
                evidence: found.iter().map(|f| format!("{}: {}", f.message, f.fix)).collect(),
                steps: format!(
                    "for each finding, do its fix in {PARITY}: `to:` what the product has, `dropped:` (`added:` for a surface item) with `adr:` a decision record, or `later:` an issue; run `graduate parity` and commit"
                ),
                accept: format!("`graduate parity` answers no finding about these {what}, but a closed `later:`"),
            }
        })
        .collect()
}

/// A task of each declared demo flow.
fn declared(items: &[coverage::Covered]) -> Vec<Task> {
    let mut tasks = Vec::new();
    for c in items {
        if c.state != coverage::State::Declared || kind(&c.item) != "flow" {
            continue;
        }
        let mut files = Vec::new();
        for lack in &c.lacks {
            let file = match lack.name.strip_prefix("flow/") {
                Some(flow) => format!("{FLOWS}/{flow}/"),
                None => PARITY.to_owned(),
            };
            if !files.contains(&file) {
                files.push(file);
            }
        }
        let fixes: Vec<_> = c.lacks.iter().map(|l| l.fix.as_str()).collect();
        tasks.push(Task {
            kind: TaskKind::Declared,
            summary: format!(
                "record the trot flow that walks {} and replay it green on the product",
                c.item
            ),
            files,
            evidence: c.lacks.iter().map(|l| l.message.clone()).collect(),
            steps: format!(
                "{}; then run `graduate coverage` and commit",
                fixes.join("; ")
            ),
            accept: format!("`graduate coverage` answers {} verified", c.item),
        });
    }
    tasks
}

/// A task of each item whose `later:` issue is closed.
fn closed(findings: &[parity::Found]) -> Vec<Task> {
    let mut tasks = Vec::new();
    for f in findings {
        if f.code != parity::Flaw::ClosedLater {
            continue;
        }
        tasks.push(Task {
            kind: TaskKind::ClosedLater,
            summary: format!("give {} its real place: {}", f.item, f.message),
            files: vec![PARITY.to_owned()],
            evidence: vec![f.message.clone()],
            steps: format!(
                "change its `later:` in {PARITY} to `to:` what the product has now, or `dropped:` (`added:` for a surface item) with `adr:` the decision record; run `graduate parity` and commit"
            ),
            accept: format!("`graduate parity` answers no closed_later of {}", f.item),
        });
    }
    tasks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gap(code: parity::Flaw, item: &str) -> parity::Found {
        parity::Found {
            code,
            item: item.to_owned(),
            message: format!("{item} m"),
            fix: String::from("f"),
        }
    }

    #[test]
    fn gaps_group_by_kind_and_a_closed_later_is_its_own_task() {
        let catalog = catalog::ENTRIES.first().map(|e| e.id.to_string()).unwrap();
        let found = [
            gap(parity::Flaw::NoPlace, "screen/a"),
            gap(parity::Flaw::Stale, "screen/b"),
            gap(parity::Flaw::ClosedLater, "screen/c"),
            gap(parity::Flaw::NoPlace, &catalog),
        ];
        let summaries: Vec<_> = unplaced(&found).into_iter().map(|t| t.summary).collect();
        assert_eq!(
            summaries,
            [
                "give the 1 catalog entries `graduate parity` finds a gap in their place",
                "give the 2 screen items `graduate parity` finds a gap in their place"
            ]
        );
        let tasks: Vec<_> = unplaced(&found)
            .into_iter()
            .chain(closed(&found))
            .map(|t| (t.kind, t.evidence.len()))
            .collect();
        assert_eq!(
            tasks,
            [
                (TaskKind::Unplaced, 1),
                (TaskKind::Unplaced, 2),
                (TaskKind::ClosedLater, 1)
            ]
        );
    }

    #[test]
    fn uncovered_files_group_by_directory() {
        let file = |path: &str| inventory::Found {
            code: inventory::Flaw::Uncovered,
            item: None,
            file: Some(path.to_owned()),
            message: format!("{path} is neither cited nor ignored"),
            fix: String::new(),
        };
        let tasks = uncovered(&[file("a.md"), file("ui/x.swift"), file("ui/y.swift")]);
        let summaries: Vec<_> = tasks.iter().map(|t| t.summary.as_str()).collect();
        assert_eq!(
            summaries,
            [
                "inventory the 1 demo files of ./ that are neither cited nor ignored",
                "inventory the 2 demo files of ui/ that are neither cited nor ignored"
            ]
        );
    }

    #[test]
    fn a_declared_flow_names_each_file_its_lacks_touch_once() {
        let lack = |name: &str| coverage::Missing {
            code: coverage::Lack::Unchecked,
            name: name.to_owned(),
            message: format!("{name} m"),
            fix: String::from("f"),
        };
        let flow = coverage::Covered {
            item: String::from("flow/plan"),
            state: coverage::State::Declared,
            lacks: vec![lack("flow/plan"), lack("flow/plan"), lack("screen/x")],
        };
        let files: Vec<_> = declared(&[flow]).into_iter().map(|t| t.files).collect();
        assert_eq!(files, [vec![format!("{FLOWS}/plan/"), PARITY.to_owned()]]);
    }

    #[test]
    fn no_task_answers_nothing_to_do() {
        let Answer::NextAll { tasks, counts, .. } = answer(Vec::new(), true, String::new()) else {
            panic!("not next --all's answer");
        };
        assert!(tasks.is_empty());
        assert_eq!(counts.values().sum::<usize>(), 0);
    }
}
