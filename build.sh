#!/bin/sh
# Builds the mod into dist/cage-nights. The voices are not in git: take the voices folder from the release zip.
set -e
cd "$(dirname "$0")"
RUSTFLAGS="--remap-path-prefix=$PWD=cage-nights --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=rustup" cargo build --release --locked
rm -rf dist && mkdir -p dist/cage-nights
cp "${CARGO_TARGET_DIR:-target}/release/libcage_nights.so" mod.toml icon.png README.md CREDITS.md LICENSE LICENSE-VISE.txt dist/cage-nights/
if [ -d voices ]; then cp -r voices dist/cage-nights/; else echo "no voices folder: subtitles only"; fi
echo "done: dist/cage-nights"
