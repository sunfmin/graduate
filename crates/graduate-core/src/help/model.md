graduate holds a product to account for a demo: every item of the demo, and every item of the product, has exactly one place, and every file of the demo is cited or ignored.

A **demo** is what someone without a developer's training built to show an idea: it runs, but it is no standard to match. The **product** is what ships, built on purpose to differ from it. So graduate never asks that the two give the same output; it asks that each thing the demo does is answered for: taken over, dropped by a decision, or owed by an issue.

## The product's repository

The product is one repository, a monorepo: its server under `server/`, its apps under `apps/`, and graduate's files under `graduate/`. Every graduate command runs in it (`--dir`, the current directory by default). The demo is not in it: `{const:CONFIG}` pins the demo's git URL and one commit, and `graduate init` checks that commit out under `{const:CHECKOUTS}/<commit>/`, which git ignores and nothing commits.

## Items

An **item** is one thing a side does, named `<kind>/<name>`. Its **kind** is one of:

{table:kind}

The demo's items are its **inventory**, `{const:INVENTORY}`. An agent writes it, reading the demo at its commit, and gives each item its **evidence**: the files, or lines of them, that show the item, or a file in the product's flow ledger that shows the item. `graduate inventory check` checks that each cited file exists at the commit and each cited line within it.

The product's items are its **surface**. graduate reads it, never an agent: its endpoints from the server's own `help openapi`, its screens from the app's `agent-xcode inventory`, its flows from the product's flow ledger, `{const:FLOWS}/`. Each **trot flow** is a flow test. See `graduate coverage --help` for the format of its replay.

## Every item has one place

The **parity map**, `{const:PARITY}`, gives each item exactly one place:

- A demo item is `to:` the surface items that do it in the product; or `dropped:`, why, with `adr:` the product's decision record that decided it; or `later:`, the issue that brings it.
- A surface item that no demo item's `to:` names is `added:`, why, with `adr:` the decision that added it; or `later:`, the issue that settles it.

An item with no place, or with two, is a **gap**. So is a `to:` naming a surface item the product no longer has, an `adr:` naming no file of the product, and a `later:` whose issue is closed: once it closes, the item takes its real place. `graduate parity` finds each.

## The catalog

What a product needs that its demo never had (sign-in, payment, operations, backups, store review) is graduate's own [catalog](help:catalog): each entry is answered as a demo item is, and one left unanswered is a gap.

## No file is left out

Every file of the demo at its commit is either cited by some item's evidence or matched by `{const:IGNORE}`, a glob with why. A file neither cites nor ignores is a gap: the inventory missed something, or the file is noise to say why of.

## Verified or declared

A `to:` names what exists, not what works. A `flow`'s `to:` is **verified** when each trot flow it names, as `flow/<name>`, was last replayed green on the product as it is now; a `screen`'s when the app's inventory has each screen and identifier it names. Until then it is **declared**. A declared item fails nothing: `graduate coverage` counts it, and lists it with what it lacks and the walk that would verify it.

## Who acts

`graduate next --plan` lists the gaps. `graduate parity --plan` lists work owed by open GitHub issues. The director can pass either plan to `ringmaster plan`. graduate never starts workers or files issues. `graduate report` writes the whole account on one page.
