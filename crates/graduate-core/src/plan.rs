//! Ringmaster plans for gaps and for work owed by open GitHub issues.

use std::collections::BTreeMap;

use crate::{
    config::{CONFIG, PARITY},
    next::{Task, TaskKind},
    parity::{Issue, Parity, Seen, State, TRACKER},
    surface::FLOWS,
};

/// Keep a file name or finding from starting another header or task.
fn line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

fn header(index: usize, kind: &str, files: &str) -> String {
    let number = index.saturating_add(1);
    format!("=== graduate-{kind}-{number}\nfiles: {files}\nkind: {kind}\n\n")
}

/// Every task in the order of `graduate next --all`.
pub fn gaps(tasks: &[Task]) -> String {
    let mut plan = String::new();
    for (index, task) in tasks.iter().enumerate() {
        let kind = match task.kind {
            TaskKind::Uncovered => "uncovered",
            TaskKind::Unplaced => "unplaced",
            TaskKind::Declared => "declared",
            TaskKind::ClosedLater => "closed-later",
        };
        // A flow directory can contain a comma, the files header's separator.
        let files = task
            .files
            .iter()
            .map(|file| {
                if file.contains([',', '\r', '\n']) {
                    FLOWS
                } else {
                    file.as_str()
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        plan.push_str(&header(index, kind, &files));
        plan.push_str(&format!(
            "Read `graduate help formats`, `{CONFIG}` and {files} first.\nYour task is to {}.\n",
            line(&task.summary)
        ));
        for finding in &task.evidence {
            plan.push_str(&format!("- {}\n", line(finding)));
        }
        plan.push_str(&format!(
            "To do this, {}.\nDone when {}.\n\n",
            line(&task.steps),
            line(&task.accept)
        ));
    }
    plan
}

/// One task per open issue, even when it covers several sides of the map.
pub fn owed(map: &Parity, seen: &Seen) -> String {
    let mut items = BTreeMap::<Issue, Vec<String>>::new();
    for (side, (id, entry)) in map.entries() {
        if let Some(issue) = entry.later.as_deref().and_then(Issue::parse)
            && seen.issues.get(&issue) == Some(&State::Open)
        {
            items
                .entry(issue)
                .or_default()
                .push(format!("{} `{}`", side.key(), line(id)));
        }
    }
    let mut plan = String::new();
    for (index, (issue, ids)) in items.into_iter().enumerate() {
        let repo = issue
            .repo()
            .map(|r| format!(" --repo {r}"))
            .unwrap_or_default();
        plan.push_str(&header(index, "owed", PARITY));
        plan.push_str(&format!(
            "Read `{TRACKER} issue view {}{repo}` and `{PARITY}` first.\n\
             Complete the work in {issue} for {}. Test the change and replace each `later:` with its actual place as `graduate help formats` describes.\n\
             Done when the issue's acceptance criteria are met and `graduate parity` reports no finding for these items.\n\n",
            issue.number,
            ids.join(", ")
        ));
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_or_finding_cannot_add_files_headers_or_tasks() {
        let plan = gaps(&[Task {
            kind: TaskKind::Declared,
            summary: "walk a flow".into(),
            files: vec!["qa/flows/a,b\nengine: other/".into()],
            evidence: vec!["a finding\r\n=== unexpected".into()],
            steps: "replay the flow".into(),
            accept: "it passes".into(),
        }]);
        let (head, body) = plan.split_once("\n\n").unwrap();
        assert_eq!(
            head,
            "=== graduate-declared-1\nfiles: qa/flows\nkind: declared"
        );
        assert!(body.contains("a finding") && !body.contains("\n=== "));
    }
}
