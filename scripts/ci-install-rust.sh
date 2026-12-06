#!/bin/sh
# Select the compiler for subsequent steps on the hosted CI runner.
set -eu
version=$(cat "$(dirname "$0")/rust-version")
rustup toolchain install "$version" --profile minimal "$@"
rustup default "$version"
