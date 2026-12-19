# 10: Keyboard, command palette, undo/redo, UI scale and reduced motion

**Perspectives:** PM P9, P36–P37, P39–P40 (accessibility), Producer (power-user feel)
**Impact:** medium-high · **Effort:** M (5–6 days) · **Tier:** Larger quick-win

## Problem
- Only Esc, Enter and Delete are bound (`map/interactions.ts:127-141`).
- The tab list has `role="tab"` but no arrow-key navigation (`components/LeftPanel.tsx`).
- Only 9 `aria-*` attributes exist across all TSX. Icon buttons ("🎲", "▾", "›", "×") rely on `title`.
- The timeline SVG and era ribbon are mouse-only.
- No undo/redo anywhere.
- The base font is 13 px with no scale setting (`styles.css:4`).
- No `prefers-reduced-motion` handling, even though fly-to, migration animation and the proposed reveal all move the camera.

## Proposal
### Command palette (Ctrl+K)
- A fuzzy-searchable list of every action, layer, panel, export recipe and named feature (merging with label search, `LabelsPanel.tsx` `useSearchIndex`).
- Examples: "Layer: Köppen", "Go to: Seldurek Mountains", "Finish world here", "Fork…", "Export for Unity", "Toggle 3D terrain", "Open chronicle", "Preferences".
- The palette shows each action's shortcut, so it teaches the shortcuts.

### Shortcuts (shown in a `?` cheat sheet overlay)

| Key | Action |
|---|---|
| Ctrl+K | Command palette |
| Ctrl+S / Ctrl+Shift+S | Save / Save as |
| Ctrl+Z / Ctrl+Shift+Z | Undo / Redo (setup edits, seeds, labels, annotations, chronicle renames) |
| 1–9 | Layer favourites (default: Satellite, Elevation, Temperature, Precipitation, Köppen, Biomes, Plates, Population, Steps) |
| G | Globe ↔ flat |
| T | Toggle timeline · **C** toggle chronicle |
| H | Hillshade · **3** 3D terrain |
| ← / → | Timeline: previous/next frame (Shift = next marker) |
| Space | Play/pause (history playback, chronicle playback, month animation) |
| F | Finish world here (when allowed) |
| I / L / M | Inspect / Label / Measure tool |
| Ctrl+F | Search features |
| Alt+1…6 | Left panel tabs |
| ? | Shortcut sheet |

### Undo/redo
A command stack in the store for *user edits* only: config edits, seed place/move/delete, presets, annotations, label renames/hides/moves and chronicle renames/notes. Engine jobs are not undoable, but their results stay reachable through branches.

### Accessibility pass
- Roving tabindex plus arrow keys in the tab list, stepper, segmented controls, chips and timeline marker legend.
- `aria-label` on every icon-only button, `aria-pressed` on toggles and chips, and `aria-live="polite"` on job status and toasts.
- The timeline gets a focusable scrubber (`role="slider"`, `aria-valuenow` in Myr, arrow keys). The era ribbon gets the same.
- A visible focus ring (`:focus-visible`, 2 px accent outline). There is none today.
- **UI scale:** a Preferences setting with 90 / 100 / 115 / 130 %. It sets `--ui-scale` and the root font size. Ctrl+= / Ctrl+− also work.
- **Reduced motion:** respect `prefers-reduced-motion`, with an override in Preferences.
- Contrast check: `--muted #8c94a8` on `--panel #0d1018` is about 6.4:1 (passes AA). The small 11 px muted hint text should be at least 12 px.

### Preferences dialog
Autosave ([02](02-autosave.md)), UI scale, reduced motion, colour-vision palette ([11](11-colour-blind-palettes.md)), units (metric/imperial for distances; °C/°F), history playback, layer favourites.

## Mock-up
```
┌─────────────────────────────────────────────────────┐
│ ⌕  köp                                               │
│─────────────────────────────────────────────────────│
│ ▣ Layer: Köppen climate                         5   │
│ ⌖ Go to: Köppenvale (settlement)                    │
│ ? Glossary: Köppen–Geiger classification            │
│ ⇪ Export: Colour map (Köppen)                       │
└─────────────────────────────────────────────────────┘
```

## Implementation steps
1. **Keymap:** add `apps/ui/src/lib/keymap.ts`, a single registry `{ id, keys, label, when: (s) => boolean, run: () => void }`. Install one `keydown` listener in `App.tsx`. Ignore input targets, as `interactions.ts:128` does. Move the map's Esc/Enter/Delete handling into the registry.
2. **Palette:** add `components/CommandPalette.tsx`, a `Modal` variant with an input and list. Source the commands from the keymap, `LAYER_GROUPS`, export recipes and `useSearchIndex` (lift it out of `LabelsPanel.tsx` into `lib/search.ts`).
3. **Undo:**
   - Add `lib/history.ts` with an `UndoStack` holding `{ label, undo(), redo() }`.
   - Wrap `setConfig`, `replaceConfig`, `editAnnotations` and the chronicle edit actions: snapshot `structuredClone(before)` and push it. The config is small (a few KB).
   - Coalesce rapid slider drags (300 ms) into one entry.
4. **A11y:**
   - Add `aria-label` throughout (`TopBar.tsx`, `SetupPanel.tsx` 🎲, `ChroniclePanel.tsx` controls, `TimelinePanel.tsx` icon buttons).
   - Add a `useRovingFocus` hook in `components/controls.tsx` for `Segmented`, chips and the tab list.
   - Add a `:focus-visible` style in `styles.css`.
5. **Timeline slider semantics:** add an invisible `<input type="range">` overlay, or a `role="slider"` on the scrubber group in `TimelinePanel.tsx`, mapping keys to `scrubTo`.
6. **UI scale:** set `:root { font-size: calc(13px * var(--ui-scale, 1)) }` and convert hard-coded px in `styles.css` to `rem` where they size text and controls (about 1,650 lines, so do this incrementally: text first). Also apply a WebView zoom alternative through `getCurrentWebview().setZoom()` on desktop for a one-line solution.
7. **Reduced motion:** add `lib/motion.ts` with `reducedMotion()`, which combines the media query and the preference. Use it in `map/chronicleSync.tsx` (fly-to, migration animation), [05](05-progress-and-reveal.md) and `flyTo` calls in `TimelinePanel.tsx`.
8. **Preferences:** add `features/preferences/PreferencesDialog.tsx` and persist the settings in `localStorage`.

## Acceptance criteria
- Every top-level action is reachable through Ctrl+K, and every palette item shows its shortcut where one exists.
- Ctrl+Z reverts the last seed move, preset apply, label rename or annotation edit. Redo restores it.
- The full create → finish → export flow can be completed with the keyboard only (add the manual test script as an appendix to this proposal when implementing).
- axe-core (run through the existing CDP harness) reports no "serious" violations on Setup, Layers, Inspector, Export and Chronicle.
- At 130 % UI scale, no panel text overflows at 1440×900.
- With reduced motion on, no animated camera moves happen.
