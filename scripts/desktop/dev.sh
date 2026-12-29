#!/usr/bin/env bash
# Daily GPUI entry point. Keep the separate crate and our locked renderer patches.
set -euo pipefail
cd "$(dirname "$0")/../.."

usage() {
  cat <<'HELP'
bash scripts/desktop/dev.sh run              Build and open Cala GPUI
bash scripts/desktop/dev.sh build            Build the app and its local Core
bash scripts/desktop/dev.sh check            Typecheck GPUI and the capture driver
bash scripts/desktop/dev.sh test FILTER ...  Run matching Rust tests only
bash scripts/desktop/dev.sh ui CASE ...      Run named GPUI cases against an isolated Core
bash scripts/desktop/dev.sh diff CASE ...    Compare stored Mac shots with the pinned Electron images
bash scripts/desktop/dev.sh list             List individual UI cases
Set PROFILE=release for an optimized build. The default is debug.
HELP
}

command_name=${1:-run}
if (( $# )); then shift; fi
export PROFILE=${PROFILE:-debug}
case "$PROFILE" in
  debug) cargo_profile=dev ;;
  release) cargo_profile=release ;;
  *) echo 'PROFILE must be debug or release' >&2; exit 2 ;;
esac

gpui_cargo() {
  local verb=$1
  shift
  bash scripts/desktop/gpui-cargo.sh "$verb" --locked \
    --manifest-path crates/cala-desktop/Cargo.toml --target-dir target --profile "$cargo_profile" "$@"
}

desktop_assets_changed() {
  # Core embeds this file. Avoid rebuilding it for Rust-only UI edits.
  local html=desktop/dist/index.html helper=desktop/dist/cala-speech
  [[ -f $html ]] || return 0
  if [[ $OSTYPE == darwin* && ( ! -x $helper || desktop/AppleSpeech.swift -nt $helper ) ]]; then
    local sdk
    sdk=$(xcrun --sdk macosx --show-sdk-version)
    if (( ${sdk%%.*} >= 26 )); then return 0; fi
  fi
  # Include directories so removing a source also invalidates the bundle.
  [[ -n $(find desktop/src desktop/build.mjs desktop/*.cjs desktop/package*.json \
    assets/desktop assets/shared -path desktop/src/ios -prune -o -newer "$html" -print -quit) ]]
}

build_core() {
  if desktop_assets_changed; then
    npm --prefix desktop run build:desktop
  fi
  cargo build --locked -p cala-core --bin cala-core \
    --target-dir target --profile "$cargo_profile"
}

case "$command_name" in
  help|-h|--help) usage ;;
  list) node scripts/desktop/check.cjs --native --list "$@" ;;
  check) gpui_cargo check --bin cala-desktop --example capture ;;
  test)
    if (( ! $# )); then usage >&2; exit 2; fi
    gpui_cargo test --lib -- "$@"
    ;;
  ui)
    if (( ! $# )); then usage >&2; exit 2; fi
    node scripts/desktop/check.cjs --native --list "$@" > /dev/null
    build_core
    gpui_cargo build --example capture
    exec node scripts/desktop/check.cjs --native "$@"
    ;;
  diff)
    if (( ! $# )); then usage >&2; exit 2; fi
    exec python3 -B scripts/desktop/compare-native.py "$@"
    ;;
  run|build)
    build_core
    gpui_cargo build --bin cala-desktop
    if [[ "$command_name" == run ]]; then
      if [[ -n ${CALA_DATA_DIR:-} && $CALA_DATA_DIR != "$HOME/.cala" ]]; then
        set -- "--dev-data-dir=$CALA_DATA_DIR" "$@"
      fi
      exec "$PWD/target/$PROFILE/cala-desktop" "$@"
    fi
    ;;
  *) usage >&2; exit 2 ;;
esac
