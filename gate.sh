#!/usr/bin/env bash
# Adapted from agent-cli skeleton 24.
# The definition of "may land": the same wherever it runs.
set -euo pipefail
cd "$(dirname "$0")"

# The whole gate runs on rustup's nightly that the installed flux-toolchain
# names, the one Flux runs on, whatever the shell that started it has on its
# PATH: a Homebrew `cargo` ahead of rustup's lacks rustup's components. It
# moves when the toolchain moves; verify.sh refuses one rustup lacks, naming
# the line that installs it. Flux's attributes expand to nothing elsewhere, so
# a release still builds on stable.
PATH="$HOME/.cargo/bin:$PATH"
RUSTUP_TOOLCHAIN=$(./verify.sh --toolchain)
export PATH RUSTUP_TOOLCHAIN

cargo fmt --all --check

# Flux runs first, alone, before anything else is built: run beside the tests
# it shares the cores with every one of them, and how long it took says more of
# them than of it. verify.sh stops a solver query of one function past twenty
# seconds as an error naming it, checks on past an error so one run names every
# slow function, and times each function; with --gate it fails unless every
# function of every Flux crate is checked, none trusted or ignored.
./verify.sh --gate

cargo clippy --workspace --all-targets --quiet -- -D warnings

require_version() {
    said=$("$1" --version 2>&1) || said="no $1: $said"
    has=$(printf '%s\n' "$said" | sed -nE "s/^$1 ([0-9]+\.[0-9]+\.[0-9]+).*/\1/p")
    if [ "$(printf '%s\n' "$2" "$has" | sort -t. -k1,1n -k2,2n -k3,3n | sed -n 1p)" != "$2" ]; then
        echo "gate: \`$1 check\` needs $1 $2 or newer, got '$said'. Run brew upgrade sunfmin/tap/$1 (or brew install sunfmin/tap/$1). In CI, move TAP_REV in .github/workflows/gate.yml to a commit that has it." >&2
        exit 1
    fi
}

# Check Linux and Windows, then the universal macOS binary and formula.
packaging/release.sh check >/dev/null
require_version sendoff 0.1.0
sendoff check

# The documents: each registered under its kind, within its budget, and what
# it points at there (`docfit check --help`).
docfit check

# Each stand-in answers its cases and each promise has its test.
require_version truefit 0.1.44
truefit check

# Check each declared model and its traces (`agent-cli help gate`).
if grep -q '^[[:space:]]*\[\[model\]\]' truefit.toml; then
    truefit model >/dev/null
fi

# Run the tests, including the real binary's, against slimfit's baseline.
slimfit check

# The doctests, which nextest does not run.
cargo test --quiet --doc --workspace
