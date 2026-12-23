#!/bin/sh
# Builds the mod and puts the finished folder into dist/cage-nights.
set -e
cd "$(dirname "$0")"
cargo build --release --locked
rm -rf dist && mkdir -p dist/cage-nights
cp "${CARGO_TARGET_DIR:-target}/release/libcage_nights.so" mod.toml LICENSE CREDITS.md dist/cage-nights/
cp -r CageNights dist/cage-nights/
echo "done: dist/cage-nights"
