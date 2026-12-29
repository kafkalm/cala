#!/bin/bash
set -euo pipefail
cd "$SRCROOT/.."
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"

profile=debug
flags=(--locked)
if [[ "$CONFIGURATION" == Release ]]; then
    profile=release
    flags+=(--release)
fi

# Xcode can request both simulator architectures in a single build.
libs=()
for arch in $ARCHS; do
    case "$PLATFORM_NAME-$arch" in
        iphoneos-arm64) target=aarch64-apple-ios ;;
        iphonesimulator-arm64) target=aarch64-apple-ios-sim ;;
        iphonesimulator-x86_64) target=x86_64-apple-ios ;;
        *) echo "error: Unsupported Mesh platform $PLATFORM_NAME-$arch" >&2; exit 1 ;;
    esac
    cargo build -p cala-mesh --lib --target "$target" \
        --target-dir "$TARGET_TEMP_DIR/mesh" "${flags[@]}"
    libs+=("$TARGET_TEMP_DIR/mesh/$target/$profile/libcala_mesh.a")
done
xcrun lipo -create "${libs[@]}" -output "$DERIVED_FILE_DIR/libcala_mesh.a"
