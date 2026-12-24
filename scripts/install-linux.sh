#!/usr/bin/env bash
# Fresh per-user installation. Run from this checkout with --source, or pass a published vX.Y.Z tag.
set -euo pipefail
umask 077
data="$HOME/.cala"
unit="$HOME/.config/systemd/user/cala-core.service"
export CALA_DATA_DIR="$data" CALA_URL=http://127.0.0.1:4318
unset CALA_TOKEN
cli="$data/bin/cala"
if [[ ${1:-} == pair ]]; then
  "$cli" --json api POST /v1/pairing/invites '{"local_url":"http://127.0.0.1:4318"}' |
    python3 -c 'import json,sys; print(json.load(sys.stdin)["qr_payload"]["code"])'
  exit
fi
[[ $(uname -s) == Linux && $EUID != 0 ]] || { echo "Run as a regular Linux user."; exit 1; }
version=${1:-}
[[ $version == --source || $version =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || {
  echo "Usage: $0 (--source|vX.Y.Z) [feishu] [slack] | pair"; exit 1;
}
shift
for service in "$@"; do
  [[ $service == feishu || $service == slack ]] || { echo "Unknown extension $service"; exit 1; }
done
if [[ -e $unit || -e $data/bin/cala-core || -e $data/token || -e $data/cala.sqlite ]]; then
  echo "Existing installation. Use $cli extension install SERVICE."; exit 1
fi
systemctl --user show-environment >/dev/null
source_env=''
if [[ $version == --source ]]; then
  cd "$(dirname "$0")/.."
  npm ci --ignore-scripts --prefix desktop
  npm --prefix desktop run build:desktop
  cargo build --release --locked --bin cala-core --bin cala
  core=target/release/cala-core
  client=target/release/cala
  source_env="Environment=\"CALA_EXTENSION_SOURCE_DIR=$PWD/connectors/dist\""
else
  arch=$(uname -m)
  [[ $arch == arm64 ]] && arch=aarch64
  [[ $arch == x86_64 || $arch == aarch64 ]] || { echo "Unsupported architecture $arch"; exit 1; }
  base="https://github.com/kafkalm/cala/releases/download/$version"
  work=$(mktemp -d)
  trap 'rm -rf -- "$work"' EXIT
  cd "$work"
  core=cala-core-linux-$arch
  client=cala-cli-linux-$arch
  for asset in SHA256SUMS "$core" "$client"; do
    curl -fsSL --retry 3 "$base/$asset" -o "$asset"
  done
  for asset in "$core" "$client"; do
    awk -v asset="$asset" '$2 == asset' SHA256SUMS | sha256sum -c -
  done
fi
mkdir -p "$data/bin" "$(dirname "$unit")"
install -m 700 "$core" "$data/bin/cala-core"
install -m 700 "$client" "$cli"
cat >"$unit" <<UNIT
[Unit]
Description=Cala Core
[Service]
ExecStart=%h/.cala/bin/cala-core
Environment=CALA_LISTEN=127.0.0.1:4318
Environment=PATH=%h/.cala/bin:%h/.local/bin:%h/.cargo/bin:/usr/local/bin:/usr/bin:/bin
$source_env
Restart=on-failure
RestartSec=5
[Install]
WantedBy=default.target
UNIT
systemctl --user daemon-reload
systemctl --user enable --now cala-core.service
for i in {1..60}; do
  if "$cli" extension list >/dev/null 2>&1; then
    for service in "$@"; do "$cli" extension install "$service"; done
    "$cli" extension list
    exit 0
  fi
  sleep 0.5
done
journalctl --user -u cala-core.service -n 30 --no-pager
exit 1
