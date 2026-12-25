#!/usr/bin/env bash
# Builds the website, the book and the playground, into book/book. It needs mdBook, wasm-pack
# and Node.

set -euo pipefail
cd "$(dirname "$0")/.."

mdbook build book
scripts/npm-package.sh

cd playground
npm ci --ignore-scripts
npm test
npm run build
# After the book, since mdBook empties its folder first.
cp -r dist ../book/book/playground
