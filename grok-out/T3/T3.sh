#!/bin/bash
# T3 PR 129 CI test (macOS) commands, without Keychain or installer steps
# PROPTEST_CASES=256 PROPTEST_RNG_SEED=20261214
# CARGO_TARGET_DIR=$HOME/b16/target-test-1a9c58c0
# 1. cargo test --workspace --locked
# 2. cargo test -p tiles-cli -p tiles-engine -p tiles-mcp -p tiles-term --features tiles-cli/compose,tiles-engine/compose --locked
