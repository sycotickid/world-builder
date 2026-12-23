import * as chronicleActions from "./features/chronicle/actions";
import { useChronicle } from "./features/chronicle/state";
import * as exportActions from "./features/export/actions";
import * as inspectorActions from "./features/inspector/actions";
import * as labelActions from "./features/labels/actions";
import * as timelineActions from "./features/timeline/actions";
import { engine } from "./engine";
import { fitBounds, flyTo, getMap, viewBounds, viewCrop } from "./map/instance";
import { fromMap, toMap } from "./map/mapCoords";
import { useStore } from "./store";

/** Dev-only global for poking at the app from the console or a test driver. */
export function installDevHandle(): void {
  (window as unknown as Record<string, unknown>)["__terraforge"] = {
    store: useStore,
    engine,
    getMap,
    map: { fitBounds, flyTo, viewBounds, viewCrop, fromMap, toMap },
    chronicle: useChronicle,
    chronicleActions,
    actions: { ...timelineActions, ...inspectorActions, ...labelActions, ...exportActions },
  };
}
