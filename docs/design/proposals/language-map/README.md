# Language map

Approved concept: [seven-language world map](approved.png).

Setup uses the shared locale preference and a Base UI radio menu over a local SVG map. No frequent-language row. Native labels and flags identify seven choices; selecting closes the menu. The existing internal settings selector exposes the same locale list.

The mainland outline uses Natural Earth 1:110m land (public domain):
- https://www.naturalearthdata.com/about/terms-of-use/
- https://github.com/nvkelso/natural-earth-vector/blob/master/geojson/ne_110m_land.geojson

[world.inline.svg](../../../../assets/shared/maps/world.inline.svg) contains the bundled outline in an equirectangular projection: x = 20 + (longitude + 180) * 640 / 360; y = 24 + (85 - latitude) * 310 / 145. Antarctica is omitted. No online map dependency, political borders, telemetry, or frequency ranking.

Setup, workspace components and Cala’s Electron menus share seven catalogs under `desktop/src/i18n/locales`. The Electron preload forwards the active locale to the main process. The renderer keeps the preference across reloads. User data and messages from external tools retain their original language. Run `npm --prefix desktop test` to check catalog keys, placeholders and inline UI labels.

Verification: `scripts/smoke_workspace_ui.cjs` exercises all seven choices, keyboard activation and Escape, outside dismissal, persisted locale after reload, non-overlapping labels, and viewport bounds in Chromium and Electron against real Core.

The [six flag SVGs](../../../../assets/shared/flags) come from [flag-icons](https://github.com/lipis/flag-icons) under the [MIT license](../../../../assets/shared/flags/LICENSE). SVGs avoid OS-dependent emoji rendering.

The Setup trigger shows a translation icon until a language is explicitly selected. It then reuses the selected flag across launches. Previously saved locales count as selections.

Traditional Chinese keeps the translation icon on the trigger and has no flag in either menu. An empty leading slot aligns its text directly under Simplified Chinese; only the first row displays a flag.

The two Chinese script choices form an aligned pair, Traditional directly beneath Simplified. Traditional Chinese has no separate geographic coordinate, pin, or leader line.
