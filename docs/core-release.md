# Cala Core

Headless Cala Core binaries for SSH execution hosts. This release does not include a desktop installer.

| Asset | Platform |
| --- | --- |
| `cala-core-macos-aarch64` | macOS, Apple Silicon |
| `cala-core-macos-x86_64` | macOS, Intel |
| `cala-core-linux-aarch64` | Linux, ARM64 |
| `cala-core-linux-x86_64` | Linux, x64 |

Linux binaries are built on Ubuntu 22.04 and require glibc 2.35+ and OpenSSL 3. macOS binaries are built on macOS 15. Each Core binary is built and smoke-tested on its native architecture. `SHA256SUMS` covers all four binaries and the optional downloads.

The SSH installer selects the binary for the host, verifies its checksum, installs it into `~/.cala/bin/cala-core`, and starts Core as the SSH user. The downloaded version matches the connecting Core's version.

Release base URL:

```
https://github.com/kafkalm/cala/releases/download
```

This is the built-in default. Set `CALA_SSH_RELEASE_BASE_URL` in the remote SSH environment only to use a mirror. The installer appends `/v<VERSION>/<ASSET>`.

Code agents and their credentials must be configured on the execution host. Core embeds the web UI. Installing or pairing Core alone downloads no connector or Node runtime.

## Optional connectors

In Setup or Settings → Connections, install only the services this Core will host. The separate `feishu-worker.mjs` and `slack-worker.mjs` assets include their SDKs. If needed, the first install also fetches `cala-node-<os>-<arch>.zip`. Both connectors share the runtime. Core checks each asset against the version's `SHA256SUMS` before installation. Set `CALA_CONNECTOR_RELEASE_BASE_URL` on Core to use a release mirror. Custom IMAP discovery can use Node when available, with manual setup as a fallback.

Browser automation requires its own runtime files and dependencies.

## Publishing

Push a `v<VERSION>` tag matching `workspace.package.version` in `Cargo.toml`. The Core release workflow builds and tests all four assets, then creates a draft release. Publish it after checking the artifacts. Draft assets are not available to anonymous SSH hosts.
