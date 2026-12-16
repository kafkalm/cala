# Cala Setup

## Current behavior

- Desktop and browser use the same React page and real Core APIs. An unpaired browser first connects to Core; there are no preview branches or demo records.
- Setup opens on first use in Electron and desktop browsers and can be reopened from the desktop menu or `/app#setup`. The iOS app and phone browsers open the workspace directly after pairing, including when following a Setup link. Desktop completion is stored under Electron userData; browser completion uses the existing browser preference store.
- Setup starts with Environment, followed by Accounts & API and desktop permissions when supported. Installation and permissions are optional; each step can be selected directly.
- The [approved connector layout](connector-tabs.png) splits Tools and Agent into separate tabs per review. Continue visits Agent → Tools → Connectors before advancing to Accounts & API. Back reverses the sequence. Tab changes preserve selections.
- Feishu and Slack have individual install actions and an info popover. Skipping downloads nothing. Settings → Connections offers the same action before QR or credential entry.
- Git and Agent availability comes from Core. Agent installation uses its managed official installer. On local macOS, Git installation opens Apple Command Line Tools. Other hosts expose the official Git download page.
- Provider forms reuse the existing subscription/API components. Real authentication is only initiated by the user.
- Desktop component installation, permission requests and system settings are separate explicit actions. Startup itself does not prompt for permissions.
- Setup uses the approved desktop two-column layout with a shared cove panorama behind both columns. The theme control switches between the [daytime cove](cove-styles/12-jelly-sea-panorama.png) and [moonlit cove](cove-styles/12-jelly-sea-night.jpg), including when following the system theme.
- The [language map](../language-map/README.md) has seven locale choices. Setup-owned text is translated; shared Provider forms retain their existing Chinese/English behavior. There is no separate narrow Setup layout.

## Verification

- Frontend build, TypeScript, native Setup unit tests, and real Core + Chromium + Electron smoke flow.
- Real installation detection, steps, provider menu, completion and reload; theme preferences and seven language selections; keyboard focus, outside dismissal, map bounds and label alignment.
- Installers and permission requests are verified through bridge tests. A fresh-machine installation and real provider authorization were not performed during this UI acceptance.
- [Current browser light](../language-map/implemented-light.png), [dark](../language-map/implemented-dark.png), and [desktop](../language-map/implemented-desktop.png).
