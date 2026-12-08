# Cala Core

Headless Cala Core binaries for SSH execution hosts. This release does not include a desktop installer.

| Asset | Platform |
| --- | --- |
| `cala-core-macos-aarch64` | macOS, Apple Silicon |
| `cala-core-macos-x86_64` | macOS, Intel |
| `cala-core-linux-aarch64` | Linux, ARM64 |
| `cala-core-linux-x86_64` | Linux, x64 |

Linux binaries are built on Ubuntu 22.04 and require glibc 2.35+ and OpenSSL 3. macOS binaries are built on macOS 15. Every asset is built and smoke-tested on its native architecture. `SHA256SUMS` covers all four binaries.

The SSH installer selects the binary for the host, verifies its checksum, installs it into `~/.cala/bin/cala-core`, and starts Core as the SSH user. The downloaded version matches the connecting Core's version.

Release base URL:

```
https://github.com/kafkalm/cala/releases/download
```

Until the default URL is wired into Core, set `CALA_SSH_RELEASE_BASE_URL` to this URL in the remote SSH environment. The installer appends `/v<VERSION>/<ASSET>`.

Code agents and their credentials must be configured on the execution host. Browser automation and Slack/Feishu connector workers require their additional runtime files and dependencies; these standalone binaries do not bundle those workers. The web UI is embedded in Core.

## Publishing

Push a `v<VERSION>` tag matching `workspace.package.version` in `Cargo.toml`. The Core release workflow builds and tests all four assets, then creates a draft release. Publish it after checking the artifacts. Draft assets are not available to anonymous SSH hosts.
