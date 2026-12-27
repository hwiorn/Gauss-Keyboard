#!/usr/bin/env bash
# Build Android JNI shared libraries (arm64-v8a, x86_64) via cargo-ndk with
# Google Play's mandatory 16 KB ELF page-size alignment (Android 15+).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../../.." && pwd)"
OUT="${1:-$ROOT/mobile/android/app/src/main/jniLibs}"

rustup target add aarch64-linux-android x86_64-linux-android

export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384"

cargo ndk \
  -t arm64-v8a \
  -t x86_64 \
  -o "$OUT" \
  build --manifest-path "$ROOT/Cargo.toml" -p gauss-mobile-ffi --release --locked

echo "Built 16KB-aligned Android native libraries in $OUT"
