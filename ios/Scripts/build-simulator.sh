#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# The checked-in Xcode project builds without XcodeGen. Regenerate it only after
# changing project.yml. Keep local signing enabled for iOS Keychain access.
xcodebuild -project Cala.xcodeproj -scheme Cala -configuration Debug \
  -sdk iphonesimulator -derivedDataPath build CODE_SIGN_IDENTITY=- build
if [[ $# -gt 0 ]]; then
  xcrun simctl install "$1" build/Build/Products/Debug-iphonesimulator/Cala.app
  xcrun simctl launch "$1" now.cala.mobile
fi
