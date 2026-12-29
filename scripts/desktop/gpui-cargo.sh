#!/usr/bin/env bash
# Local copies of locked crates. Never modify Cargo's shared registry.
set -euo pipefail
# As Cargo's workspace wrapper on macOS, restore the toolchain search path
# after the system shell (SIP clears DYLD_* on /usr/bin/env). rust-objcopy
# needs libLLVM from the top-level lib directory while stripping symbols.
if [[ ${RUSTC_WORKSPACE_WRAPPER:-} == "$0" ]]; then
  export DYLD_FALLBACK_LIBRARY_PATH="$CALA_RUST_LIB"
  exec "$@"
fi
cd "$(dirname "$0")/../.."
manifest=crates/cala-desktop/Cargo.toml
lock=crates/cala-desktop/Cargo.lock
cache="${CARGO_HOME:-$HOME/.cargo}/registry/cache"

patch_source() {
  local name=$1 version=$2 patchfile=scripts/desktop/$3 key=$4
  local crate="$name-$version" digest checksum tmp archive
  digest=$(shasum -a 256 "$patchfile" | cut -c1-16)
  source_dir="$PWD/target/$key-$digest/$crate"
  if [[ -f "$source_dir/Cargo.toml" ]]; then return; fi

  checksum=$(awk -F'"' -v name="$name" -v version="$version" '
    /^name =/ { found = ($2 == name) }
    /^version =/ { found = found && ($2 == version) }
    found && /^checksum =/ { print $2; exit }
  ' "$lock")
  if [[ -z "$checksum" ]]; then echo "Missing $crate in $lock" >&2; exit 1; fi
  if ! compgen -G "$cache/*/$crate.crate" >/dev/null; then
    cargo tree --locked --manifest-path "$manifest" -p "$name" --depth 0 >&2
  fi
  archive=("$cache"/*/"$crate.crate")
  echo "$checksum  ${archive[0]}" | shasum -a 256 --check --status
  mkdir -p "$(dirname "$source_dir")"
  tmp=$(mktemp -d "$PWD/target/$name.XXXXXX")
  tar -xzf "${archive[0]}" -C "$tmp"
  patch -F 0 -s -p1 -d "$tmp/$crate" < "$patchfile"
  mv "$tmp/$crate" "$source_dir"
  rmdir "$tmp"
}

patch_source gpui-base 1.1.0 editor-precision.patch editor
if [[ "${1:-}" == --base-path ]]; then
  printf '%s\n' "$source_dir"
  exit
fi
paths="\"$source_dir\""
if [[ $(uname -s) == Linux ]]; then
  patch_source gpui_renderer_wgpu 0.3.0 linux-fallback.patch renderer
  if [[ "${1:-}" == --renderer-path ]]; then
    printf '%s\n' "$source_dir"
    exit
  fi
  paths="$paths,\"$source_dir\""
fi
# Keep Cargo's per-worktree cache key for the workspace packages only.
if [[ $(uname -s) == Darwin && -z ${RUSTC_WORKSPACE_WRAPPER+x} ]]; then
  export CALA_RUST_LIB="$(rustc --print sysroot)/lib"
  export RUSTC_WORKSPACE_WRAPPER="$PWD/scripts/desktop/gpui-cargo.sh"
fi
# External Cargo subcommands (notably clippy) invoke Cargo again. A
# top-level --config would be consumed by the first process.
cmd="${1:?expected Cargo subcommand}"
shift
exec cargo "$cmd" --config "paths=[$paths]" "$@"
