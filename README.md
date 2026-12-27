# graduate

`graduate` is a command-line tool whose first reader is an AI agent. It takes a demo, built to show an idea, to a product that ships, and holds the product to account for it: every screen, flow, endpoint, record, rule, integration and setting of the demo is taken over, dropped by a decision, or owed by an issue, and every file of the demo is cited or ignored. The model and its words are in [the glossary](GLOSSARY.md) and [its decision](docs/adr/0001-demo-to-product.md).

## Install

```sh
brew install sunfmin/tap/graduate
```

## Use

`graduate --help` is the manual. `graduate <command> --help` says what each command reads, writes and answers. Start with `graduate doctor` on a new machine.

Commands return JSON by default. Use `graduate next --plan` for gaps and `graduate parity --plan` for work owed by open GitHub issues. Both print plans for the director to submit with `ringmaster plan`.

An agent that works with the tool is sent to its help by [the skill](skills/graduate/SKILL.md).

## Develop

The director uses `ringmaster` in one directory on one branch and runs `./gate.sh` once. When the gate passes, the director pushes the default branch directly. Track unfinished work in GitHub issues. See `agent-cli --help` for how the tool is built.

Only when the owner asks for a release, run `sendoff plan graduate`. Review the commits, version and any refusals, then run `sendoff run <plan id>`. The same id resumes an interrupted release, including the Scoop update ([ADR 0004](docs/adr/0004-sendoff-releases-graduate.md)).
