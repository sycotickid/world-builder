/** Spherical geometry on a planet of arbitrary radius. Coordinates are [lon, lat] degrees. */

export type LonLat = [number, number];
const D = Math.PI / 180;

export function haversineKm(a: LonLat, b: LonLat, radiusKm: number): number {
  const dLat = (b[1] - a[1]) * D;
  const dLon = (b[0] - a[0]) * D;
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(a[1] * D) * Math.cos(b[1] * D) * Math.sin(dLon / 2) ** 2;
  return 2 * radiusKm * Math.asin(Math.min(1, Math.sqrt(h)));
}

export function pathLengthKm(points: LonLat[], radiusKm: number): number {
  let sum = 0;
  for (let i = 1; i < points.length; i++) sum += haversineKm(points[i - 1]!, points[i]!, radiusKm);
  return sum;
}

/** Area of a simple spherical polygon (ring need not be closed), km². */
export function sphericalAreaKm2(ring: LonLat[], radiusKm: number): number {
  if (ring.length < 3) return 0;
  let sum = 0;
  for (let i = 0; i < ring.length; i++) {
    const p1 = ring[i]!;
    const p2 = ring[(i + 1) % ring.length]!;
    let dLon = p2[0] - p1[0];
    if (dLon > 180) dLon -= 360;
    if (dLon < -180) dLon += 360;
    sum += dLon * D * (2 + Math.sin(p1[1] * D) + Math.sin(p2[1] * D));
  }
  return Math.abs((sum * radiusKm * radiusKm) / 2);
}

/** Destination from `start` along `bearingDeg` for `distKm`. */
export function destination(start: LonLat, bearingDeg: number, distKm: number, radiusKm: number): LonLat {
  const d = distKm / radiusKm;
  const b = bearingDeg * D;
  const la1 = start[1] * D;
  const lo1 = start[0] * D;
  const la2 = Math.asin(Math.sin(la1) * Math.cos(d) + Math.cos(la1) * Math.sin(d) * Math.cos(b));
  const lo2 = lo1 + Math.atan2(Math.sin(b) * Math.sin(d) * Math.cos(la1), Math.cos(d) - Math.sin(la1) * Math.sin(la2));
  return [((((lo2 / D) + 540) % 360) - 180), la2 / D];
}

/** Points along the great circle a→b (inclusive), for drawing. */
export function greatCircle(a: LonLat, b: LonLat, segments = 32): LonLat[] {
  const toV = (p: LonLat) => [Math.cos(p[1] * D) * Math.cos(p[0] * D), Math.cos(p[1] * D) * Math.sin(p[0] * D), Math.sin(p[1] * D)] as const;
  const va = toV(a);
  const vb = toV(b);
  const omega = Math.acos(Math.max(-1, Math.min(1, va[0] * vb[0] + va[1] * vb[1] + va[2] * vb[2])));
  if (omega < 1e-6) return [a, b];
  const out: LonLat[] = [];
  let prevLon = a[0];
  for (let i = 0; i <= segments; i++) {
    const t = i / segments;
    const s1 = Math.sin((1 - t) * omega) / Math.sin(omega);
    const s2 = Math.sin(t * omega) / Math.sin(omega);
    const x = s1 * va[0] + s2 * vb[0];
    const y = s1 * va[1] + s2 * vb[1];
    const z = s1 * va[2] + s2 * vb[2];
    let lon = Math.atan2(y, x) / D;
    // Keep longitudes continuous so MapLibre draws across the antimeridian.
    while (lon - prevLon > 180) lon -= 360;
    while (lon - prevLon < -180) lon += 360;
    prevLon = lon;
    out.push([lon, Math.atan2(z, Math.hypot(x, y)) / D]);
  }
  return out;
}

export function densify(points: LonLat[], closed = false): LonLat[] {
  const pts = closed && points.length > 2 ? [...points, points[0]!] : points;
  const out: LonLat[] = [];
  for (let i = 1; i < pts.length; i++) {
    const seg = greatCircle(pts[i - 1]!, pts[i]!, 16);
    out.push(...(i === 1 ? seg : seg.slice(1)));
  }
  return out.length ? out : points;
}

/** Night-side polygon for a sub-solar point (lat, lon). */
export function terminatorPolygon(subLat: number, subLon: number): GeoJSON.Feature<GeoJSON.Polygon> {
  const lat0 = Math.abs(subLat) < 0.05 ? 0.05 : subLat;
  const ring: LonLat[] = [];
  for (let lon = -180; lon <= 180; lon += 2) {
    const lat = Math.atan(-Math.cos((lon - subLon) * D) / Math.tan(lat0 * D)) / D;
    ring.push([lon, lat]);
  }
  // Close over the pole that is in darkness.
  const pole = lat0 > 0 ? -90 : 90;
  ring.push([180, pole], [-180, pole], ring[0]!);
  return { type: "Feature", properties: {}, geometry: { type: "Polygon", coordinates: [ring] } };
}

export function formatKm(km: number): string {
  return km >= 1000 ? `${(km / 1000).toFixed(2)} Mm (${Math.round(km).toLocaleString()} km)` : `${km.toFixed(km < 10 ? 2 : 0)} km`;
}

export function formatKm2(a: number): string {
  return a >= 1e6 ? `${(a / 1e6).toFixed(2)} M km²` : `${Math.round(a).toLocaleString()} km²`;
}

export function centroid(points: LonLat[]): LonLat {
  if (!points.length) return [0, 0];
  const s = points.reduce((acc, p) => [acc[0] + p[0], acc[1] + p[1]] as LonLat, [0, 0]);
  return [s[0] / points.length, s[1] / points.length];
}

/** Initial great-circle bearing a→b, degrees clockwise from north. */
export function bearing(a: LonLat, b: LonLat): number {
  const la1 = a[1] * D;
  const la2 = b[1] * D;
  const dl = (b[0] - a[0]) * D;
  const y = Math.sin(dl) * Math.cos(la2);
  const x = Math.cos(la1) * Math.sin(la2) - Math.sin(la1) * Math.cos(la2) * Math.cos(dl);
  return ((Math.atan2(y, x) / D) + 360) % 360;
}

/** `lon` shifted by whole turns to lie within 180° of `previous`. */
export function continueLon(lon: number, previous: number | undefined): number {
  return previous === undefined ? lon : previous + wrapLon(lon - previous);
}

/** Longitude wrapped into [-180, 180). */
export function wrapLon(lon: number): number {
  return ((((lon + 180) % 360) + 360) % 360) - 180;
}
