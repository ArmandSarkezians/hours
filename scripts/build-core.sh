#!/usr/bin/env bash
# Builds hours-core for Apple platforms and packages it for Xcode:
#   apple/HoursCore.xcframework   static library for iPhone, simulator, Mac
#   apple/Shared/Generated/       Swift bindings (UniFFI)
# Usage: scripts/build-core.sh [--debug]
set -euo pipefail
cd "$(dirname "$0")/.."

profile=release
flag=--release
if [[ "${1:-}" == --debug ]]; then profile=debug; flag=; fi

targets=(aarch64-apple-ios aarch64-apple-ios-sim aarch64-apple-darwin)
for t in "${targets[@]}"; do
  cargo build -p hours-ffi --lib $flag --target "$t"
done

gen=apple/Shared/Generated
rm -rf "$gen" && mkdir -p "$gen"
cargo run -q -p hours-ffi --features bindgen --bin uniffi-bindgen -- \
  generate --library "target/aarch64-apple-darwin/$profile/libhours_ffi.a" \
  --language swift --out-dir "$gen"

# Headers + module map, shared by every slice.
headers=target/apple-headers
rm -rf "$headers" && mkdir -p "$headers"
cp "$gen"/hours_ffiFFI.h "$headers/"
cp "$gen"/hours_ffiFFI.modulemap "$headers/module.modulemap"
rm "$gen"/hours_ffiFFI.h "$gen"/hours_ffiFFI.modulemap

out=apple/HoursCore.xcframework
rm -rf "$out"
args=()
for t in "${targets[@]}"; do
  args+=(-library "target/$t/$profile/libhours_ffi.a" -headers "$headers")
done
xcodebuild -create-xcframework "${args[@]}" -output "$out" >/dev/null
echo "built $out and $gen"
