#!/usr/bin/env bash
# Local copies of locked crates. Never modify Cargo's shared registry.
set -euo pipefail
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
if [[ $(uname -s) == Darwin ]]; then
  patch_source gpui_platform_apple 0.3.0 macos-text.patch apple
  if [[ "${1:-}" == --apple-path ]]; then
    printf '%s\n' "$source_dir"
    exit
  fi
  paths="$paths,\"$source_dir\""
  patch_source gpui_platform_macos 0.3.0 macos-input.patch macos-input
  if [[ "${1:-}" == --macos-path ]]; then
    printf '%s\n' "$source_dir"
    exit
  fi
  paths="$paths,\"$source_dir\""
elif [[ $(uname -s) == Linux ]]; then
  patch_source gpui_renderer_wgpu 0.3.0 linux-fallback.patch renderer
  if [[ "${1:-}" == --renderer-path ]]; then
    printf '%s\n' "$source_dir"
    exit
  fi
  paths="$paths,\"$source_dir\""
fi
# External Cargo subcommands (notably clippy) invoke Cargo again. A
# top-level --config would be consumed by the first process.
cmd="${1:?expected Cargo subcommand}"
shift
exec cargo "$cmd" --config "paths=[$paths]" "$@"
