#!/usr/bin/env bash
# Build GaussMobileFFI.xcframework for iOS device (aarch64-apple-ios) and
# iOS Simulator (aarch64-apple-ios-sim). Run on macOS with Xcode & rustup targets installed.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
OUT="${1:-$ROOT/mobile/ios/build/GaussMobileFFI.xcframework}"
HEADERS="$ROOT/crates/gauss-mobile-ffi/include"

rustup target add aarch64-apple-ios aarch64-apple-ios-sim

cargo build --manifest-path "$ROOT/Cargo.toml" -p gauss-mobile-ffi --release --locked --target aarch64-apple-ios
cargo build --manifest-path "$ROOT/Cargo.toml" -p gauss-mobile-ffi --release --locked --target aarch64-apple-ios-sim

rm -rf "$OUT"
mkdir -p "$(dirname "$OUT")"

xcodebuild -create-xcframework \
  -library "$ROOT/target/aarch64-apple-ios/release/libgauss_mobile_ffi.a" \
  -headers "$HEADERS" \
  -library "$ROOT/target/aarch64-apple-ios-sim/release/libgauss_mobile_ffi.a" \
  -headers "$HEADERS" \
  -output "$OUT"

echo "Built $OUT"
