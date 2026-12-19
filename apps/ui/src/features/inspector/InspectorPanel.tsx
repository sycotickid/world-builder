import type { CellInfo } from "@terraforge/engine-api";
import type { ReactNode } from "react";
import { Section } from "../../components/controls";
import { useStore } from "../../store";
import { Climograph } from "./Climograph";

function fmtLat(lat: number): string {
  return `${Math.abs(lat).toFixed(2)}° ${lat >= 0 ? "N" : "S"}`;
}

function fmtLon(lon: number): string {
  return `${Math.abs(lon).toFixed(2)}° ${lon >= 0 ? "E" : "W"}`;
}

function Row({ k, v }: { k: string; v: ReactNode }) {
  if (v === null || v === undefined || v === "") return null;
  return (
    <tr>
      <th>{k}</th>
      <td>{v}</td>
    </tr>
  );
}

const n = (v: number | null, d = 0, unit = "") => (v === null ? null : `${v.toLocaleString(undefined, { maximumFractionDigits: d, minimumFractionDigits: d })}${unit}`);
const avg = (a: number[] | null) => (a && a.length ? a.reduce((x, y) => x + y, 0) / a.length : null);
const sum = (a: number[] | null) => (a ? a.reduce((x, y) => x + y, 0) : null);
const COMPASS = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

function CellTable({ c }: { c: CellInfo }) {
  return (
    <>
      <Section title="Location">
        <table className="kv">
          <tbody>
            <Row k="Position" v={`${fmtLat(c.lat)}, ${fmtLon(c.lon)}`} />
            <Row k="Cell" v={`#${c.cell}`} />
            <Row k="Elevation" v={`${Math.round(c.elevation).toLocaleString()} m ${c.elevation < 0 ? "(below sea level)" : ""}`} />
          </tbody>
        </table>
      </Section>
      <Section title="Geology">
        <table className="kv">
          <tbody>
            <Row k="Plate" v={c.plate !== null ? `#${c.plate}` : "–"} />
            <Row k="Crust" v={c.crust} />
            <Row k="Crust age" v={n(c.crustAgeMyr, 0, " Myr")} />
            <Row k="Boundary" v={c.boundary ?? "interior"} />
            {c.volcanic && (
              <Row
                k="Volcanic"
                v={`${c.volcanic.rock}, ${Math.round(c.volcanic.thicknessM)} m (${c.volcanic.source}; ${
                  c.volcanic.lastEruptionMyr === null
                    ? "active"
                    : `last erupted ${Math.round(c.volcanic.lastEruptionMyr)} Myr ago`
                })`}
              />
            )}
          </tbody>
        </table>
      </Section>
      {(c.temperature || c.windAnnual) && (
        <Section title="Climate">
          {c.temperature && c.precipitation && <Climograph temperature={c.temperature} precipitation={c.precipitation} />}
          <table className="kv">
            <tbody>
              <Row k="Mean temperature" v={n(avg(c.temperature), 1, " °C")} />
              <Row k="Range" v={c.temperature ? `${Math.min(...c.temperature).toFixed(1)} to ${Math.max(...c.temperature).toFixed(1)} °C` : null} />
              <Row k="Precipitation" v={n(sum(c.precipitation), 0, " mm/yr")} />
              <Row
                k="Wind (annual)"
                v={c.windAnnual ? `${c.windAnnual.speed.toFixed(1)} m/s from ${COMPASS[Math.round(c.windAnnual.bearingDeg / 45) % 8]} (${Math.round(c.windAnnual.bearingDeg)}°)` : null}
              />
              <Row k="Köppen" v={c.koppen} />
              <Row k="Aridity index" v={n(c.aridity, 2)} />
            </tbody>
          </table>
        </Section>
      )}
      {(c.dischargeM3s !== null || c.lake) && (
        <Section title="Water">
          <table className="kv">
            <tbody>
              <Row k="Discharge" v={n(c.dischargeM3s, 1, " m³/s")} />
              <Row k="River order" v={c.riverOrder !== null ? `Strahler ${c.riverOrder}` : null} />
              <Row
                k="Lake"
                v={c.lake ? `${c.lake.name ?? `Lake #${c.lake.id}`}${c.lake.salt ? " · salt" : ""}${c.lake.endorheic ? " · endorheic" : ""}` : null}
              />
            </tbody>
          </table>
        </Section>
      )}
      {(c.biome || c.nppGcM2 !== null || c.soil !== null) && (
        <Section title="Life">
          <table className="kv">
            <tbody>
              <Row k="Biome" v={c.biome} />
              <Row k="NPP" v={n(c.nppGcM2, 0, " gC/m²/yr")} />
              <Row k="Soil" v={c.soil !== null ? `class ${c.soil}` : null} />
            </tbody>
          </table>
        </Section>
      )}
      {c.landform && (
        <Section title="Landform">
          <table className="kv">
            <tbody>
              <Row k="Name" v={c.landform.name ? `${c.landform.name}${c.landform.labelled ? "" : " (no map label)"}` : null} />
              <Row k="Feature" v={c.landform.kind} />
              <Row k="Relief" v={n(c.landform.reliefM, 0, " m")} />
              <Row k="Extent" v={n(c.landform.lengthKm, 0, " km")} />
            </tbody>
          </table>
        </Section>
      )}
      {(c.populationPerKm2 !== null || c.region || c.nearestSettlement) && (
        <Section title="People">
          <table className="kv">
            <tbody>
              <Row k="Density" v={n(c.populationPerKm2, 1, " /km²")} />
              <Row k="Region" v={c.region} />
              <Row k="Nearest settlement" v={c.nearestSettlement ? `${c.nearestSettlement.name} (${Math.round(c.nearestSettlement.distanceKm).toLocaleString()} km)` : null} />
            </tbody>
          </table>
        </Section>
      )}
    </>
  );
}

export function InspectorPanel() {
  const cell = useStore((s) => s.cell);
  const loading = useStore((s) => s.cellLoading);
  const world = useStore((s) => s.world);
  return (
    <div className={loading ? "loading" : ""}>
      {!cell && <p className="hint pad">{world ? "Click anywhere on the map to inspect that cell." : "Load a world, then click the map to inspect it."}</p>}
      {cell && <CellTable c={cell} />}
    </div>
  );
}
