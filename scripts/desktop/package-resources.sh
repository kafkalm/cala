#!/bin/sh
# $1 is Contents on macOS or the extracted app on Linux. $2 is its binary directory.
set -eu
resources="$1/Resources"
# The Core exposes its own CLI when invoked with argv[0] = cala.
ln -sfn cala-core "$2/cala"
cp desktop/node_modules/mermaid/dist/mermaid.min.js "$resources/"
cp desktop/node_modules/mermaid/LICENSE "$resources/Mermaid-LICENSE"
cp desktop/node_modules/mermaid/THIRD_PARTY_NOTICES "$resources/Mermaid-NOTICES"
base=$(bash scripts/desktop/gpui-cargo.sh --base-path)
cp "$base/LICENSE-APACHE" "$resources/gpui-base-LICENSE"
cp scripts/desktop/editor-precision.patch "$resources/"
if [ "$(uname -s)" = Darwin ]; then
  apple=$(bash scripts/desktop/gpui-cargo.sh --apple-path)
  cp "$apple/LICENSE-APACHE" "$resources/gpui-platform-apple-LICENSE"
  cp scripts/desktop/macos-text.patch "$resources/"
  macos=$(bash scripts/desktop/gpui-cargo.sh --macos-path)
  cp "$macos/LICENSE-APACHE" "$resources/gpui-platform-macos-LICENSE"
  cp scripts/desktop/macos-input.patch "$resources/"
fi
# Core's optional Task browser starts a separate Node script on demand.
src=crates/cala-core/browser
mkdir -p "$resources/browser/node_modules"
cp "$src/worker.mjs" "$resources/browser/"
cp -RL "$src/node_modules/playwright-core" "$resources/browser/node_modules/"
