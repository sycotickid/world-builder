import type { IControl, Map as MlMap } from "maplibre-gl";
import { haversineKm } from "../lib/geo";
import { fromMap } from "./mapCoords";

const MAX_WIDTH = 100;

/** Largest 1, 2, 3 or 5 × 10ⁿ up to `value`. */
export function roundLength(value: number): number {
  const power = 10 ** Math.floor(Math.log10(value));
  const digit = value / power;
  return power * (digit >= 5 ? 5 : digit >= 3 ? 3 : digit >= 2 ? 2 : 1);
}

export function lengthLabel(km: number): string {
  return km >= 1 ? `${km} km` : km >= 0.001 ? `${Math.round(km * 1000)} m` : "<1 m";
}

/** Scale bar with ground distances of the planet on display, east–west at the middle of the view. */
export class ScaleBar implements IControl {
  private map: MlMap | null = null;
  private readonly bar = document.createElement("div");

  constructor(private readonly radiusKm: () => number) {
    this.bar.className = "maplibregl-ctrl maplibregl-ctrl-scale";
  }

  onAdd(map: MlMap): HTMLElement {
    this.map = map;
    map.on("move", this.update);
    this.update();
    return this.bar;
  }

  onRemove(): void {
    this.map?.off("move", this.update);
    this.bar.remove();
    this.map = null;
  }

  readonly update = (): void => {
    if (!this.map) return;
    const { clientWidth, clientHeight } = this.map.getContainer();
    const at = (x: number) => fromMap(this.map!.unproject([clientWidth / 2 + x, clientHeight / 2]));
    const km = haversineKm(at(-MAX_WIDTH / 2), at(MAX_WIDTH / 2), this.radiusKm());
    const usable = Number.isFinite(km) && km > 0;
    this.bar.style.display = usable ? "" : "none";
    if (!usable) return;
    const shown = roundLength(km);
    this.bar.style.width = `${(MAX_WIDTH * shown) / km}px`;
    this.bar.textContent = lengthLabel(shown);
  };
}
