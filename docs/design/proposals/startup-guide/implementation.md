# Cala Setup

## Current behavior

- Desktop and browser use the same React page and real Core APIs. An unpaired browser first connects to Core; there are no preview branches or demo records.
- Setup opens on first use in Electron and desktop browsers and can be reopened from the desktop menu or `/app#setup`. The iOS app and phone browsers open the workspace directly after pairing, including when following a Setup link. Desktop completion is stored under Electron userData; browser completion uses the existing browser preference store.
- Setup starts with Environment, followed by Accounts & API and desktop permissions when supported. Installation and permissions are optional; each step can be selected directly.
- The [approved connector layout](connector-tabs.png) splits Tools and Agent into separate tabs per review. Continue visits Agent → Tools → Connectors before advancing to Accounts & API. Back reverses the sequence. Tab changes preserve selections.
- Feishu and Slack have individual install actions and an info popover. Skipping downloads nothing. Settings → Connections offers the same action before QR or credential entry.
- Git and Agent availability comes from Core. Agent installation uses its managed official installer. On local macOS, Git installation opens Apple Command Line Tools. Other hosts expose the official Git download page.
- Provider forms reuse the existing subscription/API components. Real authentication is only initiated by the user.
- On macOS, [desktop permissions](permissions.png) are optional. The final flow supersedes the left illustration. Without a local CuaDriver installation, only the microphone row appears ([light](microphone.png), [dark](microphone-dark.png)). Install CuaDriver under Tools.
- Configure launches `cua-driver permissions grant`. Setup reads `permissions status --json` on entry, on focus, during the guide and on completion. A missing answer or a result attributed to the caller cannot confirm CuaDriver access.
- Microphone access uses [Electron system preferences](https://www.electronjs.org/docs/latest/api/system-preferences). The first request opens the macOS prompt. After denial the button opens the Microphone pane. The app checks for changes in the background and on return. No startup prompt or recording is needed.
- Setup uses the approved desktop two-column layout with a shared cove panorama behind both columns. The theme control switches between the [daytime cove](../../../../assets/desktop/setup/cove-day.png) and [moonlit cove](../../../../assets/desktop/setup/cove-night.jpg), including when following the system theme.
- The [language map](../language-map/README.md) has seven locale choices. Setup-owned text is translated; shared Provider forms retain their existing Chinese/English behavior. There is no separate narrow Setup layout.

## Verification

- Frontend build, TypeScript, native Setup unit tests, and real Core + Chromium + Electron smoke flow.
- Real installation detection, steps, provider menu, completion and reload; theme preferences and seven language selections; keyboard focus, outside dismissal, map bounds and label alignment.
- The local desktop check covered a Mac with no driver and previously granted microphone access. Installers and permission requests are verified through bridge tests. A fresh-machine installation and real provider authorization were not performed during this UI acceptance.
- [Current browser light](../language-map/implemented-light.png), [dark](../language-map/implemented-dark.png), and [desktop](../language-map/implemented-desktop.png).

<details>
<summary>Setup permissions concept · built-in imagegen prompt</summary>

```text
Use case: ui-mockup. Create a crisp, wide landscape 2.5:1 comparison sheet with TWO equal width tightly cropped views of the same Chinese Cala macOS Setup "桌面权限" panel side by side. Use the input only as visual reference for the pale ice-blue gradient surface, typography, subtle buttons and line icons. Absolutely remove the system settings window and crop away sidebar and footer. Clean quiet macOS style, no panels/cards/shadows. One subtle vertical divider at center. Each half is the same 570px wide UI with equal insets, enough whitespace, exactly two horizontal rows separated by a fine divider. In each half toolbar title 桌面权限 at upper left, refresh icon at right. The rows have outline icons on the left, semibold names and smaller secondary status text directly beneath, and one compact white outlined rounded action button aligned right. All text simplified Chinese, no labels outside the content, no extra copy.
LEFT half shows BEFORE installation. Row 1: monitor outline icon, “桌面操作 · CuaDriver” then on next line muted text “未安装”; right button “安装”. Row 2: microphone line icon, “麦克风” and secondary line “语音输入”; right button “请求授权”.
RIGHT half shows DURING authorization. Row 1: same monitor icon, “桌面操作 · CuaDriver”; below two inline states on one line, small green check “辅助功能” then small grey hollow circle “屏幕录制”; right button “配置权限”. Row 2: same microphone icon and “麦克风” with secondary “语音输入”, at far right small green check with “已授权” instead of button. No intro text, no footer, no repeated rows. Match left and right sizing, dark blue-black type and precise aligned spacing.
```

</details>
