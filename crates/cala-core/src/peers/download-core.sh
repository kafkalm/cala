# Executed on an empty SSH executor. VERSION and ASSET are set by the caller.
set -eu
umask 077
base=${CALA_SSH_RELEASE_BASE_URL:-}
if [ -z "$base" ]; then
    echo "Core is not installed and no download URL is configured (CALA_SSH_RELEASE_BASE_URL)." >&2
    exit 1
fi
release="${base%/}/v$VERSION"
dir="$HOME/.cala/bin"
mkdir -p "$dir"
stage=$(mktemp -d "$dir/.download.XXXXXX")
trap 'rm -rf "$stage"' EXIT

fetch() {
    curl -fsSL --connect-timeout 8 --max-time "$2" -o "$stage/$1" "$release/$1" || {
        echo "Failed to download $1 for $ASSET (v$VERSION)." >&2
        exit 1
    }
}
fetch SHA256SUMS 20
expected=$(awk -v asset="$ASSET" '$2 == asset { print $1 }' "$stage/SHA256SUMS")
if [ "${#expected}" != 64 ]; then
    echo "Invalid or missing SHA256SUMS entry for $ASSET" >&2
    exit 1
fi
fetch "$ASSET" 120
if command -v sha256sum >/dev/null; then
    digest=$(sha256sum < "$stage/$ASSET")
else
    digest=$(shasum -a 256 < "$stage/$ASSET")
fi
if [ "${digest%% *}" != "$expected" ]; then
    echo "Checksum mismatch for $ASSET" >&2
    exit 1
fi
chmod 700 "$stage/$ASSET"
mv "$stage/$ASSET" "$dir/cala-core"
