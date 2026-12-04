# 0002 A production catalog, shipped in graduate

A demo seldom has what a product needs to ship, so its inventory cannot show it missing. Felix listed the first of it on 2026-12-04, in the control-centre session: "对画面进行更好的测试。运维上，考虑横向扩容所需要的技术架构上的支持 付费上，增加付费墙 注册登录上……正常国外版本要加 google.com、apple 登录，国内版要加微信和手机登录 运营上，增加埋点和运营后台，和客服入口".

## Decision

- **Compiled in, versioned.** graduate's **catalog** is data in its binary: entries `<domain>/<name>`, grouped by domain (`account`, `payment`, `operations`, `infrastructure`, `quality`, `compliance`), each with why a product needs it and how it counts as done. `graduate catalog` lists it.
- **Answered like a demo item.** A product answers every entry with `to:`, `dropped:` and `adr:`, or `later:` and an issue.
- **Versions make new entries gaps.** Each entry carries the version that added it; graduate.toml records, as `[catalog] version`, the version the product answered. An entry past it is a gap.
- **Ids are kept.** An entry is never removed or renamed: answers name it by id.
- **One word, one thing.** The product's own items, which ADR 0001 first called its catalog, are its **surface**.

## Considered

- Naming the list a checklist and its command `graduate checklist`: rejected, the owner named the command `graduate catalog`.
- A catalog file in each product: rejected, every product would copy it and drift.

## Undo

Delete `crates/graduate-core/src/catalog.rs`, the `catalog` command and help, and this decision; graduate.toml's `[catalog]` table is then refused.
