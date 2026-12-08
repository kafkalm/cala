# Language map

Approved concept: [seven-language world map](approved.png).

Setup uses the shared locale preference and a Base UI radio menu over a local SVG map. No frequent-language row. Native labels and flags identify seven choices; selecting closes the menu. The existing internal settings selector exposes the same locale list.

The mainland outline uses Natural Earth 1:110m land (public domain):
- https://www.naturalearthdata.com/about/terms-of-use/
- https://github.com/nvkelso/natural-earth-vector/blob/master/geojson/ne_110m_land.geojson

`desktop/src/ui/worldLand.ts` contains the bundled outline in an equirectangular projection: x = 20 + (longitude + 180) * 640 / 360; y = 24 + (85 - latitude) * 310 / 145. Antarctica is omitted. No online map dependency, political borders, telemetry, or frequency ranking.

Setup-owned strings have seven language variants. Existing shared provider/settings pages retain their current Chinese/English behavior; untranslated catalog keys fall back to English. This change does not claim full application translation coverage for the five added locales.

Verification: `scripts/smoke_workspace_ui.cjs` exercises all seven choices, keyboard activation and Escape, outside dismissal, persisted locale after reload, non-overlapping labels, and viewport bounds in Chromium and Electron against real Core.

Flags: [flag-icons](https://github.com/lipis/flag-icons), MIT; six flag SVGs are bundled as data URLs in `languageFlags.ts`, with the license beside them. SVGs avoid OS-dependent emoji rendering.

Traditional Chinese has no icon in either Setup or settings. An empty leading slot aligns its text directly under Simplified Chinese; only the first row displays a flag.

The two Chinese script choices form an aligned pair, Traditional directly beneath Simplified. Traditional Chinese has no separate geographic coordinate, pin, or leader line.
