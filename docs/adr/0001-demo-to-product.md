# 0001 Demo to product: every item has one place, every file is cited or ignored

graduate takes a demo, built by someone without a developer's training to show an idea, to a product that ships (the first: iMealAgent, from the `imealagent/` of the demo repository `wangweixingsz/mealagent`). It borrows migr2qortex's model (inventory, parity map, task coverage, report) and neither depends on nor changes migr2qortex.

Felix decided it on 2026-12-04, in the control-centre session, taking the recommended answer to each question ("都是推荐"; "Q6 B，其他的按推荐").

## Decision

- **Accounted for, not equal.** A QOR migration's legacy is the reference the rebuild must match. A demo is not: the product differs from it on purpose. So graduate requires that every item has an account, never that the two sides give the same output.
- **Two inventories, two authors.** The demo's inventory is written by an agent, each item with its evidence, and checked by graduate. The product's surface is read by graduate alone: the server's endpoints from its agent-cli tool's `help openapi`, the app's screens from `agent-xcode inventory`.
- **Kinds.** An item is one of `screen`, `flow`, `endpoint`, `data`, `rule`, `integration`, `config`, named `<kind>/<name>`, so its kind has one home: its id.
- **One place each.** Every item, the surface's included, has exactly one place in the parity map. A demo item is `to:` surface items, `dropped:` with `adr:` the product's decision, or `later:` with an issue. A surface item no `to:` names is `added:` with `adr:`, or `later:`. The link between a demo item and a surface item is written once, on the demo item, so the surface side has `added:` where the demo side has `dropped:`.
- **No file left out.** Each file of the demo at its pinned commit is cited by some item's evidence or matched by an `ignore` glob with why. That, not a reviewer's memory, is what keeps an item from being missed.
- **Verified or declared.** A `flow`'s `to:` names, as `flow/<name>`, the trot flow that walks it on the product; it is verified once that flow passes on the product, declared until then.
- **Where the data lives.** In the product's repository, a monorepo of `server/`, `apps/` and `graduate/`; the demo is pinned by URL and commit in graduate/graduate.toml and checked out under .work/demo/<commit>/, which git ignores.
- **graduate files no issue.** Its gaps are answered by `next --all` as tasks for factorium's idle runs; the state of a `later:` issue is asked of factorium.

## Considered

- Requiring the same output on both sides, as migr2qortex's case runs do: rejected, the demo is no reference.
- A reviewer's sign-off for completeness instead of file coverage: rejected, it cannot be checked.
- Reading the demo's inventory from its code: rejected, a demo has no schema to read; an agent reads it and cites what it read.

## Undo

Delete `graduate/` from the product and this decision; the product loses its account of the demo, and nothing else reads it.
