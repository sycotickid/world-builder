import { Num, Section, Segmented, Toggle } from "../../components/controls";
import { LAYER_GROUPS, layerAvailable, layerDef, MONTHS, VECTOR_DEFS } from "../../lib/layers";
import { engine } from "../../engine";
import { useShallow } from "zustand/react/shallow";
import { useStore } from "../../store";
import { saveDetailRelief } from "../../store/map";
import { PHASE_F_STAGES, rerunFrom } from "../timeline/actions";
import { RegionDetailControls } from "./RegionDetailControls";
import { regionsSupported } from "./regionDetail";

const STEPS = [50, 100, 250, 500, 1000, 2000];

function dayLabel(day: number): string {
  const d = new Date(Date.UTC(2001, 0, day));
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric", timeZone: "UTC" });
}

export function LayersPanel() {
  // Only the fields shown here (not the whole store: job progress, polls and toasts would re-render it).
  const s = useStore(
    useShallow((st) => ({
      world: st.world,
      worldKind: st.worldKind,
      busy: st.job !== null,
      baseLayer: st.baseLayer,
      overlayLayer: st.overlayLayer,
      overlayOpacity: st.overlayOpacity,
      baseOpacity: st.baseOpacity,
      month: st.month,
      stepM: st.stepM,
      projection: st.projection,
      flatProjection: st.flatProjection,
      hillshade: st.hillshade,
      hillshadeExaggeration: st.hillshadeExaggeration,
      terrain3d: st.terrain3d,
      terrainExaggeration: st.terrainExaggeration,
      detailRelief: st.detailRelief,
      detailPending: st.detailPending,
      sunEnabled: st.sunEnabled,
      dayOfYear: st.dayOfYear,
      hourUtc: st.hourUtc,
      terminator: st.terminator,
      sunState: st.sunState,
      glyphsAvailable: st.glyphsAvailable,
      vectors: st.vectors,
      contourStep: st.contourStep,
      setMap: st.setMap,
      toggleVector: st.toggleVector,
    })),
  );
  const world = s.world;
  const def = layerDef(s.baseLayer);
  const monthlyInUse = !!def?.monthly || !!(s.overlayLayer && layerDef(s.overlayLayer)?.monthly) || s.vectors.jets;
  const steppedInUse = !!def?.stepped || !!(s.overlayLayer && layerDef(s.overlayLayer)?.stepped);

  return (
    <div>
      {!world && <p className="hint pad">No world loaded. Preview plates in Setup, scrub the timeline, or finish a world.</p>}

      <Section title="Base layer">
        {LAYER_GROUPS.map((g) => (
          <div key={g.name} className="layer-group">
            <h4>{g.name}</h4>
            <div className="chips">
              {g.layers.map((l) => {
                const ok = layerAvailable(l, world);
                return (
                  <button
                    key={l.id}
                    className={`chip-btn ${s.baseLayer === l.id ? "active" : ""}`}
                    disabled={!ok}
                    title={ok ? l.tip : l.stage && world && !world.stages.includes(l.stage) ? `${l.tip} (needs the ${l.stage} stage)` : `${l.tip} (not simulated at this population detail)`}
                    onClick={() => s.setMap({ baseLayer: l.id })}
                  >
                    {l.name}
                  </button>
                );
              })}
            </div>
          </div>
        ))}
        {monthlyInUse && (
          <Num
            label={`Month: ${MONTHS[s.month]}`}
            min={0}
            max={12}
            step={1}
            value={s.month}
            onChange={(month) => s.setMap({ month: Math.round(month) })}
            tip="0 = annual mean; 1–12 = calendar months (northern-hemisphere convention)."
          />
        )}
        {steppedInUse && (
          <div className="field">
            <label>Step size</label>
            <Segmented value={String(s.stepM)} options={STEPS.map((v) => [String(v), `${v} m`] as const)} onChange={(v) => s.setMap({ stepM: Number(v) })} />
          </div>
        )}
        <Num label="Opacity" min={0} max={1} step={0.05} value={s.baseOpacity} onChange={(baseOpacity) => s.setMap({ baseOpacity })} />
      </Section>

      <Section title="Overlay raster">
        <div className="field">
          <select aria-label="Overlay raster" value={s.overlayLayer ?? ""} onChange={(e) => s.setMap({ overlayLayer: e.target.value || null })}>
            <option value="">None</option>
            {LAYER_GROUPS.map((g) => (
              <optgroup key={g.name} label={g.name}>
                {g.layers.map((l) => (
                  <option key={l.id} value={l.id} disabled={!layerAvailable(l, world)}>
                    {l.name}
                  </option>
                ))}
              </optgroup>
            ))}
          </select>
        </div>
        {s.overlayLayer && <Num label="Overlay opacity" min={0} max={1} step={0.05} value={s.overlayOpacity} onChange={(overlayOpacity) => s.setMap({ overlayOpacity })} />}
      </Section>

      <Section title="Relief & view">
        <Segmented
          value={s.projection === "globe" ? "globe" : "flat"}
          options={[
            ["globe", "Globe"],
            ["flat", "2D map"],
          ]}
          onChange={(view) => s.setMap({ projection: view === "globe" ? "globe" : s.flatProjection })}
        />
        {s.projection !== "globe" && (
          <Segmented
            value={s.projection}
            options={[
              ["equirectangular", "Equirectangular"],
              ["mercator", "Mercator"],
            ]}
            onChange={(projection) => s.setMap({ projection, flatProjection: projection })}
          />
        )}
        <Toggle label="Hillshade" checked={s.hillshade} onChange={(hillshade) => s.setMap({ hillshade })} tip="Shaded relief from the bathymetric DEM." />
        {s.hillshade && (
          <Num label="Hillshade strength" min={0} max={1} step={0.05} value={s.hillshadeExaggeration} onChange={(v) => s.setMap({ hillshadeExaggeration: v })} />
        )}
        <Toggle label="3D terrain" checked={s.terrain3d} onChange={(terrain3d) => s.setMap({ terrain3d })} tip="Extrudes land elevation. Tilt the map with right-drag or Ctrl+drag." />
        {s.terrain3d && <Num label="Exaggeration" unit="×" min={0.2} max={10} step={0.1} value={s.terrainExaggeration} onChange={(v) => s.setMap({ terrainExaggeration: v })} />}
        {engine.detailStatus && (
          <>
            <Toggle
              label="Detailed mountains (erosion)"
              checked={s.detailRelief}
              onChange={(detailRelief) => {
                saveDetailRelief(detailRelief);
                if (!detailRelief) void engine.detailClear?.();
                s.setMap({ detailRelief });
              }}
              tip="When zoomed in (≤ ~2 km per pixel), mountains get ridges, side spurs and dendritic valleys from an erosion simulation, refined 4 km → 1 km → 250 m as you zoom (62.5 m inside high-detail areas). Solved in the background: tiles sharpen a few seconds after they first appear."
            />
            {s.detailRelief && s.detailPending > 0 && <p className="hint">Eroding mountains… {s.detailPending} patch(es) queued</p>}
            {regionsSupported() && <RegionDetailControls />}
          </>
        )}
      </Section>

      <Section title="Sun & date">
        <Toggle
          label="Real sun position"
          checked={s.sunEnabled}
          disabled={!world}
          onChange={(sunEnabled) => s.setMap({ sunEnabled })}
          tip="Lights the hillshade from the planet's actual sun direction (tilt, orbit) for the chosen date and hour at the map centre."
        />
        {s.sunEnabled && (
          <>
            <Num label={`Day of year (${dayLabel(s.dayOfYear)})`} min={1} max={365} step={1} value={s.dayOfYear} onChange={(v) => s.setMap({ dayOfYear: Math.round(v) })} />
            <Num label="Hour (UTC)" unit="h" min={0} max={24} step={0.25} value={s.hourUtc} onChange={(hourUtc) => s.setMap({ hourUtc })} />
            <Toggle label="Day/night terminator" checked={s.terminator} onChange={(terminator) => s.setMap({ terminator })} />
            {s.sunState && (
              <p className="hint">
                Sub-solar {s.sunState.lat.toFixed(1)}°, {s.sunState.lon.toFixed(1)}° · azimuth {s.sunState.azimuthDeg.toFixed(0)}° · elevation {s.sunState.elevationDeg.toFixed(0)}°
              </p>
            )}
          </>
        )}
      </Section>

      <Section title="Vector overlays">
        {s.glyphsAvailable === false && <p className="hint warn">Label fonts are missing (public/glyphs); text labels are hidden.</p>}
        <div className="checks">
          {VECTOR_DEFS.map((v) => {
            const ok = layerAvailable(v, world);
            const why = v.stage && world && !world.stages.includes(v.stage) ? ` Needs the ${v.stage} stage.` : " Not simulated at this population detail.";
            return (
              <Toggle key={v.id} label={v.name} checked={s.vectors[v.id]} disabled={!ok} onChange={(on) => s.toggleVector(v.id, on)} tip={ok ? v.tip : `${v.tip}${why}`} />
            );
          })}
        </div>
        {s.vectors.contours && (
          <div className="field">
            <label>Contour interval</label>
            <Segmented value={String(s.contourStep)} options={STEPS.map((v) => [String(v), `${v} m`] as const)} onChange={(v) => s.setMap({ contourStep: Number(v) })} />
          </div>
        )}
      </Section>

      {world && s.worldKind === "finished" && (
        <Section title="Re-generate">
          <p className="hint">Re-run Phase F from a stage using the current Setup parameters (climate, water, people…).</p>
          <div className="chips">
            {PHASE_F_STAGES.filter((st) => world.stages.includes(st)).map((st) => (
              <button key={st} className="chip-btn" disabled={s.busy} onClick={() => void rerunFrom(st)}>
                {st}
              </button>
            ))}
          </div>
        </Section>
      )}

      {world && (
        <p className="hint pad">
          {world.cells ? `${world.cells.toLocaleString()} cells · ` : ""}radius {Math.round(world.radiusKm).toLocaleString()} km · ocean {(world.oceanFraction * 100).toFixed(0)}%
          {world.maxElevation ? ` · ${Math.round(world.minElevation)} to ${Math.round(world.maxElevation)} m` : ""}
        </p>
      )}
    </div>
  );
}
