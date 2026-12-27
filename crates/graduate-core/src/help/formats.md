graduate keeps four files in the product's `graduate/` directory, each written by hand or by an agent and read by graduate, as the examples below show.

`graduate init` writes each one that is absent, the last three empty. What the files mean is [the model](help:model). Paths in them are relative to the demo's top (evidence, ignore) or the product's (`adr:`).

## `{const:CONFIG}`

Pins the demo: its git URL and one commit, in full. Only `init` writes `[demo]`; to move the pin, edit it. `[catalog] version`, absent until the product answers [the catalog](help:catalog), is the catalog version it has answered: raise it once the new entries are answered. `[surface]` names the commands that answer the product's surface, run in its top by `graduate parity`: `server`, the server's OpenAPI document, and `app`, the app's inventory; each absent until the product has it. `[coverage] inert`, absent until wanted, lists the globs of paths whose change since a trot flow's replay leaves the replay current, beside `{const:ALWAYS_INERT}` (`graduate coverage --help`).

```toml
[demo]
url = "https://github.com/someone/mealdemo"
commit = "0123456789abcdef0123456789abcdef01234567"

[catalog]
version = 1

[surface]
server = "server/target/release/mealserver help openapi"
app = "agent-xcode inventory"

[coverage]
inert = ["docs/**"]
```

## `{const:INVENTORY}`

The demo's items. Each has its `id`, `<kind>/<name>`, what it does in a sentence, and its evidence: a file of the demo, or lines of it as `<file>:<line>` or `<file>:<from>-<to>`, or `trot: <path>`, a file of the product's trot-cli ledger, its path from the product's top under `{const:FLOWS}/`.

```yaml
items:
  - id: screen/meal-plan
    what: The week's meals, a row a day; a tap swaps a meal.
    evidence:
      - ios/MealPlanView.swift
  - id: rule/servings
    what: Each recipe is scaled to the household's size.
    evidence:
      - ios/Recipe.swift:40-72
  - id: flow/swap-meal
    what: A tap on a meal offers three others; picking one swaps it.
    evidence:
      - ios/MealPlanView.swift:88-130
      - trot: {const:FLOWS}/swap-meal/flow.json
```

## `{const:PARITY}`

Where each item goes: under `demo:` each demo item, under `product:` each surface item no `to:` names, under `catalog:` each entry of [the catalog](help:catalog). An entry has exactly one of `to:`, `dropped:` with `adr:`, `added:` with `adr:` (product items only), and `later:` with an open GitHub issue as `owner/repo#number` or its `https://github.com/owner/repo/issues/number` URL. A `to:` names the surface as `graduate parity --help` lists it. A `flow`'s `to:` also names, as `flow/<name>`, the trot flow under `{const:FLOWS}/<name>/` that walks it on the product, which `graduate coverage` holds it to.

```yaml
demo:
  screen/meal-plan:
    to: [screen/WeekPlan, endpoint/listMeals]
  flow/swap-meal:
    to: [screen/WeekPlan, endpoint/swapMeal, flow/swap-meal]
  rule/servings:
    dropped: Recipes are scaled on the server from the household record.
    adr: docs/adr/0004-servings-on-server.md
  integration/push:
    later: someone/mealproduct#12
  endpoint/status:
    to: [endpoint/healthz]
product:
  endpoint/exportPlan:
    added: Households asked to print the week.
    adr: docs/adr/0002-export-plan.md
catalog:
  account/apple:
    to: [screen/SignIn#apple]
```

Older `checkout#number` references resolve in the product's GitHub repository. Replace them with qualified references to avoid docfit's `local_ref` finding. Once the map uses qualified references throughout, remove this old exception from `docfit.toml` if present.

```toml
ignore = ["graduate/parity.yaml"]
```

## `{const:IGNORE}`

The demo's files no item cites, each glob (`*` within a directory, `**` across them) with why.

```yaml
ignore:
  - glob: android/**
    why: The product ships on iOS only.
  - glob: "**/*.png"
    why: Art the product redraws; each screen cites its own.
```
