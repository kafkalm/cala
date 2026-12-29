#!/bin/sh
# Package the host-architecture release binaries and their local resources.
set -eu
cd "$(dirname "$0")/../.."
dest="${1:-.cala/delivery}"
arch=$(uname -m)
if [ "$arch" = aarch64 ]; then arch=arm64; fi
name="Cala-GPUI-Linux-$arch"
app="$dest/$name"
mkdir -p "$app/bin" "$app/Resources"
for bin in cala-desktop cala-core; do
  install -s -m 755 "target/release/$bin" "$app/bin/$bin"
  ldd "$app/bin/$bin" >"$app/$bin.libs"
  if grep -q 'not found' "$app/$bin.libs"; then grep 'not found' "$app/$bin.libs"; exit 1; fi
done
if ! grep -q 'libwebkit2gtk-4.1' "$app/cala-desktop.libs"; then
  echo 'Rebuild with WebKitGTK 4.1, Poppler GLib, JSON-GLib and X11 development packages.' >&2
  exit 1
fi
sh scripts/desktop/package-resources.sh "$app" "$app/bin"
renderer=$(bash scripts/desktop/gpui-cargo.sh --renderer-path)
cp "$renderer/LICENSE-APACHE" "$app/Resources/gpui-renderer-wgpu-LICENSE"
cp scripts/desktop/linux-fallback.patch "$app/Resources/"
cp assets/desktop/cala.png "$app/Resources/"
cp LICENSE "$app/"
tar -C "$dest" -czf "$dest/$name.tar.gz" "$name/bin" "$name/Resources" "$name/LICENSE"
sha256sum "$dest/$name.tar.gz"

