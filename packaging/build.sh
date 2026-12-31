#!/bin/sh
# Build the Linux packages. They leave out the path of the build folder.
set -eu
cd "$(dirname "$0")/.."
sep=$(printf '\037')
CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=home${sep}--remap-path-prefix=$PWD=AgentSweep"
export CARGO_ENCODED_RUSTFLAGS
cargo build --locked --workspace --release --target x86_64-unknown-linux-gnu
python3 packaging/bundle.py --target x86_64-unknown-linux-gnu
