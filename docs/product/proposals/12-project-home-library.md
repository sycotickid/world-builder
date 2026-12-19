# 12: Project home: library, recent projects and a project menu

**Perspectives:** PM P3, P28–P30, Customer (Mara), Marketing
**Impact:** medium · **Effort:** M (4–5 days) · **Tier:** Larger bet (pairs with 01 and 02)

## Problem
- The library is a narrow list inside the left panel (`features/library/LibraryPanel.tsx`; `bugfix/01-reopened-library.png`): a 70 px thumbnail, a full AppData path, and the jargon "saved, rebuilt on open", "Rebuild", "Copy recipe" and "Open from recipe…".
- There's no "New project", "Duplicate", "Rename", "Search", "Sort" or "Show in folder".
- The project lifecycle has no consistent home.

## Proposal
1. **Project menu** on the project name in the top bar (a click opens a dropdown):
   - New project… (opens the welcome, [01](01-first-run-welcome.md)) · Open… · Recent ▸
   - Save · Save as… · Duplicate · Rename
   - Share recipe (copy) · Open recipe…
   - Show in folder · Project settings…
2. **Library view:** a full-screen grid (replacing the map area while open, Esc to close), opened from the welcome, from the menu or with Ctrl+O.
   - Cards have a large thumbnail (the globe render of the latest finished world), name, modified time, seed, the number of branches and finished worlds, and a small branch diagram.
   - Search by name or seed. Sort by recent, name or size.
   - Card actions: Open, Duplicate, Rename, Show in folder, Delete (confirm; moves to the OS trash where available).
3. **Inside a project:** a "Worlds" list (per branch, finished-world entries) with thumbnails.
   - Replace "saved, rebuilt on open" with a status icon: ✓ ready / ⟳ will rebuild when opened (about 12 s).
   - "Rebuild" becomes "Build now".
4. **Recipe language:** "Share recipe" copies a short string and explains it in one line: "Anyone with Terracana can paste this to recreate the exact same world."
5. **The Library tab** in the left panel is removed. Its function moves to the menu and library view (see [17](17-workflow-navigation.md)).

## Mock-up
See `home.svg`.

```
┌ Library ──────────────────────────────── ⌕ search…   Sort: Recent ▾   [ + New world ] ┐
│ ┌──────────────┐ ┌──────────────┐ ┌──────────────┐ ┌──────────────┐                    │
│ │   (globe)    │ │   (globe)    │ │   (globe)    │ │   (globe)    │                    │
│ │ Kelkarora    │ │ Ashen Reach  │ │ bugfix-e2e   │ │ Tidal Gyre   │                    │
│ │ 2 h ago      │ │ yesterday    │ │ Dec 18       │ │ Dec 12       │                    │
│ │ 2 branches · │ │ 1 branch ·   │ │ 2 branches · │ │ 1 branch ·   │                    │
│ │ 3 worlds     │ │ 1 world      │ │ 2 worlds     │ │ –            │                    │
│ │ [Open]   ⋯   │ │ [Open]   ⋯   │ │ [Open]   ⋯   │ │ [Open]   ⋯   │                    │
│ └──────────────┘ └──────────────┘ └──────────────┘ └──────────────┘                    │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

## Implementation steps
1. **Engine API:** add `renameProject(id, name)`, `duplicateProject(id)`, `revealProject(id)` (Tauri `opener` plugin / `tauri-plugin-opener` `reveal_item_in_dir`) and `deleteProject` (it exists, through `remove`). Extend `SavedProject` (`packages/engine-api/src/index.ts:352`) with `branches`, `finishedWorlds` and `seed`.
2. **Thumbnails:** generate them on save from the latest finished world: an orthographic satellite render at 384 px through `worldexport` (`render.rs`), stored next to the project. The current thumbnail plumbing exists (`thumbnail: string | null`).
3. **UI:**
   - Add `features/library/LibraryView.tsx` (grid), shown in `App.tsx` in place of `.stage` when `ui.libraryOpen`.
   - Add `components/ProjectMenu.tsx`, anchored on `.project-name` in `TopBar.tsx`.
   - Move the actions from `LibraryPanel.tsx` (save, copy recipe, open from recipe, open file).
4. **Shortcuts:** Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S ([10](10-keyboard-and-command-palette.md)).
5. **Copy:** replace the strings listed above, and add glossary links ([16](16-glossary-and-help.md)).
6. Don't show full filesystem paths. Show them only on hover or with "Show in folder".

## Acceptance criteria
- A user can create, rename, duplicate, open, reveal and delete a project without the left panel.
- Library cards show a globe thumbnail of the latest finished world, or a plate preview when no world is finished.
- Search filters by name or seed as you type, and 100 projects scroll smoothly.
- No absolute paths are visible by default.
