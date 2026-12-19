# 13: Visual identity: palette, type, logo mark, top bar, illustrated atlas style

**Perspectives:** Marketing (brand), CEO C5 (brand debt), PM P44
**Impact:** medium (appeal and pride) · **Effort:** M (5 days, spread out) · **Tier:** Larger bet, incremental

## Problem
- The UI is a generic dark dev-tool theme:
  - one accent colour `#e2553f` on near-black (`styles.css:1-18`)
  - system-ui at 13 px
  - a text-only "Terracana" brand in the top bar.
- Legacy "terraforge" naming remains in places users can see or touch:
  - the default seed (`packages/engine-api/src/config.ts:115`)
  - the `.terraforge` file filter (`LibraryPanel.tsx:77`)
  - the IndexedDB name (`packages/engine-api/src/wasm.ts:73`)
  - the console handle `__terraforge` (`apps/ui/src/dev.ts:13`).
- The top bar spends prime space on "engine 0.13.1 · native · 24 threads".
- The plate preview uses saturated Set1 colours (`walkthrough/03-atmosphere.png`).
- Posters look like GIS output (`bugfix/08-…png`).

## Proposal
### Palette ("Terra & Arcana")
| Token | Value | Use |
|---|---|---|
| `--abyss` | `#070912` | app background |
| `--panel` | `#0f1320` | panels |
| `--panel-2` | `#161c2c` | raised controls |
| `--line` | `#252d42` | borders |
| `--ink` | `#ece6da` (warm parchment white) | primary text |
| `--muted` | `#9198ab` | secondary text |
| `--terracotta` | `#d9603b` | primary actions (evolves today's accent) |
| `--ember` | `#f0b36b` | highlights, selected, playhead |
| `--deep-sea` | `#2b6f9e` | links, info |
| `--moss` | `#6fae7b` | success |
| `--ok/warn/err` | keep the current values | status |

### Type
- **UI:** keep system-ui (Segoe UI Variable on Windows), but raise the base to 14 px and add the UI scale ([10](10-keyboard-and-command-palette.md)).
- **Display:** a humanist serif for headings, world names, the chronicle and posters, for example **Fraunces** or **Cormorant Garamond** (OFL). Bundle it as a WOFF2, and reuse it in the PDF book next to Noto Sans (the book already bundles fonts under the OFL, SPEC §8).
- **Map labels:** already use glyph PBFs (`public/glyphs`). Add an italic serif stack for water names, which matches cartographic convention and is already partly done.

### Logo mark
- A small planet circle crossed by an elliptical orbit with a terracotta → ember gradient (as sketched in `onboarding.svg`).
- Used as the app icon, top-bar mark, welcome screen, poster corner badge and planet card footer.
- Must align with the existing "Terracana brand icon" noted in SPEC v0.4 (check `apps/desktop/src-tauri/icons/`, and redraw it as SVG if it's raster-only).

### Top bar
`[mark] Terracana  ·  Kelkarora •  ·  Finished world, 400 Myr   [status/progress]   [Chronicle] [Timeline] [⋯]`
- Engine, version and threads move into **About** (the ⋯ menu) and a hover on the status area.
- Mock/WEB badges stay (they're useful).

### Plate and setup visuals
- The plate preview uses the new CVD-safe categorical palette ([11](11-colour-blind-palettes.md)) at 70 % saturation over a hillshaded neutral ocean, with seams in `--ember`.
- Seed markers use `--ember` with a soft glow.

### Atlas style (posters and an optional map look)
- A **"Fantasy atlas"** poster style:
  - a parchment background (`#efe4cc`) with a subtle paper texture
  - land as a muted hypsometric tint with hachure-like hillshade
  - sea as a soft blue gradient with coastline ripple lines (2–3 offset strokes)
  - the serif label font, a compass rose, a decorative scale bar and a cartouche title.
- This is the single most "frame-worthy" improvement. It's implemented in `crates/worldexport/src/svg.rs` as a poster `style: "atlas"`.

## Implementation steps
1. **Tokens:** replace the variables in `apps/ui/src/styles.css:1-18` with the token table. Audit hard-coded colours (`grep -n "#[0-9a-f]\{6\}" styles.css`) and map them to tokens.
2. **Fonts:** add `apps/ui/public/fonts/Fraunces.woff2` (or similar, OFL) with `@font-face`. Use it for `.chronicle-text`, `h1/h2` in the welcome, the world card and the library.
3. **Logo:** add `apps/ui/src/assets/mark.svg` and use it in `TopBar.tsx`. Regenerate the desktop icons from the SVG (`pnpm tauri icon`).
4. **Top bar:** move the engine info to an About modal (`components/AboutDialog.tsx`) and keep only the `badge` for WEB/MOCK.
5. **Legacy names:**
   - The default seed comes from `randomSeed()` ([01](01-first-run-welcome.md)); keep `terraforge` in test fixtures.
   - Keep *reading* `.terraforge` files, but drop it from the visible filter label.
   - Migrate the IndexedDB `terraforge` → `terracana` on first web launch (copy, then delete the old one).
   - Rename `__terraforge` to `__terracana` and keep an alias for the e2e scripts (`cdp.mjs` uses `window.__terraforge`).
6. **Atlas poster style:**
   - Add `PosterStyle::{Gis, Atlas}` in `crates/worldexport/src/request.rs`, and the atlas rendering path in `svg.rs` (raster: a tinted desaturated colour map + multiply hillshade; vectors: coast ripple strokes; furniture: cartouche, compass, scale).
   - Add a style dropdown in `ExportPanel.tsx` and the Poster recipe ([06](06-export-presets.md)).
7. **Spec:** update SPEC §9 with a short "Visual language" subsection.

## Acceptance criteria
- No user-visible "terraforge" string in a release build (`grep` the bundle). Existing `.terraforge` files still open.
- The top bar shows no engine or thread info by default, and About shows it.
- The token audit leaves at most 10 hard-coded hex colours in `styles.css`, each with a comment.
- The atlas poster for seed `terraforge` renders deterministically and passes a visual review.
