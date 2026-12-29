#!/bin/bash
# Use a throwaway X server with a window manager (see README). User sessions
# are unsuitable since this moves the pointer and changes clipboard contents.
set -euo pipefail
cd "$(dirname "$0")/../.."
test -n "$DISPLAY" && test "$DISPLAY" = "$CALA_X11_TEST_DISPLAY" || exit 2
unset WAYLAND_DISPLAY SWAYSOCK XDG_SESSION_TYPE
export XDG_RUNTIME_DIR="$(mktemp -d)"
config="$XDG_RUNTIME_DIR/wm.conf"
cat >"$config" <<'CONF'
default_border none
default_floating_border none
focus_follows_mouse no
output * background #ffffff solid_color
seat * hide_cursor 4000
CONF
WLR_BACKENDS=x11 WLR_RENDERER=pixman WLR_X11_OUTPUTS=1 dbus-run-session -- "${SWAY_BIN:-sway}" -c "$config" &
session=$!
stop_test_session() {
  if [ -n "${SWAYSOCK:-}" ]; then
    swaymsg exit >/dev/null 2>&1 || true
  else
    kill "$session" 2>/dev/null || true
  fi
  wait "$session" || true
  unlink "$config"
  rmdir "$XDG_RUNTIME_DIR" 2>/dev/null || true
}
trap stop_test_session EXIT
for _ in {1..60}; do
  SWAYSOCK=$(find "$XDG_RUNTIME_DIR" -name 'sway-ipc.*.sock' -print -quit)
  WAYLAND_DISPLAY=$(find "$XDG_RUNTIME_DIR" -name 'wayland-*' -type s -printf '%f' -quit)
  if [ -n "$SWAYSOCK" ] && [ -n "$WAYLAND_DISPLAY" ]; then break; fi
  sleep .1
done
test -n "$SWAYSOCK" && test -n "$WAYLAND_DISPLAY"
export SWAYSOCK WAYLAND_DISPLAY XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=sway
swaymsg -t get_version
sleep .6
CALA_TEST_COMPOSITOR_XID=$(xwininfo -root -tree |awk '/"wlroots - X11-1"/ {print $1}')
test "$(echo "$CALA_TEST_COMPOSITOR_XID" | wc -l)" -eq 1
test -n "$CALA_TEST_COMPOSITOR_XID"
export CALA_TEST_COMPOSITOR_XID
timeout 5 xdotool windowactivate --sync "$CALA_TEST_COMPOSITOR_XID" \
  windowsize --sync "$CALA_TEST_COMPOSITOR_XID" 1440 868 windowmove "$CALA_TEST_COMPOSITOR_XID" 38 41
sleep .7
export CALA_TEST_OUTPUT="${CALA_TEST_OUTPUT:-"$PWD/.cala/qa/linux-check"}/wayland"
CALA_TEST_PURE_WAYLAND=1 CASES=composition bash scripts/desktop/linux-check.sh
