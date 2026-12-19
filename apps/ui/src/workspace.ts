/** Store subscriptions that keep per-world state (annotations, inspector) in step with the map. */
import { refreshInspect } from "./features/inspector/actions";
import { flushSave, loadAnnotations, scheduleSave } from "./features/labels/actions";
import { useStore } from "./store";

/** Installs the world-follow subscriptions; returns the disposer. */
export function installWorldSubscriptions(): () => void {
  const unsub = useStore.subscribe((s, prev) => {
    if (s.world?.id !== prev.world?.id || s.worldKind !== prev.worldKind) {
      // Edits still in the debounce window go to the world they were made on.
      void flushSave();
      // The inspected cell belonged to the previous world: re-inspect the same spot (or clear it).
      if (s.cell) void refreshInspect();
      void loadAnnotations(s.worldKind === "finished" ? (s.world?.id ?? null) : null);
    } else if (s.annotations !== prev.annotations && s.annotationsWorld && s.annotationsWorld === prev.annotationsWorld) {
      scheduleSave();
    }
  });
  const onUnload = () => void flushSave();
  window.addEventListener("beforeunload", onUnload);
  window.addEventListener("pagehide", onUnload);
  return () => {
    unsub();
    window.removeEventListener("beforeunload", onUnload);
    window.removeEventListener("pagehide", onUnload);
  };
}
