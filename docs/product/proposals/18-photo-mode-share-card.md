# 18: Photo mode and planet card

**Perspectives:** Marketing (screenshot-worthiness), Producer (delight), Customer (Mara: covers and wall prints; Ana: lesson slides)
**Impact:** medium · **Effort:** S–M (3–4 days) · **Tier:** Quick win with high delight

## Problem
- The app can produce beautiful frames (`globe/07-clean-sat.png`, `rivers/run3-z9.2-detail.png`, `walkthrough/17b-mountains-detail-z8.png`), but capturing one means:
  - an OS screenshot with UI chrome
  - or a Poster export, which is a flat projection rather than the globe view the user is looking at.
- There's no one-image summary of a world to share or put on a project page.

## Proposal
### Photo mode (P key, or the camera icon on the map)
- Hides all UI except a thin floating toolbar. The camera remains free (drag, tilt with 3D terrain, zoom).
- **Look controls:**
  - sun azimuth and elevation (reuses "Real sun position" and the terminator plumbing)
  - atmosphere glow (on/off and intensity)
  - vignette, exposure
  - labels (none, major, all)
  - vector overlays (rivers, coastline)
  - a star field background for globe shots.
- **Capture** renders at 1×/2×/4× the viewport (MapLibre `preserveDrawingBuffer` plus a temporary pixel-ratio bump) and saves as PNG. There's an optional small caption: "Kelkarora · Terracana · seed amber-fjord-42".
- **Orbit clip:** records a 10 s turntable as a PNG sequence or WebM (reuses the history-animation export plumbing where possible). A stretch goal.

### Planet card
- A single 1600×900 PNG/SVG:
  - left: a lit globe render centred on the largest continent (an orthographic satellite render from `worldexport`)
  - right: the world name in the display serif ([13](13-visual-identity.md)), then key facts:
    - radius, gravity, day length, tilt
    - land %, continents
    - highest peak, longest river, largest lake
    - climate mix (top 3 Köppen groups as a bar)
    - population and settlements (if any)
    - age (history length)
    - recipe QR / short code.
- It's generated from the world summary used by the reveal card ([05](05-progress-and-reveal.md)), so the data is shared.
- It's available from the world card, the Export recipes ([06](06-export-presets.md)) and the library.

## Mock-up
```
 Photo mode                                         Planet card
┌───────────────────────────────────────────┐     ┌──────────────────────┬──────────────────────┐
│                         ✦  ✧    ✦         │     │                      │ KELKARORA            │
│            ╭───────╮                      │     │     ╭─────────╮      │ 1.00 R⊕ · 9.8 m/s²   │
│          ╱  lit     ╲   (atmosphere glow) │     │    ╱  globe    ╲     │ 24 h day · 23.4° tilt│
│         │  planet    │                    │     │   │  render     │    │ 29 % land · 4 cont.  │
│          ╲          ╱                     │     │    ╲           ╱     │ ▲ Mt Seldurek 7,840 m│
│            ╰───────╯                      │     │     ╰─────────╯      │ ≈ Nasutul 4,100 km   │
│ ┌───────────────────────────────────────┐ │     │                      │ ▇▇▇▅▃ Cfb BWh Dfc …  │
│ │☀ Sun ◐ Glow ▢ Vignette Aa Labels ⦿ 2× │ │     │                      │ 509 M people         │
│ │                     [ Capture ]   ✕   │ │     │  ◯ Terracana         │ recipe: tc1:eJx…     │
│ └───────────────────────────────────────┘ │     └──────────────────────┴──────────────────────┘
└───────────────────────────────────────────┘
```

## Implementation steps
1. **Photo mode state:** add `photoMode: boolean` in `UiSlice`. `App.tsx` hides `TopBar`, `LeftPanel`, `TimelinePanel` and `ChroniclePanel` when it's on (CSS class `.app.photo`). A Resize/`map.resize()` call follows the toggle.
2. **Toolbar:** add `features/photo/PhotoToolbar.tsx`.
   - Atmosphere glow: MapLibre globe `setSky`/fog (supported in MapLibre v5 globe), or a CSS radial-gradient overlay positioned on the globe's screen circle.
   - Vignette: a CSS overlay.
   - Star field: a canvas background behind the map container.
3. **Capture:** temporarily set `map.setPixelRatio(devicePixelRatio * k)`, await `idle`, then `map.getCanvas().toBlob()`. Composite the overlays (vignette, caption) on an offscreen canvas and save through `engine.pickSavePath` + a write command (an existing desktop file-write path), or a download on the web. Restore the pixel ratio afterwards.
4. **Planet card:** a Rust renderer in `crates/worldexport/src/` (new `card.rs`) producing SVG + PNG, with the globe via `worldcore::render` orthographic. Add it as an export kind `planetCard` in `features/export/kinds.ts`.
5. **Recipe QR:** a small pure-Rust QR encoder (`qrcodegen` crate, MIT) embedded in the SVG.

## Acceptance criteria
- Pressing P hides all chrome. Esc restores the previous layout exactly.
- A 2× capture of a 1440×900 viewport produces a 2880×1800 PNG matching the on-screen framing.
- The planet card renders deterministically for a given world (byte-identical SVG), and its facts match the inspector and labels.
- With reduced motion on, the orbit clip is not offered.
