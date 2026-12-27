# graduate

graduate holds a product to account for the demo it graduates from: each thing the demo does is taken over, dropped by a decision, or owed by an issue.

## Language

**demo**:
What someone without a developer's training built to show an idea, pinned to one commit of its repository. It runs, but it is no reference.
_Avoid_: prototype, legacy, source

**product**:
What ships: one repository holding `server/`, `apps/` and `graduate/`, built on purpose to differ from the demo.
_Avoid_: rebuild, target

**item**:
One thing a side does, named `<kind>/<name>`: what the parity map gives a place.
_Avoid_: feature, capability

**kind**:
What an item is: `screen`, `flow`, `endpoint`, `data`, `rule`, `integration` or `config`, the part of its name before `/`.
_Avoid_: type, category

**evidence**:
The files of the demo, or lines of them, that show an item, cited in the inventory; or a file in the product's flow ledger that shows the item.

**trot flow**:
A flow test under `qa/flows/<name>/` in the product, named `flow/<name>` on its surface. Its last replay is recorded in replay.json.

**inventory**:
The demo's items, each with its evidence, in graduate/inventory/demo.yaml; an agent writes it.

**ignore**:
A glob of demo files that no item cites, with why, in graduate/ignore.yaml.

**surface**:
The product's items, read by graduate from the product itself, never written by hand.
_Avoid_: catalog, product inventory

**part**:
What a `to:` may name inside something of the surface, as `<item>#<part>`: a field of its data, an identifier of a screen. A part needs no place of its own.

**catalog**:
What every product needs before it ships, whatever its demo did, compiled into graduate with a version: each entry `<domain>/<name>` with why and how it counts as done. A product answers each entry as it answers a demo item.
_Avoid_: checklist, requirements

**parity map**:
graduate/parity.yaml: each item's one place, `to:`, `dropped:` or `added:` with `adr:`, or `later:` with an open GitHub issue.

**gap**:
What graduate finds unaccounted for: an item with no place or two, a place that names nothing, or a demo file neither cited nor ignored.
_Avoid_: finding, diff

**verified / declared**:
A flow's `to:` is verified once each trot flow it names was last replayed green on the product as it is now, a screen's once the app's inventory has each screen and identifier it names; declared until then. `graduate coverage` answers which.

**task**:
One change that can land on its own. `graduate next` gives the evidence, steps and acceptance criteria for each gap.
_Avoid_: ticket, todo
