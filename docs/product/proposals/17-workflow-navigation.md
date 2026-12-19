# 17: Workflow-based navigation (Create · Explore · Share)

**Perspectives:** PM P2, P4 (information architecture), Producer (loop pacing), Customer (all)
**Impact:** high (structural) · **Effort:** M–L (6–8 days) · **Tier:** Larger bet. Do it after the quick wins, because it touches most panels

## Problem
- The left panel's six tabs (`components/LeftPanel.tsx`) mix stages (Setup), tools (Inspector; Labels, which also holds Search and Measure) and outputs (Export, Library).
- Only one tab shows at a time, so the Inspector disappears when you change layers.
- The Chronicle and Timeline live in the top bar.
- Nothing tells the user where they are in the create→explore loop, or what to do next.

## Proposal
**Three workspaces** in a segmented control in the top bar, each with its own left-panel content and contextual map tools:

| Workspace | Left panel | Map tools | Docks |
|---|---|---|---|
| **Create** | Setup (modes from [04](04-setup-modes.md)) | Seed placement, spawn placement | Timeline (expanded) |
| **Explore** | Inspector (default), with Layers available through the on-map switcher ([07](07-layers-panel.md)) and Touch up ([15](15-world-touch-ups.md)) as a secondary section | Inspect, Label, Measure, Search (a map toolbar, top-left) | Timeline (collapsed strip), Chronicle (right) |
| **Share** | Export recipes ([06](06-export-presets.md)), Photo mode ([18](18-photo-mode-share-card.md)), Planet card, Recipe | Crop frame overlay for exports | – |

- The **project menu** (top-left, [12](12-project-home-library.md)) replaces the Library tab.
- **Automatic transitions:**
  - Create → Explore when a world finishes (with the reveal, [05](05-progress-and-reveal.md)).
  - "Branch from here" in Explore → Create, with the fork dialog prefilled.
- **Breadcrumb status** in the top bar: `Create ✓ → History ✓ (400 Myr) → World ✓ → Explore`, with the next suggested step highlighted (for example "Next: Finish world here" after a history run).
- **Map toolbar** (Explore): ⌖ Inspect · ✎ Label (pin, text, line, area) · 📏 Measure · ⌕ Search. These move out of the Labels tab. Search becomes a map search box with autocomplete (also in Ctrl+K).

## Mock-up
See `workflow-nav.svg`.

```
┌ ◯ Terracana  Kelkarora ▾ │  [ Create | ●Explore | Share ]  │  ✓ History 400 Myr → ✓ World │ Chronicle  ⋯ ┐
├──────────────┬──────────────────────────────────────────────────────────────────┬──────────────────────┤
│ INSPECTOR    │ [▣ Satellite ▾]  [⌖][✎][📏][⌕ Find a place…]           [+][−][⟲] │ The Chronicle of …  │
│ Cold semi-   │                                                                  │                      │
│ arid steppe… │                          (map)                                   │                      │
│              │                                                                  │                      │
│ ▸ Touch up   │ [legend]                                          [scale]        │                      │
├──────────────┴──────────────────────────────────────────────────────────────────┴──────────────────────┤
│ ▸ Timeline · main · 400 Myr · 14 events                                       (collapsed strip)        │
└────────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

## Implementation steps
1. **Store:**
   - Replace `TabId` with `workspace: "create" | "explore" | "share"` plus a per-workspace `section` (`store/types.ts`, `store/ui.ts`).
   - Keep a compatibility `setTab()` that maps the old ids for the e2e scripts (`cdp.mjs` may call `setTab`).
2. **Shell:**
   - In `App.tsx`, render `WorkspaceSwitcher` in `TopBar.tsx`.
   - `LeftPanel.tsx` becomes a switch on `workspace`: Create shows `SetupPanel`. Explore shows `InspectorPanel` plus collapsible `LayersPanel` (advanced) and `TouchUpPanel`. Share shows `ExportPanel` (recipes) and photo/card entries.
3. **Map toolbar:** add `map/MapToolbar.tsx`. Move the tool buttons and the measure readout from `LabelsPanel.tsx:199-235` into it. Annotation editing (selected pin properties) moves to a small floating editor near the feature, or stays in a collapsible "Labels" section of Explore.
4. **Transitions:**
   - In `finishHere` and `rerun` (`features/timeline/actions.ts`), set `workspace = "explore"`.
   - `setTool("seed"|"spawn")` only in Create (the logic exists in `SetupPanel.tsx` `go()`).
5. **Breadcrumb and next step:** add `components/FlowStatus.tsx`, derived from `project`, `timeline` and `worldKind`.
6. **Timeline dock:** auto-collapse it to a strip in Explore and Share, and expand it in Create (the existing `setTimelineDock`). The user's manual override is remembered per workspace.
7. **Docs:** update SPEC §9 to describe the workspaces and the e2e scripts.

## Acceptance criteria
- A new user can describe "where am I and what's next" from the top bar alone (hallway test with 3 people).
- The Inspector stays visible while switching layers.
- Search, Measure and Label tools are on the map in Explore. No functionality is lost compared to the current Labels tab.
- Finishing a world lands in Explore. "Branch from here" lands in Create with the fork dialog.
- Existing e2e automation still works through the compatibility `setTab` mapping.
