# 31: Remembered places: folders, recent projects, re-export

**Perspectives:** PM (repeat tasks), Customer (game developers re-exporting to a project folder), Producer · **Impact:** medium · **Effort:** S–M (3–5 days) · **Tier:** Later (before 06's re-export and saved recipes)

## Problem
Host audit 3 (HOST-35) made the desktop host accept only paths the user picked in this session; grants live in memory and are forgotten on restart. That is the right security default, but it blocks three things users expect:
- a **recent projects** list that includes files outside the library folder;
- **re-export to the same place** and saved export recipes with an output folder ([06](06-export-presets.md));
- dialogs that **open where you were last time** (today each dialog starts from the OS default).

## Users
Game developers exporting heightmaps into a Unity or Godot project repeatedly; writers who keep projects in a cloud-synced folder rather than the library.

## Sketch
- **Persist folder grants, not file grants.** When the user picks a save or export path, offer "Remember this folder"; remembered folders are stored by the host (app data), and `export_world` accepts any path inside one.
- **Recent projects**: last 10 opened, shown in the Library; an entry outside the library and outside a remembered folder asks the user to pick it again (the dialog opens at that file).
- **Settings → Folders**: list remembered folders with Forget; Forget all.
- Dialogs open in the last folder used for that kind (project, export, book).

```
Settings › Folders Terracana may write to
  D:\Games\MyGodot\terrain      last used today     [Forget]
  ~/Documents/Worlds            last used 3 days ago [Forget]
```

## Effort
S–M: a persisted grant store in `worldhost::grants` with prefix checks (1–2 days), recent list and Library UI (1–2 days), settings list (1 day), tests including a path-traversal check (`..`, symlinks).

## Risks
- Security: a remembered folder widens what a compromised page can write. Limit to folders the user explicitly chose, canonicalize paths, refuse system folders and the home folder itself.
- The desktop dialogs are untested in a GUI (host audit 3); build on them only after the manual check.
- Web build: not applicable (downloads and the IndexedDB library); keep the UI hidden there.
