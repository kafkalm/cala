# Executed on an empty SSH executor. VERSION and ASSET are set by the caller.
set -eu
umask 077
base=${CALA_SSH_RELEASE_BASE_URL:-https://github.com/kafkalm/cala/releases/download}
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
download_binary() {
    expected=$(awk -v asset="$1" '$2 == asset { print $1 }' "$stage/SHA256SUMS")
    if [ "${#expected}" != 64 ]; then
        echo "Invalid or missing SHA256SUMS entry for $1" >&2
        exit 1
    fi
    fetch "$1" 120
    if command -v sha256sum >/dev/null; then
        digest=$(sha256sum < "$stage/$1")
    else
        digest=$(shasum -a 256 < "$stage/$1")
    fi
    if [ "${digest%% *}" != "$expected" ]; then
        echo "Checksum mismatch for $1" >&2
        exit 1
    fi
    chmod 700 "$stage/$1"
}

download_binary "$ASSET"
# Older releases shipped only Core. Stage both files before publishing Core.
cli="cala-cli-${ASSET#cala-core-}"
if awk -v asset="$cli" '$2 == asset { found=1 } END { exit !found }' "$stage/SHA256SUMS"; then
    download_binary "$cli"
    mv "$stage/$cli" "$dir/cala"
fi
mv "$stage/$ASSET" "$dir/cala-core"
