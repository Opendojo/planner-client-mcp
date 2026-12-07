#!/usr/bin/env bash
# Local mirror of the merge gates (AGENTS.md §5). No network beyond Cargo.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-features
cargo doc --no-deps --all-features
