# Marketing review: story, first impression, brand, shareability

*There is no go-to-market. This review treats "marketing" as "does the app sell itself to the person using it": the first impression, the feeling of craft, and whether the output makes people want to show it off.*

## The story we should be telling (inside the app)

**"Plant a continent. Run 400 million years. Meet the world that results."**

Three beats, each a screen moment:
1. **Plant:** place cratons on a blank, softly lit globe (Continents step).
2. **Watch:** plates drift, collide and rift in a few seconds (Phase H).
3. **Meet:** the finished world fades in with satellite colours, rivers and labels, and the camera glides to the largest continent and names it.

Today beat 1 is buried in step 3 of 7, beat 2 happens on a globe that is mostly in shadow, and beat 3 has no ceremony: the satellite layer just swaps in.

## First impression audit

| Moment | What the user sees | Evidence | Verdict |
|---|---|---|---|
| Launch | A black screen with a thin sunlit crescent of an empty globe, "Untitled world", seed `terraforge`, 7 tiny pill buttons and four sliders. The timeline area takes 30% of the screen and says "No history yet" | `walkthrough/01-launch.png` | **Weak.** The best-looking thing the app can make (a lit, cloudy, river-veined planet like `globe/07-clean-sat.png`) is nowhere on screen |
| Preset | A `<select>` reading "Choose a preset…". Picking one silently overwrites every setting | `SetupPanel.tsx` (preset select) | Presets are the hook. They deserve image cards |
| Plate preview | Saturated red/green/orange plate fills (as in MS Paint) | `walkthrough/03-atmosphere.png` | Off-brand, and red/green is not colour-blind safe |
| History run | The globe stays on the plate preview. In older runs, the globe was dark with only coastlines | `globe/progress.png`, `walkthrough/06-history-running.png` | The most cinematic part of the product is the least cinematic on screen |
| Finished world | A good-looking satellite globe, but the camera does not move, no label appears, and dev-ish debug layers sit in the Layers list | `walkthrough/13-finished.png` | Good output, no ceremony |
| Chronicle | Prose in a serif font with linked place names. Genuinely charming | `chronicle/extreme-03-era-snapshot.png` | **Strong.** The in-world-historian voice is a differentiator |
| History book PDF | A clean A4 book, but the contents page lists "Dunmordora"/"Dunmorora" 15 times under one civilization | `chronicle/extreme-pdf-p-002.png` | One bug makes a delightful artifact look machine-made ([proposals/14-chronicle-polish.md](proposals/14-chronicle-polish.md)) |
| Poster | A GIS-style equirectangular map with labels | `bugfix/08-poster-labels-settlements-hillshade.png` | Functional, not frame-worthy. It needs a "fantasy atlas" style |

## Brand and naming

- **Name:** "Terracana World Builder" is good. "Terracana" alone is the brand, and "World Builder" is a descriptor that should be smaller.
- **Legacy names to retire:**
  - `terraforge` as the default seed (`packages/engine-api/src/config.ts:115`), the IndexedDB name (`packages/engine-api/src/wasm.ts:73`), `__terraforge` (`apps/ui/src/dev.ts:13`) and the `.terraforge` extension (keep it readable, stop writing it).
  - The default seed should be a generated evocative phrase. `randomSeed()` already makes "amber-fjord-42", so use it on launch.
- **Visual identity today:**
  - One accent colour, `#e2553f` (a warm red), on near-black panels (`styles.css:1-18`), with system-ui at 13 px.
  - No logo mark in the app. The brand is text-only "Terracana" in red bold.
  - The look is serviceable "dark dev tool" and could be any app.
  - [proposals/13-visual-identity.md](proposals/13-visual-identity.md) proposes:
    - a planetary palette (deep ocean, terracotta, parchment)
    - a display face for headings and the chronicle
    - a small orbit logo mark
    - an illustrated empty state.
- **Voice:** UI copy is engineer-precise ("Phase F", "Finished world · 400 Myr", "saved, rebuilt on open"). The chronicle shows the product *can* have a voice. Lend a little of that warmth to empty states and completion moments, without being cute in the controls.

## Screenshot-worthiness

What makes a frame shareable: a lit planet limb, clouds or atmosphere, river veins, labels in a nice typeface, and no UI chrome.

- **Already shareable with effort:** `globe/07-clean-sat.png`, `rivers/run3-z9.2-detail.png`, `walkthrough/17b-mountains-detail-z8.png`.
- **Missing:**
  - a **photo mode** that hides the UI, adds an atmosphere glow and vignette, sets the sun angle and exports a PNG at 2–4× resolution with a small "Terracana · seed" caption
  - a **planet card**: a one-image summary of the world (globe render, name, radius, land %, continents, longest river, highest peak, seed/recipe). See [proposals/18-photo-mode-share-card.md](proposals/18-photo-mode-share-card.md).

## Onboarding hooks

1. **"Surprise me"**: one button that randomises a preset and seed, runs history and finishes, delivering a world in about 15 s.
2. **Named starters** (preset cards): "Earth-like", "Pangaea that will break apart", "Archipelago", "Desert world", "Snowball", "Water world", "Hothouse". Each card shows a thumbnail rendered at build time.
3. **A "did you know" while history runs**: one line of geology that relates to what is on screen ("Mountains form where continents collide. Watch the ✕ markers.").
4. **First-finish coach marks**: three pulses on the Layers, Inspector and Timeline areas ("try Köppen climate", "click anywhere", "drag back in time").

## Recommendations (marketing lens, in order)

1. A lit hero globe and welcome screen with preset cards ([01](proposals/01-first-run-welcome.md))
2. A finish "reveal" moment: camera flight, a fade from plates to satellite, the name of the largest continent ([05](proposals/05-progress-and-reveal.md))
3. Photo mode and planet card ([18](proposals/18-photo-mode-share-card.md))
4. Visual identity pass and retiring the legacy name ([13](proposals/13-visual-identity.md))
5. An illustrated "atlas" poster style (part of [06](proposals/06-export-presets.md) / [13](proposals/13-visual-identity.md))
6. Fixing chronicle name collisions so the book reads as authored ([14](proposals/14-chronicle-polish.md))
