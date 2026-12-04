graduate ships a **catalog** of what every product needs before it ships, whatever its demo did: sign-in, payment, operations, infrastructure, quality and compliance. A demo seldom has any of it, so the parity map cannot find it missing; the catalog names it. `graduate catalog` lists it.

## Entries

Each entry has an `id`, `<domain>/<name>`, a `title`, `why` a product needs it, `done`, how it counts as done in words a reviewer can check, and `since`, the catalog version that added it. Its **domain** is one of `account`, `payment`, `operations`, `infrastructure`, `quality` and `compliance`, the part of its id before `/`.

## A product's answer

A product answers every entry, each one exactly as it answers a demo item: `to:` the product's items that do it, `dropped:` with `adr:` the product's decision not to, or `later:` with the issue that brings it. `{const:CONFIG}` records, as `[catalog] version`, the catalog version the product has answered ([the files](help:formats)); absent, it has answered none. An entry whose `since` is past that version is unanswered, and an unanswered entry is a gap.

## The version

The catalog is compiled into graduate, so one release holds one version, `{const:CATALOG_VERSION}` in this one. When graduate moves past a product's version, the product answers the new entries, then raises its `[catalog] version`.

## Adding an entry

An entry is added in graduate's source, `crates/graduate-core/src/catalog.rs`, in one change:

1. Raise `VERSION` by one, unless this change raises it already.
2. Write the entry among its domain's, its `since` the new version; a new domain is added to `Domain` and `Domain::ALL` first.
3. Run the crate's tests: they refuse an id written twice, an id whose part before `/` is not its domain, a name not in lowercase letters, digits and `-`, an empty `why` or `done`, an entry out of its domain's group, and a `since` past `VERSION`.

An entry is never removed or renamed, since products answer it by its id. One that no longer applies is reworded to say so, and products drop it with a decision. Rewording an entry's text does not raise the version.
