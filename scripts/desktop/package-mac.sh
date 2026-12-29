#!/bin/sh
# Run after building both release binaries in the workspace.
set -eu
cd "$(dirname "$0")/../.."
dest="${1:-.cala/delivery}"
app="$dest/Cala GPUI.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
for bin in cala-desktop cala-core; do
  install -m 755 "target/release/$bin" "$app/Contents/MacOS/$bin"
  codesign --force --sign - "$app/Contents/MacOS/$bin"
done
xcrun swiftc -parse-as-library -O desktop/AppleSpeech.swift -o "$app/Contents/MacOS/cala-speech"
codesign --force --sign - "$app/Contents/MacOS/cala-speech"
sh scripts/desktop/package-resources.sh "$app/Contents" "$app/Contents/MacOS"
cp LICENSE "$app/Contents/Resources/"
cp assets/desktop/cala-light.icns "$app/Contents/Resources/cala.icns"
cat >"$app/Contents/Info.plist" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Cala GPUI</string>
<key>CFBundleDisplayName</key><string>Cala GPUI</string>
<key>CFBundleExecutable</key><string>cala-desktop</string>
<key>CFBundleIconFile</key><string>cala</string>
<key>CFBundleIdentifier</key><string>com.cala.gpui.desktop</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSMicrophoneUsageDescription</key><string>使用麦克风将语音转成文字，音频在本机处理。</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
XML
version=$(awk -F'"' '/^version = / { print $2; exit }' crates/cala-desktop/Cargo.toml)
build=${CALA_BUILD_NUMBER:-$(git rev-list --count HEAD)}
plutil -insert CFBundleShortVersionString -string "${version%%-*}" "$app/Contents/Info.plist"
plutil -insert CFBundleVersion -string "$build" "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
ditto -c -k --keepParent "$app" "$dest/Cala-GPUI-macOS-$(uname -m).zip"
shasum -a 256 "$dest"/Cala-GPUI-macOS-*.zip

