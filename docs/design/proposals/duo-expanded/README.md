# Duo expanded workspace — proposal

Status: approved by the user (开始改吧), implemented 2026-12-02. This replaces the previous single-column expanded-screen direction. Shared board, Session and tools components remain in use.

[Concept](concept-v1.png) is an imagegen composition, not a measured screenshot or acceptance evidence. Its example test results, counts and context usage are illustrative. Exact proportions and touch targets require the shared interactive prototype.

## Layout

- Compact outer screen: approved Needs You / Projects navigation, project list → board → Task Session.
- Wide inner screen: reuse desktop workspace composition. Collapse project navigation to a compact rail; project title opens quick switching. Show three stages side by side. Opening a Task gives Session the workspace; opening an artifact places existing tools alongside the conversation. Closing Session restores board scroll and selection.
- Narrower inner screen: navigation becomes a drawer. Session uses the available width; tools replace the conversation temporarily and Back restores the draft and transcript position. Board retains readable stage widths with horizontal scrolling and stage shortcuts rather than compressing three columns below usable card widths.
- Layout follows available CSS width, independently of touch capability and the `/mobile` transport entry. Touch controls retain adequate hit areas. Desktop setup capabilities do not appear merely because the viewport grew.

## Continuity and states

Keep Space, project, Task, pending-request focus, draft, board/list scroll, transcript position and selected artifact across folding and rotation. Resize must not create another Session or restart its data subscription. Keyboard opening changes usable height without resetting layout/navigation. A tools pane hidden for space remains available through the same toggle.

Use existing loading, empty, offline, error and disabled request states; preserve retry actions and prevent stale request actions after resolution. Long titles truncate in navigation and wrap in cards. New-task composer, project switching and request actions keep existing business semantics. Desktop top-search behavior is outside this proposal.

## Prototype acceptance

Verify actual-size alignment, padding, long titles, touch targets, dark/light themes, viewport transitions with unsent drafts, returned scroll positions, keyboard visibility and all four safe-area edges. Test shared Web and desktop builds. Chrome viewport and actual Electron acceptance passed; iPhone Duo hardware and Safari system-keyboard acceptance remain outstanding.

WebKit documents these Safari CSS viewport sizes: outer portrait 382 × 580–618, inner portrait 669 × 867–902, inner landscape 951 × 585–620, split-window 385 × 571–609. These are validation cases, not hardware-specific breakpoints. Choose breakpoints from measured component minimum widths.

Source: https://webkit.org/blog/18486/webkit-features-for-safari-27-1/

## Implementation and verification · 2026-12-02

- Container queries expand the existing shell: navigation drawer from 640px; icon rail from 940px; three 272px minimum lanes fit without horizontal overflow when board width reaches 840px. Session conversation and tools share space from 800px of Session width. Input type never selects layout width.
- Compact viewport keeps the approved bottom navigation. Expanded layout keeps project quick switching and puts creation in the header. Tool access is a direct 44px button. Settings remains secondary.
- Resizing retains mounted Session, unsent draft and file tabs; a round trip retained transcript scroll at 120px. Returning from Session restores board scroll, including the bottom of a 25-topic board (10976px before and after). Project list scroll return also passed.
- Long titles scroll within a bounded header, leaving the composer visible in a simulated 272px keyboard viewport. All visible Session header controls tested at least 44 × 44px, with no overlap.
- Brand artwork is embedded in the shared HTML, so the Core `/mobile` entry requires no separate asset route.
- Chrome tested the 10 published Duo viewport combinations plus 320px, portrait and landscape safe-area insets, simulated keyboard at outer/inner portrait/inner landscape widths, drawer Escape, horizontal stage shortcuts, light/dark, and desktop → inner → outer → desktop continuity. Generated preview and raised artifacts are synchronized.
- Isolated real Core: pairing, exact request approval, multiple pending requests, dispatch, answer, stop/resume, Space switching, project scroll return, revocation and expanded tools. Actual Electron: three-stage board, shared Session open/close, settings and both pairing QR modes. TypeScript and 24 existing tests passed. Two local callback tests initially hit sandbox port restrictions; their permitted rerun passed.
- Actual screenshots: [board](actual-board.png), [Session with document](actual-session.png), [portrait](actual-portrait.png), [dark](actual-dark.png).

These checks use Chrome emulation and an actual Electron process, not an iPhone Duo device. Public HTTPS and system Safari keyboard behavior are not claimed as tested.
