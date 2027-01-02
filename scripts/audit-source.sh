#!/bin/sh
# Inspect the committed checkout, independent of the local folder name.
set -eu
cd "$(dirname "$0")/.."
test -z "$(git status --porcelain)" || { echo "Review local changes first" >&2; exit 1; }
git submodule status sdk | grep -q '^ ' || { echo 'Initialize the pinned SDK' >&2; exit 1; }
for project in . sdk; do
  git -C "$project" archive HEAD | docker run --rm -i --network none --entrypoint sh zricethezav/gitleaks:v8.24.3 -ec '
    mkdir /tmp/source
    tar xf - -C /tmp/source
    cd /tmp/source
    test -f LICENSE && test -f THIRD-PARTY-LICENSES.txt
    if find . -print | grep -Ei "(^|/)(\.env[^/]*|\.airbase|\.codex|secrets|node_modules|target)(/|$)|\.(pem|key|p12|pfx|sqlite3?|dump|log|bak)$"; then exit 1; fi
    gitleaks dir . --redact --no-banner'
done
