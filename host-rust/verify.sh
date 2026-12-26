#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
# Run from the host-rust directory under MSYS2 UCRT64.
set -eu -o pipefail
export CARGO_TARGET_DIR="$PWD/cmake-build-rust"
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked --release --bins --example tone
