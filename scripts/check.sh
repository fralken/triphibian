#!/usr/bin/env sh
# Every check a change must pass.
set -eu
cd "$(dirname "$0")/.."

cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# Each benchmark runs once, to be sure it still works; nothing is measured.
cargo test --workspace --benches
