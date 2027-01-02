#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
sdk="$(cd sdk && pwd)"
test -f "$sdk/rust/Cargo.toml"
test -f "$sdk/typescript/package.json"
docker info >/dev/null 2>&1 &
pid=$!
for ((i=0;i<50;i++)); do
  kill -0 "$pid" 2>/dev/null || break
  sleep 0.1
done
if kill -0 "$pid" 2>/dev/null; then
  kill -TERM "$pid" 2>/dev/null || true
  echo "Docker が応答しません。Docker Desktop を再起動してください。" >&2
  exit 1
fi
wait "$pid"
docker run --rm -v "$sdk:/AIR-BASE/sdk:ro" -v "$PWD/core:/AIR-BASE/core:ro" \
  -w /AIR-BASE/core -e CARGO_TARGET_DIR=/tmp/target -e CARGO_PROFILE_DEV_DEBUG=0 \
  -e CARGO_INCREMENTAL=0 "${PDM_RUST_IMAGE:-rust:1-bookworm}" bash -ec '
    cargo test --locked
    cp -R /AIR-BASE/sdk /tmp/sdk
    cargo test --manifest-path /tmp/sdk/rust/Cargo.toml
  '
docker run --rm -v "$sdk:/AIR-BASE/sdk:ro" -v "$PWD/frontend:/src:ro" \
  -w /AIR-BASE/frontend node:22-alpine sh -ec '
    cp /src/package*.json /src/.npmrc /src/tsconfig.json /src/*.tsx /src/*.css /src/index.html /src/vite.config.mjs .
    npm ci --no-audit --no-fund
    npm run build
    cp /src/Design.tsx Design.ts
    cp /src/tests/design.mjs .
    node --experimental-strip-types --test design.mjs
    node --experimental-strip-types --test /AIR-BASE/sdk/typescript/*.test.mjs
  '
