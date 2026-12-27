# graduate

`graduate` is a command-line tool whose first reader is an AI agent. It takes a demo, built to show an idea, to a product that ships, and holds the product to account for it: every screen, flow, endpoint, record, rule, integration and setting of the demo is taken over, dropped by a decision, or owed by an issue, and every file of the demo is cited or ignored. The model and its words are in [the glossary](GLOSSARY.md) and [its decision](docs/adr/0001-demo-to-product.md).

## Install

```sh
brew install sunfmin/tap/graduate
```

## Use

`graduate --help` is the manual, and its only copy: it lists every command, and `graduate <command> --help` says what one reads, writes and answers. Every command answers one JSON object on stdout; `graduate doctor` says whether this machine can run it.

An agent that works with the tool is sent to its help by [the skill](skills/graduate/SKILL.md).

## Develop

The director uses `ringmaster` in one directory on one branch, runs `./gate.sh` once and lands a pull request. Track unfinished work in GitHub issues. See `agent-cli --help` for how the tool is built.
