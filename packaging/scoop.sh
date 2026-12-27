#!/usr/bin/env bash
# sendoff can resume here after a lost reply. Write the bucket file only
# if its blob still matches the one whose version we read.
set -euo pipefail
[[ $# == 1 && $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
    echo "usage: packaging/release.sh scoop <vX.Y.Z>" >&2
    exit 2
}
version=${1#v}
path=repos/sunfmin/scoop-bucket/contents/bucket/graduate.json
current=$(gh api "$path" --jq '.sha + " " + (.content | @base64d | fromjson | .version)')
previous=${current#* }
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
url=https://github.com/sunfmin/graduate/releases/download/$1/$zip
if ! grep -Fq "\"version\": \"$version\"" <<<"$manifest" ||
    ! grep -Fq "\"url\": \"$url\"" <<<"$manifest" ||
    ! grep -Fq "\"hash\": \"$hash\"" <<<"$manifest"; then
    echo "The Scoop manifest does not match $zip" >&2
    exit 1
fi
gh api --method PUT "$path" -f "message=graduate $version" -f "sha=${current%% *}" \
    -f "content=$(base64 <<<"$manifest" | tr -d '\n')" --jq .commit.html_url
