#!/usr/bin/env bash
# After sendoff succeeds, use the maintainer's gh access to update the
# separate bucket. The tag workflow can write to graduate alone.
set -euo pipefail
[[ $# == 1 && $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
    echo "usage: packaging/scoop.sh <vX.Y.Z>" >&2
    exit 2
}
version=${1#v}
path=repos/sunfmin/scoop-bucket/contents/bucket/graduate.json
current=$(gh api "$path")
previous=$(jq -er '.content | gsub("\\s"; "") | @base64d | fromjson | .version' <<<"$current")
if [[ $previous == "$version" ]]; then
    echo "Scoop already has graduate $version"
    exit 0
fi
[[ $(printf '%s\n' "$previous" "$version" | sort -V | head -1) == "$previous" ]] || {
    echo "Scoop already has a newer graduate $previous" >&2
    exit 1
}

zip=graduate-$version-windows-x86_64.zip
manifest=$(gh release download "$1" -R sunfmin/graduate -p graduate.json -O -)
hash=$(gh release download "$1" -R sunfmin/graduate -p "$zip" -O - | shasum -a 256 | cut -d' ' -f1)
jq -e --arg version "$version" --arg hash "$hash" --arg url "https://github.com/sunfmin/graduate/releases/download/$1/$zip" \
    '.version == $version and .architecture["64bit"] == {url: $url, hash: $hash}' <<<"$manifest" >/dev/null || {
    echo "The Scoop manifest does not match $zip" >&2
    exit 1
}
gh api --method PUT "$path" -f "message=graduate $version" -f "sha=$(jq -r .sha <<<"$current")" \
    -f "content=$(base64 <<<"$manifest" | tr -d '\n')" --jq .commit.html_url
