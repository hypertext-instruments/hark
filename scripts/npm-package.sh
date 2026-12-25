#!/usr/bin/env bash
# Builds the JavaScript package into crates/hark-wasm/pkg, ready for npm. It needs wasm-pack.

set -euo pipefail
cd "$(dirname "$0")/.."

wasm-pack build crates/hark-wasm --target web --profile wasm-release-lto --out-name hark

# wasm-pack names the package after the crate, and cannot be told another name.
cd crates/hark-wasm/pkg
npm pkg set \
  name=@hypertext-instruments/hark \
  homepage=https://hypertext-instruments.github.io/hark/embedding/javascript.html \
  publishConfig.access=public
