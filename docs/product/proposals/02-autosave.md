# 02: Autosave, unsaved-changes guard and crash recovery

**Perspectives:** CEO C4, Customer pain #1, PM P1
**Impact:** very high (trust and retention) · **Effort:** S–M (3–4 days) · **Tier:** Quick win, do first

## Problem
- Projects persist only when the user presses **Save** in the Library tab (`apps/ui/src/features/library/LibraryPanel.tsx:31` → `engine.saveProject`).
- Nothing intercepts the window close (no `onCloseRequested` in `apps/desktop/src-tauri/src/lib.rs` or the UI, and no `beforeunload` on the web).
- There is no "unsaved" indicator.
- A user can build, fork, finish, rename chronicle entries and annotate, then close the window and lose the project. Annotations save per world on edit (`App.tsx` subscription → `scheduleSave`), but the project that owns them doesn't.

## Proposal
1. **Autosave by default:**
   - After every *structural* event (history run done, continue, fork, finish world, re-run, rename project), call `saveProject` silently.
   - Debounce config and setup edits (5 s) into a lightweight draft save.
   - Projects are small: they store the recipe and branches, and worlds are "rebuilt on open" per the Library UI.
2. **Dirty indicator:** a dot after the project name in the top bar ("Kelkarora •"), with the tooltip "Unsaved changes, saving…". It changes to "Saved 12:04" on hover after a save.
3. **Close guard:**
   - Desktop: intercept `CloseRequested`. If a job is running or the project is dirty, show "Save and quit / Quit without saving / Cancel".
   - Web: `beforeunload` when dirty.
4. **Crash recovery:** keep the last autosave as `<project>.autosave`. On launch, if one is newer than its project file, offer "Restore unsaved work from 12:04?".
5. **Settings:** an "Autosave" toggle (default on) in a new Preferences dialog ([10](10-keyboard-and-command-palette.md) lists it under the command palette).
6. **Untitled projects:** autosave into the library with the generated name. Saving into the user's real library is fine here because this is the product behaviour, not a test.

## Mock-up
```
Top bar:   ◯ Terracana   Kelkarora •   Finished world · 400 Myr         …
                         └─ tooltip: "Saving…" → "All changes saved · 12:04"

On close (dirty or job running):
┌───────────────────────────────────────────────┐
│  Save changes to "Kelkarora"?                 │
│  A history run is in progress (62 %).         │
│                                               │
│  [ Cancel ]   [ Quit without saving ]  [Save] │
└───────────────────────────────────────────────┘
```

## Implementation steps
1. **Store:** add `dirty: boolean`, `lastSavedAt: number | null`, `markDirty()` and `markSaved()` to `ProjectSlice` (`apps/ui/src/store/types.ts`, `store/project.ts`).
2. **Autosave module:** add `apps/ui/src/lib/autosave.ts`. Subscribe to the store (pattern already used in `App.tsx`):
   - On `project`, `timeline`, `world` (finished) or `projectName` changes, run `markDirty()` and schedule a `saveProject(project.id)` 1.5 s later.
   - Skip while `job` is non-null, and flush when the job ends.
   - Reuse the existing `attempt()` error helper and toast only on failure.
3. **Chronicle edits** (`features/chronicle/actions.ts`) and label edits already persist per world. Have them also call `markDirty()`, so the project timestamp and thumbnail refresh.
4. **Desktop close guard:**
   - In `apps/desktop/src-tauri/src/lib.rs`, register `.on_window_event(|w, e| if let WindowEvent::CloseRequested { api, .. } = e { api.prevent_close(); w.emit("close-requested", ()) })`.
   - In the UI, listen with `@tauri-apps/api/event` and show `Modal` (`components/Modal.tsx`) with three actions.
   - Call `getCurrentWindow().destroy()` to quit.
   - Allow the event in the Tauri capability file.
5. **Web:** add `window.addEventListener("beforeunload", e => { if (dirty) e.preventDefault(); })` in `main.tsx` when `engineKind === "wasm"`.
6. **Recovery:**
   - Native: `saveProject` gains an optional `{ autosave: true }` flag that writes `<id>.autosave.terracana` next to the project (`apps/desktop/src-tauri/src/commands.rs` / `worldhost` project I/O).
   - `listProjects` returns `autosaveNewer: boolean`.
   - The welcome screen and library offer a restore.
7. **TopBar:** render the dirty dot and saved time (`components/TopBar.tsx`, `.project-name`).

## Acceptance criteria
- Create, run, finish, then kill the process: on relaunch the project is in the library with its branches and finished-world entries.
- Closing the window with a running job or unsaved changes shows the dialog. Cancel keeps the app open.
- No autosave toast spam. Toasts appear only on errors.
- Autosave never runs during a job. It flushes within 2 s after the job ends.
- Turning autosave off restores the current manual behaviour, plus the close guard.
- The e2e harness can still run without touching the real library (it uses its own WebView2 profile and data dir; document an env var such as `TERRACANA_DATA_DIR` if the library path isn't already overridable).
