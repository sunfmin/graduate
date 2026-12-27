# 0004 sendoff releases graduate through the tap

The tap needs both Linux downloads to finish the formula. Windows needs a manifest in a separate Scoop bucket. The goal is a release with “no step a person must remember”.

## Decision

A release requires the owner's request. Run `sendoff plan graduate`, review the commits, version, order and refusals, then run `sendoff run <plan id>`.

sendoff checks the commit, pushes the tag and follows the tap's workflow. The tap runs `packaging/release.sh build vX.Y.Z OUT`, signs and notarizes the universal macOS binary, and publishes it with the formula. The build stamps `GRADUATE_RELEASE` from the tag. The gate runs `sendoff check` offline and checks the Linux and Windows targets.

The tag starts [release vX.Y.Z](../../.github/workflows/release.yml) here. It publishes static musl builds for Linux arm64 and x86_64, the Windows x64 ZIP, the Scoop manifest and SHA256SUMS together. sendoff reports a failed source build while watching the tap. The tap checks both Linux downloads against SHA256SUMS before publishing.

A dispatch named “check release builds” checks all platforms at the selected ref without publishing.

After verification and installation, sendoff calls `packaging/release.sh scoop vX.Y.Z` with the host's GitHub access. If this step fails, resume with the same plan id. sendoff retries just the bucket update. If the bucket already has that version, the script leaves it alone.

## Considered

Uploading archives from the release Mac before tagging would reserve the version on the tap before sendoff could claim it.

## Undo

Restore the previous release script and its gate and release settings together before removing `sendoff.toml` and the tag workflow.
