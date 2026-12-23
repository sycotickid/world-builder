import type { TileDetail, TileGrid } from "./index";

/** Query suffix of a tile URL (empty for plain globe tiles, whose URLs stay unchanged). */
export function tileQuery(detail?: TileDetail, grid?: TileGrid): string {
  const parts = [...(detail?.on ? [`detail=1&v=${detail.version}`] : []), ...(grid && grid !== "globe" ? [`grid=${grid}`] : [])];
  return parts.length ? `?${parts.join("&")}` : "";
}
