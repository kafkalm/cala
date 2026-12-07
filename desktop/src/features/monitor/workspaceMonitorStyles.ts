const STYLE_ID = 'cala-workspace-monitor-styles';

export const workspaceMonitorCss = /* css */ `
/* ==========================================================================
   WorkspaceMonitor — Calibrated Tide Instrument Rail
   Self-contained styles scoped to .wm-* to stay conflict-free with quiet-tide.css
   ========================================================================== */

.workspace-app {
  --wm-ease: cubic-bezier(0.22, 1, 0.36, 1);
  --wm-rail-bg: linear-gradient(180deg, rgb(255 255 255 / 74%), rgb(246 248 253 / 58%));
  --wm-rail-border: rgb(92 99 125 / 17%);
  --wm-rail-border-hover: rgb(92 99 125 / 28%);
  --wm-rail-rim: rgb(255 255 255 / 92%);
  --wm-rail-shadow:
    0 1px 2px rgb(24 34 64 / 4%),
    0 4px 14px -4px rgb(24 34 64 / 7%),
    inset 0 1px 0 var(--wm-rail-rim);

  --wm-cell-hover: rgb(90 99 130 / 8%);
  --wm-cell-active: rgb(90 99 130 / 13%);
  --wm-divider: rgb(92 99 125 / 16%);
  --wm-track: rgb(92 99 125 / 20%);

  --wm-ink: #252834;
  --wm-muted: #626776;
  --wm-faint: #8b90a0;

  --wm-accent: #5564e8;
  --wm-accent-soft: rgb(85 100 232 / 12%);
  --wm-accent-ring: rgb(85 100 232 / 34%);

  --wm-green: #2d8a5e;
  --wm-green-soft: rgb(45 138 94 / 12%);

  --wm-amber: #d98218;
  --wm-amber-text: #8c3d14;
  --wm-amber-bg: linear-gradient(180deg, #fff7e3, #ffedd0);
  --wm-amber-bg-hover: linear-gradient(180deg, #fff1cf, #ffe3b5);
  --wm-amber-border: rgb(217 130 24 / 36%);
  --wm-amber-rim: rgb(255 255 255 / 80%);
  --wm-amber-ring: rgb(217 130 24 / 36%);
  --wm-amber-well: rgb(217 130 24 / 12%);

  --wm-pop-bg: linear-gradient(160deg, rgb(255 255 255 / 94%), rgb(246 247 253 / 90%));
  --wm-pop-border: rgb(92 99 125 / 20%);
  --wm-pop-shadow:
    0 2px 6px rgb(20 30 56 / 5%),
    0 18px 42px -10px rgb(20 30 56 / 18%),
    inset 0 1px 0 rgb(255 255 255 / 92%);

  --wm-switch-track: rgb(108 116 154 / 20%);
  --wm-switch-thumb: #ffffff;
}

.workspace-app[data-theme="dark"] {
  --wm-rail-bg: linear-gradient(180deg, rgb(45 49 63 / 80%), rgb(34 37 49 / 74%));
  --wm-rail-border: rgb(196 212 245 / 13%);
  --wm-rail-border-hover: rgb(196 212 245 / 22%);
  --wm-rail-rim: rgb(226 236 255 / 11%);
  --wm-rail-shadow:
    0 2px 6px rgb(0 0 0 / 28%),
    0 6px 18px -6px rgb(0 0 0 / 36%),
    inset 0 1px 0 var(--wm-rail-rim);

  --wm-cell-hover: rgb(214 222 250 / 8%);
  --wm-cell-active: rgb(214 222 250 / 13%);
  --wm-divider: rgb(196 212 245 / 12%);
  --wm-track: rgb(196 212 245 / 20%);

  --wm-ink: #eceef4;
  --wm-muted: #989dab;
  --wm-faint: #6f7484;

  --wm-accent: #8292ff;
  --wm-accent-soft: rgb(130 146 255 / 18%);
  --wm-accent-ring: rgb(130 146 255 / 44%);

  --wm-green: #58c992;
  --wm-green-soft: rgb(88 201 146 / 16%);

  --wm-amber: #f3ad43;
  --wm-amber-text: #ffd694;
  --wm-amber-bg: linear-gradient(180deg, rgb(124 82 32 / 58%), rgb(92 60 22 / 60%));
  --wm-amber-bg-hover: linear-gradient(180deg, rgb(142 94 36 / 68%), rgb(106 68 24 / 68%));
  --wm-amber-border: rgb(243 173 67 / 34%);
  --wm-amber-rim: rgb(255 232 190 / 16%);
  --wm-amber-ring: rgb(243 173 67 / 44%);
  --wm-amber-well: rgb(243 173 67 / 16%);

  --wm-pop-bg: linear-gradient(160deg, rgb(42 46 60 / 95%), rgb(31 34 46 / 94%));
  --wm-pop-border: rgb(196 212 245 / 16%);
  --wm-pop-shadow:
    0 4px 12px rgb(0 0 0 / 38%),
    0 22px 52px -10px rgb(0 0 0 / 60%),
    inset 0 1px 0 rgb(226 236 255 / 13%);

  --wm-switch-track: rgb(14 16 24 / 52%);
  --wm-switch-thumb: #f5f7ff;
}

/* Outer host placement inside .workspace-header */
.wm-monitor {
  display: flex;
  align-items: center;
  justify-self: end;
  margin-left: auto;
  min-width: 0;
  max-width: 100%;
  -webkit-user-select: none;
  user-select: none;
}

/* Unified 38px precision instrument rail */
.wm-rail {
  display: flex;
  align-items: center;
  height: 38px;
  max-width: 100%;
  padding: 3px;
  gap: 2px;
  border-radius: 13px;
  border: 1px solid var(--wm-rail-border);
  background: var(--wm-rail-bg);
  backdrop-filter: blur(18px) saturate(1.35);
  -webkit-backdrop-filter: blur(18px) saturate(1.35);
  box-shadow: var(--wm-rail-shadow);
  transition: border-color 180ms var(--wm-ease), box-shadow 180ms var(--wm-ease);
}

.wm-rail:hover {
  border-color: var(--wm-rail-border-hover);
}

.wm-metrics {
  display: flex;
  align-items: center;
  gap: 2px;
  margin: 0;
  padding: 0;
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: none;
}

.wm-metrics::-webkit-scrollbar {
  display: none;
}

/* Delicate vertical tick separator inside the rail */
.wm-divider {
  flex: none;
  width: 1px;
  height: 16px;
  margin-inline: 2px;
  background: linear-gradient(
    to bottom,
    transparent,
    var(--wm-divider) 28%,
    var(--wm-divider) 72%,
    transparent
  );
  pointer-events: none;
}

/* Individual telemetry cell (nested radius: 13 - 4 = 9px) */
.wm-cell {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  flex: none;
  height: 30px;
  padding: 0 10px;
  border-radius: 9px;
  color: var(--wm-ink);
  transition: background-color 150ms var(--wm-ease), color 150ms var(--wm-ease);
}

.wm-cell:hover {
  background: var(--wm-cell-hover);
}

.wm-cell[data-empty="true"] {
  color: var(--wm-muted);
}

.wm-cell-body {
  display: inline-flex;
  align-items: baseline;
  gap: 5px;
  min-width: 0;
  margin: 0;
}

.wm-val {
  display: inline-flex;
  align-items: baseline;
  font-size: 12.5px;
  font-weight: 600;
  line-height: 1;
  font-variant-numeric: tabular-nums;
  letter-spacing: 0;
  color: currentColor;
  white-space: nowrap;
}

.wm-cell[data-empty="true"] .wm-val {
  font-weight: 500;
  color: var(--wm-faint);
}

.wm-partial {
  display: inline-block;
  margin-left: 1px;
  font-size: 10px;
  font-weight: 600;
  line-height: 1;
  color: var(--wm-accent);
  vertical-align: super;
  opacity: 0.9;
}

.wm-label {
  font-size: 11px;
  font-weight: 450;
  line-height: 1;
  color: var(--wm-muted);
  white-space: nowrap;
}

/* Micro-instrument glyph container */
.wm-glyph {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  color: var(--wm-muted);
}

.wm-cell[data-kind="monitorUsage"][data-active="true"] .wm-glyph {
  color: var(--wm-ink);
}

.wm-cell[data-kind="monitorRate"][data-active="true"] .wm-glyph {
  color: var(--wm-accent);
}

.wm-cell[data-kind="monitorRunning"][data-active="true"] .wm-glyph {
  color: var(--wm-accent);
}

.wm-cell[data-kind="monitorDelivered"][data-active="true"] .wm-glyph,
.wm-cell[data-kind="monitorDelivered"][data-active="true"] .wm-val {
  color: var(--wm-green);
}

/* Layered token stack */
.wm-token-svg {
  display: block;
  width: 16px;
  height: 16px;
}

/* Analog Chronometer Tachometer SVG */
.wm-dial-svg {
  display: block;
  width: 18px;
  height: 13px;
  overflow: visible;
}

.wm-dial-track {
  fill: none;
  stroke: var(--wm-track);
  stroke-width: 1.75;
  stroke-linecap: round;
}

.wm-dial-arc {
  fill: none;
  stroke: var(--wm-accent);
  stroke-width: 1.85;
  stroke-linecap: round;
  transition: stroke-dashoffset 280ms var(--wm-ease), opacity 200ms var(--wm-ease);
}

.wm-dial-hand {
  stroke: var(--wm-faint);
  stroke-width: 1.3;
  stroke-linecap: round;
  transition: stroke 200ms var(--wm-ease);
}

.wm-dial-hand[data-active="true"] {
  stroke: var(--wm-accent);
}

.wm-dial-pivot {
  fill: var(--wm-faint);
  transition: fill 200ms var(--wm-ease);
}

.wm-dial-pivot[data-active="true"] {
  fill: var(--wm-accent);
}

/* Harmonic Running Equalizer */
.wm-eq {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 2px;
  width: 14px;
  height: 14px;
}

.wm-eq i {
  display: block;
  width: 2px;
  height: 3px;
  border-radius: 999px;
  background: var(--wm-track);
  transform-origin: center;
  transition: height 220ms var(--wm-ease), background-color 220ms var(--wm-ease);
}

.wm-eq[data-active="true"] i {
  background: var(--wm-accent);
  height: 8px;
}

.wm-eq[data-active="true"] i:nth-child(2) {
  height: 12px;
}

.wm-eq[data-active="true"] i:nth-child(3) {
  height: 6px;
}

@media (prefers-reduced-motion: no-preference) {
  .wm-eq[data-active="true"] i {
    animation: wm-eq-wave 1.5s ease-in-out infinite alternate;
  }
  .wm-eq[data-active="true"] i:nth-child(2) {
    animation-delay: -0.5s;
  }
  .wm-eq[data-active="true"] i:nth-child(3) {
    animation-delay: -0.95s;
  }
}

@keyframes wm-eq-wave {
  from { transform: scaleY(0.42); }
  to { transform: scaleY(1); }
}

/* Delivered Seal Ring SVG */
.wm-seal-svg {
  display: block;
  width: 14px;
  height: 14px;
}

/* Pending Interactive Signal Capsule — Focal Actionable Moment */
.wm-pending-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex: none;
  height: 30px;
  padding: 0 9px 0 10px;
  border: 1px solid transparent;
  border-radius: 9px;
  background: transparent;
  color: var(--wm-muted);
  font: inherit;
  cursor: pointer;
  transition:
    background-color 150ms var(--wm-ease),
    border-color 150ms var(--wm-ease),
    color 150ms var(--wm-ease),
    box-shadow 150ms var(--wm-ease),
    transform 120ms var(--wm-ease);
}

.wm-pending-btn:hover {
  background: var(--wm-cell-hover);
  color: var(--wm-ink);
}

.wm-pending-btn:active {
  transform: scale(0.975);
}

.wm-pending-btn[data-popup-open] {
  background: var(--wm-cell-active);
  color: var(--wm-ink);
}

.wm-pending-btn:focus-visible {
  outline: 2px solid var(--wm-accent);
  outline-offset: 1px;
  box-shadow: none;
}

/* Active Attention State — Warm Sculpted Amber Keycap */
.wm-pending-btn[data-active="true"] {
  background: var(--wm-amber-bg);
  border-color: var(--wm-amber-border);
  color: var(--wm-amber-text);
  box-shadow:
    inset 0 1px 0 var(--wm-amber-rim),
    0 1px 3px rgb(217 130 24 / 12%);
}

.wm-pending-btn[data-active="true"]:hover,
.wm-pending-btn[data-active="true"][data-popup-open] {
  background: var(--wm-amber-bg-hover);
  border-color: var(--wm-amber);
}

.wm-pending-btn[data-active="true"]:focus-visible {
  outline: 2px solid var(--wm-amber);
  outline-offset: 1px;
  box-shadow: inset 0 1px 0 var(--wm-amber-rim);
}

.wm-pending-btn[data-active="true"] .wm-label {
  color: color-mix(in oklab, var(--wm-amber-text) 82%, transparent);
}

/* Signal Beacon Dot */
.wm-beacon {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 10px;
  height: 10px;
  flex: none;
}

.wm-beacon-core {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  border: 1.4px solid var(--wm-faint);
  background: transparent;
  transition: background-color 180ms var(--wm-ease), border-color 180ms var(--wm-ease);
}

.wm-beacon[data-active="true"] .wm-beacon-core {
  border-color: transparent;
  background: var(--wm-amber);
}

.wm-beacon-ring {
  position: absolute;
  inset: 0;
  border-radius: 50%;
  border: 1.2px solid var(--wm-amber);
  opacity: 0;
  pointer-events: none;
}

@media (prefers-reduced-motion: no-preference) {
  .wm-pending-btn .wm-beacon[data-active="true"] .wm-beacon-ring {
    animation: wm-beacon-pulse 2.8s cubic-bezier(0.22, 1, 0.36, 1) infinite;
  }
}

@keyframes wm-beacon-pulse {
  0% {
    transform: scale(0.65);
    opacity: 0.72;
  }
  70% {
    transform: scale(1.65);
    opacity: 0;
  }
  100% {
    transform: scale(1.65);
    opacity: 0;
  }
}

.wm-chevron {
  flex: none;
  opacity: 0.6;
  transition: transform 180ms var(--wm-ease), opacity 150ms var(--wm-ease);
}

.wm-pending-btn:hover .wm-chevron,
.wm-pending-btn[data-popup-open] .wm-chevron {
  opacity: 0.95;
}

.wm-pending-btn[data-popup-open] .wm-chevron {
  transform: rotate(180deg);
}

/* Docked Configure Button (nested end-cap inside rail) */
.wm-config-btn {
  display: inline-grid;
  place-items: center;
  flex: none;
  width: 30px;
  height: 30px;
  padding: 0;
  border: 1px solid transparent;
  border-radius: 9px;
  background: transparent;
  color: var(--wm-muted);
  cursor: pointer;
  transition:
    background-color 150ms var(--wm-ease),
    color 150ms var(--wm-ease),
    border-color 150ms var(--wm-ease),
    transform 120ms var(--wm-ease);
}

.wm-config-btn:hover {
  background: var(--wm-cell-hover);
  color: var(--wm-ink);
}

.wm-config-btn:active {
  transform: scale(0.94);
}

.wm-config-btn[data-popup-open] {
  background: var(--wm-accent-soft);
  color: var(--wm-accent);
  border-color: color-mix(in oklab, var(--wm-accent) 30%, transparent);
}

.wm-config-btn:focus-visible {
  outline: 2px solid var(--wm-accent);
  outline-offset: 1px;
  box-shadow: none;
}

/* ==========================================================================
   Popovers (Pending Queue & Configure Metrics)
   ========================================================================== */

.wm-popover.base-popup {
  padding: 10px;
  border-radius: 16px;
  border: 1px solid var(--wm-pop-border);
  background: var(--wm-pop-bg);
  color: var(--wm-ink);
  backdrop-filter: blur(26px) saturate(1.3);
  -webkit-backdrop-filter: blur(26px) saturate(1.3);
  box-shadow: var(--wm-pop-shadow);
  overflow: auto;
  max-height: min(76dvh, var(--available-height, 76dvh));
  transform-origin: var(--transform-origin, top right);
  -webkit-user-select: none;
  user-select: none;
}

@media (prefers-reduced-motion: no-preference) {
  .wm-popover.base-popup {
    transition: opacity 160ms var(--wm-ease), transform 200ms var(--wm-ease);
  }
  .wm-popover.base-popup:is([data-starting-style], [data-ending-style]) {
    opacity: 0;
    transform: translateY(-4px) scale(0.97);
  }
}

.wm-pending-pop {
  width: min(352px, calc(100vw - 16px));
}

.wm-config-pop {
  width: min(304px, calc(100vw - 16px));
}

.wm-pop-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 4px 6px 10px;
  margin-bottom: 6px;
  border-bottom: 1px solid var(--wm-divider);
}

.wm-pop-head h2 {
  margin: 0;
  font-size: 12.5px;
  font-weight: 600;
  line-height: 1.2;
  color: var(--wm-ink);
}

.wm-pop-count {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 22px;
  height: 20px;
  padding: 0 7px;
  border-radius: 999px;
  background: var(--wm-cell-hover);
  color: var(--wm-muted);
  font-size: 11px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.wm-pop-count[data-active="true"] {
  background: var(--wm-amber-well);
  color: var(--wm-amber-text);
}

.wm-pop-close {
  display: inline-grid;
  place-items: center;
  width: 26px;
  height: 26px;
  padding: 0;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--wm-muted);
  cursor: pointer;
  transition: background-color 140ms var(--wm-ease), color 140ms var(--wm-ease);
}

.wm-pop-close:hover {
  background: var(--wm-cell-hover);
  color: var(--wm-ink);
}

.wm-pop-close:focus-visible {
  outline: 2px solid var(--wm-accent);
  outline-offset: 1px;
  box-shadow: none;
}

/* Pending List Items */
.wm-pending-items {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.wm-pending-item {
  display: grid;
  grid-template-columns: 28px minmax(0, 1fr) auto 14px;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 9px 8px;
  border: 0;
  border-radius: 10px;
  background: transparent;
  color: var(--wm-ink);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: background-color 140ms var(--wm-ease), transform 120ms var(--wm-ease);
}

.wm-pending-item:hover {
  background: var(--wm-cell-hover);
}

.wm-pending-item:active {
  transform: scale(0.99);
}

.wm-pending-item:focus-visible {
  outline: 2px solid var(--wm-amber);
  outline-offset: -2px;
  background: var(--wm-cell-hover);
  box-shadow: none;
}

.wm-pending-icon {
  display: inline-grid;
  place-items: center;
  width: 28px;
  height: 28px;
  border-radius: 8px;
  background: var(--wm-amber-well);
  color: var(--wm-amber-text);
}

.wm-pending-copy {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.wm-pending-copy b {
  display: block;
  font-size: 12px;
  font-weight: 550;
  line-height: 1.3;
  color: var(--wm-ink);
  overflow-wrap: anywhere;
}

.wm-pending-copy small {
  display: block;
  font-size: 10.5px;
  line-height: 1.25;
  color: var(--wm-muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.wm-pending-tag {
  font-style: normal;
  font-size: 10.5px;
  font-weight: 550;
  line-height: 1;
  padding: 4px 7px;
  border-radius: 7px;
  background: var(--wm-amber-well);
  color: var(--wm-amber-text);
  white-space: nowrap;
}

.wm-pending-go {
  color: var(--wm-faint);
  transition: transform 160ms var(--wm-ease), color 160ms var(--wm-ease);
}

.wm-pending-item:hover .wm-pending-go,
.wm-pending-item:focus-visible .wm-pending-go {
  color: var(--wm-amber-text);
  transform: translate(1.5px, -1.5px);
}

.wm-pending-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 24px 12px;
  color: var(--wm-muted);
  font-size: 12px;
}

.wm-pending-empty svg {
  color: var(--wm-green);
  opacity: 0.78;
}

/* Metrics Configuration Fieldsets */
.wm-config-group {
  margin: 0;
  padding: 2px 0;
  border: 0;
  min-width: 0;
}

.wm-config-group + .wm-config-group {
  margin-top: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--wm-divider);
}

.wm-config-group legend {
  padding: 2px 8px 6px;
  font-size: 11px;
  font-weight: 550;
  color: var(--wm-muted);
}

.wm-option {
  display: grid;
  grid-template-columns: 20px minmax(0, 1fr) auto auto;
  align-items: center;
  gap: 10px;
  min-height: 38px;
  padding: 5px 8px;
  border-radius: 10px;
  cursor: pointer;
  transition: background-color 140ms var(--wm-ease);
}

.wm-option:hover {
  background: var(--wm-cell-hover);
}

.wm-option-glyph {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--wm-muted);
}

.wm-option-glyph[data-kind="monitorUsage"][data-active="true"] {
  color: var(--wm-ink);
}

.wm-option-glyph[data-kind="monitorRate"][data-active="true"],
.wm-option-glyph[data-kind="monitorRunning"][data-active="true"] {
  color: var(--wm-accent);
}

.wm-option-glyph[data-kind="monitorDelivered"][data-active="true"] {
  color: var(--wm-green);
}

.wm-option-name {
  font-size: 12px;
  font-weight: 500;
  color: var(--wm-ink);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.wm-option-reading {
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  color: var(--wm-faint);
  white-space: nowrap;
}

/* Precision Toggle Switch */
.wm-switch {
  appearance: none;
  -webkit-appearance: none;
  position: relative;
  display: inline-flex;
  align-items: center;
  width: 34px;
  height: 20px;
  margin: 0;
  padding: 2px;
  border: 1px solid var(--wm-rail-border);
  border-radius: 999px;
  background: var(--wm-switch-track);
  cursor: pointer;
  transition: background-color 180ms var(--wm-ease), border-color 180ms var(--wm-ease);
}

.wm-switch::before {
  content: "";
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: var(--wm-switch-thumb);
  box-shadow: 0 1px 2.5px rgb(18 22 38 / 24%);
  transform: translateX(0);
  transition: transform 180ms var(--wm-ease);
}

.wm-switch:checked {
  background: var(--wm-accent);
  border-color: var(--wm-accent);
}

.wm-switch:checked::before {
  transform: translateX(14px);
}

.wm-switch:focus-visible {
  outline: 2px solid var(--wm-accent);
  outline-offset: 2px;
  box-shadow: none;
}

@media (forced-colors: active) {
  .wm-switch {
    appearance: auto;
  }
  .wm-switch::before {
    display: none;
  }
}

/* Responsive Adjustments */
@media (max-width: 78rem) {
  .wm-cell {
    padding: 0 8px;
    gap: 6px;
  }
  .wm-pending-btn {
    padding: 0 8px;
  }
}

@media (max-width: 44rem) {
  .workspace-header .wm-monitor {
    grid-column: 1 / -1;
    grid-row: 2;
    justify-self: stretch;
    margin-left: 0;
  }
  .wm-rail {
    width: 100%;
    justify-content: space-between;
  }
  .wm-metrics {
    flex: 1;
  }
}

/* Accessibility & Reduced Preferences */
@media (prefers-reduced-motion: reduce) {
  .wm-rail,
  .wm-cell,
  .wm-pending-btn,
  .wm-config-btn,
  .wm-chevron,
  .wm-pending-item,
  .wm-pending-go,
  .wm-switch,
  .wm-switch::before,
  .wm-dial-arc {
    transition: none;
  }
  .wm-pending-btn:active,
  .wm-config-btn:active,
  .wm-pending-item:active {
    transform: none;
  }
}

@media (prefers-reduced-transparency: reduce) {
  .wm-rail,
  .wm-popover.base-popup {
    background: var(--card);
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }
}
`;

export function ensureMonitorStyles() {
  if (typeof document === 'undefined') return;
  let el = document.getElementById(STYLE_ID) as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement('style');
    el.id = STYLE_ID;
    el.textContent = workspaceMonitorCss;
    document.head.appendChild(el);
  }
}
