# Cala Core

Headless Cala Core binaries for SSH execution hosts. This release does not include a desktop installer.

| Asset | Platform |
| --- | --- |
| `cala-core-macos-aarch64` | macOS, Apple Silicon |
| `cala-core-macos-x86_64` | macOS, Intel |
| `cala-core-linux-aarch64` | Linux, ARM64 |
| `cala-core-linux-x86_64` | Linux, x64 |

Linux binaries are built on Ubuntu 22.04 and require glibc 2.35+ and OpenSSL 3. macOS binaries are built on macOS 15. Each Core binary is built and smoke-tested on its native architecture. Each platform also ships a matching `cala-cli-<os>-<arch>` for terminals and Cala-launched agents. `SHA256SUMS` covers both binaries for every platform and the optional downloads.

On a new host the SSH installer verifies the Core and CLI checksums, installs `cala-core` and `cala` in `~/.cala/bin`, then starts Core as the SSH user. Existing installations are left in place. For a manual upgrade, place the matching CLI next to Core and name it `cala`. If only the current Core is installed, it provides the same CLI through a temporary `cala` link for each agent process. That fallback does not install a command in the user's shell. The downloaded version matches the connecting Core's version.

Release base URL:

```
https://github.com/kafkalm/cala/releases/download
```

This is the built-in default. Set `CALA_SSH_RELEASE_BASE_URL` in the remote SSH environment only to use a mirror. The installer appends `/v<VERSION>/<ASSET>`.

Code agents and their credentials must be configured on the execution host. Core embeds the web UI. Installing or pairing Core alone downloads no connector or Node runtime.

## Linux user service

For a fresh install, run `bash scripts/install-linux.sh vX.Y.Z feishu slack` as the service user. Use a published tag containing both `cala-core-linux-<arch>` and `cala-cli-linux-<arch>`. Omit either or both service names to skip them. The script verifies the binaries, starts a loopback-only systemd user service and calls the same extension API as the desktop. Run `sudo loginctl enable-linger "$USER"` if the service should run after logout.

For a development checkout, use `--source` instead of the tag. Building from source requires Rust, Node.js and npm. The installer builds the desktop UI before compiling Core. Keep the checkout in place. The service reads optional workers from `connectors/dist` via `CALA_EXTENSION_SOURCE_DIR`. Before matching runtime assets are published, make a compatible Node (e.g. Node 24) available on the host PATH or through NVM.

To connect Feishu through the browser, forward `ssh -L 14318:127.0.0.1:4318 user@host`, run `bash scripts/install-linux.sh pair` on that host and enter the single-use code at `http://127.0.0.1:14318/app`. Open Settings → Connections and scan the Feishu QR. For Slack credentials, use desktop Settings with the paired Core selected.

## Optional connectors

Core upgrades installed connectors with an older or missing version on startup. Source builds use local workers before reconnecting accounts. Release builds fetch the matching version in the background. If the download or checksum verification fails, Core keeps the previous worker and retries on the next startup.

In Setup or Settings → Connections, install only the services this Core will host. The optional CLI asset is named `cala-cli-<os>-<arch>`. Use `~/.cala/bin/cala extension list` to inspect installations and `~/.cala/bin/cala extension update` to update installed services. The separate `feishu-worker.mjs` and `slack-worker.mjs` assets include their SDKs. If needed, the first install also fetches `cala-node-<os>-<arch>.zip`. Both connectors share the runtime. Core checks each asset against the version's `SHA256SUMS` before installation. Set `CALA_CONNECTOR_RELEASE_BASE_URL` on Core to use a release mirror. Custom IMAP discovery can use Node when available, with manual setup as a fallback.

Browser automation requires its own runtime files and dependencies.

## Publishing

Push a `v<VERSION>` tag matching `workspace.package.version` in `Cargo.toml`. The Core release workflow builds and tests all four platform pairs, then creates a draft release. Publish it after checking the artifacts. Draft assets are not available to anonymous SSH hosts.
