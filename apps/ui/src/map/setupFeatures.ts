import type { WorldConfig } from "@terraforge/engine-api";
import { bearing, destination, greatCircle, type LonLat } from "../lib/geo";

/** Arrow length: where the seed would be after this many Myr of drift. */
export const ARROW_MYR = 50;

/** Continental seeds (circles), drift arrows (lines) and population spawns for the setup map. */
export function setupFeatures(config: WorldConfig, selected: number | null): GeoJSON.FeatureCollection {
  const radiusKm = 6371 * config.planet.radiusEarths;
  const features: GeoJSON.Feature[] = [];
  config.tectonics.continentalSeeds.forEach((s, i) => {
    const sel = i === selected;
    const p: LonLat = [s.lon, s.lat];
    features.push({ type: "Feature", properties: { kind: "seed", idx: i, size: s.size, selected: sel }, geometry: { type: "Point", coordinates: p } });
    if (s.drift && s.drift.cmPerYr > 0) {
      // 1 cm/yr = 10 km/Myr.
      const tip = destination(p, s.drift.bearingDeg, s.drift.cmPerYr * 10 * ARROW_MYR, radiusKm);
      const back = (bearing(tip, p) + 360) % 360;
      const head = Math.min(400, s.drift.cmPerYr * 10 * ARROW_MYR * 0.3);
      const line = greatCircle(p, tip, 24);
      features.push(
        { type: "Feature", properties: { kind: "arrow", idx: i, selected: sel }, geometry: { type: "LineString", coordinates: line } },
        {
          type: "Feature",
          properties: { kind: "arrow", idx: i, selected: sel },
          geometry: {
            type: "LineString",
            coordinates: [destination(tip, back - 28, head, radiusKm), tip, destination(tip, back + 28, head, radiusKm)],
          },
        },
      );
    }
  });
  config.population.spawns.forEach((s, i) => {
    features.push({ type: "Feature", properties: { kind: "spawn", idx: i }, geometry: { type: "Point", coordinates: [s.lon, s.lat] } });
  });
  return { type: "FeatureCollection", features };
}
