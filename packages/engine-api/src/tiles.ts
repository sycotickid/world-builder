import type { TileDetail } from "./index";

/** Query suffix of a tile URL for `detail` (empty when off: plain URLs stay unchanged). */
export function tileQuery(detail?: TileDetail): string {
  return detail?.on ? `?detail=1&v=${detail.version}` : "";
}
