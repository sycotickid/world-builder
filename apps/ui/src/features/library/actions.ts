import type { SavedProject } from "@terraforge/engine-api";
import { engine } from "../../engine";
import { attempt } from "../../lib/jobs";
import { store } from "../../store";
import { flushSave } from "../labels/actions";

/**
 * Saves the open project to the library. Annotation edits still in their debounce window are
 * written to the engine first, so the saved file includes them.
 */
export async function saveCurrentProject(): Promise<SavedProject | null> {
  const project = store().project;
  if (!project) return null;
  await flushSave();
  const saved = await attempt("Save project", () => engine.saveProject(project.id));
  if (saved) store().pushToast("success", `Saved ${saved.name}`);
  return saved;
}
