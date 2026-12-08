# 0003 `init` answers no `undo`: the product's git takes it back

agent-cli's [state](https://github.com/sunfmin/agent-cli) rule, as `agent-cli doctor` reads it since agent-cli v0.1.25, asks every write that answers `changed` to answer `undo` beside it, command lines of the tool itself that put the world back, or `"undo": null` with `irreversible`. graduate has one write, `init`, and answers neither.

## Decision

- **A departure from `state`, declared.** `agent-cli.toml` declares `[[departure]] rule = "state"`, naming this decision; `agent-cli doctor` then reads it as no drift.
- **The product's git is the undo.** `init` writes only files that are absent (the product's graduate.toml, the empty inventory, parity map and ignore list) and adds one line to `.gitignore`, all in the product's repository and uncommitted until someone commits them, so `git status` shows each and `git clean` / `git checkout` takes it back. It never rewrites a file that exists: a graduate.toml that pins another demo is refused.
- **The checkout is no state.** The demo it clones goes under `.work/`, which that `.gitignore` line keeps out of git; it is fetched again from the pin whenever it is missing, so removing it loses nothing.
- **Not irreversible.** `init` sends nothing out and deletes nothing it holds no copy of, so `"undo": null` with `irreversible` would be false.
- **What else goes quiet.** The departure silences `state` whole: `agent-cli doctor` no longer answers a tool without `--dry-run`, which `init` takes, nor a write graduate gains later that answers no `undo`. Such a write answers one, or decides here why not.

## Considered

- A graduate command that removes what `init` wrote, for `undo` to name: rejected for now, it would be a second write, with its own dry run and undo, to take back what git already takes back.

## Undo

Delete the `[[departure]]` from `agent-cli.toml` and this decision; `agent-cli doctor` then reports `state` again, to be answered by an `undo` on `init`.
