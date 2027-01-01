/** Config editors. Props-driven so the Fork dialog can reuse them on a copy of the config. */
import { defaultConfig, LANDFORMS_MAX_LABELLED_RANGE, type PopulationDetail, type Quality, type WorldConfig } from "@terraforge/engine-api";
import { Advanced, Num, Segmented, Select, Toggle } from "../../components/controls";
import { useStore } from "../../store";
import { randomSeeds } from "./presets";
import { clickable } from "../../lib/a11y";

export interface SectionProps {
  cfg: WorldConfig;
  edit: (fn: (c: WorldConfig) => void) => void;
}

const EARTH_G = 9.81;

export function derivedGravity(cfg: WorldConfig): number {
  // g ∝ ρ·R for a uniform sphere.
  return EARTH_G * cfg.planet.radiusEarths * (cfg.planet.densityGcm3 / 5.51);
}

export function PlanetSection({ cfg, edit }: SectionProps) {
  const p = cfg.planet;
  const g = derivedGravity(cfg);
  return (
    <>
      <Num
        label="Radius"
        unit="R⊕"
        min={0.3}
        max={2}
        step={0.01}
        value={p.radiusEarths}
        onChange={(v) => edit((c) => void (c.planet.radiusEarths = v))}
        tip="Planet radius in Earth radii (6,371 km). Larger planets have more surface area, higher gravity and slower interior cooling."
      />
      <Num
        label="Ocean fraction"
        min={0.05}
        max={0.98}
        step={0.01}
        value={p.oceanFraction}
        onChange={(v) => edit((c) => void (c.planet.oceanFraction = v))}
        tip="Share of the surface under water at the start; it sets how much water the planet has. Sea level then follows that water as ridges, sediment and collisions reshape the ocean basins, so the share drifts a few points over the history, as Earth's sea level rose and fell by about 200 m."
      />
      <Num
        label="Axial tilt"
        unit="°"
        min={0}
        max={90}
        step={0.1}
        value={p.axialTiltDeg}
        onChange={(v) => edit((c) => void (c.planet.axialTiltDeg = v))}
        tip="Obliquity. Controls seasons: 0° has none; above ~54° the poles receive more annual sunlight than the equator."
      />
      <Num
        label="Rotation period"
        unit="h"
        min={4}
        max={2400}
        step={0.5}
        log
        value={p.rotationPeriodHours}
        onChange={(v) => edit((c) => void (c.planet.rotationPeriodHours = v))}
        tip="Length of a sidereal day. Fast rotation narrows circulation cells and jets (more bands); slow rotation widens the Hadley cell."
      />
      <Advanced>
        <Num
          label="Density"
          unit="g/cm³"
          min={2}
          max={9}
          step={0.01}
          value={p.densityGcm3}
          onChange={(v) => edit((c) => void (c.planet.densityGcm3 = v))}
          tip="Bulk density. With the radius it sets surface gravity (g ∝ ρR). Earth is 5.51."
        />
        <Toggle
          label={`Override gravity (derived ${g.toFixed(2)} m/s²)`}
          checked={p.gravityOverride !== null}
          onChange={(on) => edit((c) => void (c.planet.gravityOverride = on ? Math.round(g * 100) / 100 : null))}
          tip="Gravity normally follows from radius and density. Override it to decouple them."
        />
        {p.gravityOverride !== null && (
          <Num
            label="Gravity"
            unit="m/s²"
            min={1}
            max={30}
            step={0.01}
            value={p.gravityOverride}
            onChange={(v) => edit((c) => void (c.planet.gravityOverride = v))}
            tip="Surface gravity. Weak gravity lets crust grow thicker, so mountains stand higher. It also sets how fast air cools with height and how thick ice sheets get."
          />
        )}
        <Num
          label="Eccentricity"
          min={0}
          max={0.3}
          step={0.001}
          value={p.orbitalEccentricity}
          onChange={(v) => edit((c) => void (c.planet.orbitalEccentricity = v))}
          tip="Orbital eccentricity. Non-zero values make one hemisphere's seasons harsher (perihelion during its summer)."
        />
        <Num
          label="Perihelion longitude"
          unit="°"
          min={0}
          max={360}
          step={1}
          value={p.perihelionLongitudeDeg}
          onChange={(v) => edit((c) => void (c.planet.perihelionLongitudeDeg = v))}
          tip="Where on the orbit the planet is closest to its star, relative to the northern spring equinox. Earth: 283°."
        />
        <Num
          label="Solar constant"
          unit="W/m²"
          min={600}
          max={2500}
          step={1}
          value={p.solarConstant}
          onChange={(v) => edit((c) => void (c.planet.solarConstant = v))}
          tip="Stellar flux at the mean orbital distance. Earth: 1361 W/m². ±10% swings the climate from snowball to hothouse."
        />
      </Advanced>
    </>
  );
}

export function AtmosphereSection({ cfg, edit }: SectionProps) {
  const a = cfg.atmosphere;
  return (
    <>
      <Num
        label="Surface pressure"
        unit="bar"
        min={0.1}
        max={5}
        step={0.01}
        value={a.surfacePressureBar}
        onChange={(v) => edit((c) => void (c.atmosphere.surfacePressureBar = v))}
        tip="Thicker atmospheres transport more heat poleward and broaden the greenhouse effect; thin ones have large day/night swings."
      />
      <Num
        label="CO₂"
        unit="ppm"
        min={50}
        max={20000}
        step={1}
        log
        value={a.co2Ppm}
        onChange={(v) => edit((c) => void (c.atmosphere.co2Ppm = v))}
        tip="Carbon dioxide. Warming is roughly +3 °C per doubling. Pre-industrial Earth: 280 ppm."
      />
      <Select
        label="CO₂ evolution"
        value={a.co2Evolution}
        options={[
          ["fixed", "Fixed"],
          ["tectonic", "Tectonic carbon cycle"],
        ]}
        onChange={(v) => edit((c) => void (c.atmosphere.co2Evolution = v))}
        tip="Tectonic: CO₂ settles where volcanic outgassing (ridges, arcs, plumes, rising mountains) balances rock weathering, which needs warmth, rain and freshly eroded rock. Orogenies and wet tropical land cool the planet; fast spreading and big eruptions warm it. The CO₂ above is the start value and the level an Earth-like planet settles at; the finished climate uses the CO₂ reached at that time."
      />
      <Advanced>
        <Num
          label="CH₄"
          unit="ppb"
          min={0}
          max={10000}
          step={10}
          value={a.ch4Ppb}
          onChange={(v) => edit((c) => void (c.atmosphere.ch4Ppb = v))}
          tip="Methane. A strong but short-lived greenhouse gas. Pre-industrial Earth: ~700 ppb."
        />
        <Num
          label="O₂ fraction"
          min={0}
          max={0.4}
          step={0.005}
          value={a.o2Fraction}
          onChange={(v) => edit((c) => void (c.atmosphere.o2Fraction = v))}
          tip="Oxygen share. Affects habitability and fire-driven biomes (above ~0.25 wildfires become very frequent)."
        />
        <Num
          label="Aerosol optical depth"
          min={0}
          max={1}
          step={0.01}
          value={a.aerosolOpticalDepth}
          onChange={(v) => edit((c) => void (c.atmosphere.aerosolOpticalDepth = v))}
          tip="Haze/dust that reflects sunlight. Higher values cool the surface."
        />
      </Advanced>
    </>
  );
}

/** Plate-level parameters (no seeds): reused by the Fork dialog. */
export function TectonicsParams({ cfg, edit }: SectionProps) {
  const t = cfg.tectonics;
  return (
    <>
      <Num
        label="Mantle heat"
        min={0.3}
        max={2.5}
        step={0.01}
        value={t.mantleHeat}
        onChange={(v) => edit((c) => void (c.tectonics.mantleHeat = v))}
        tip="Relative mantle heat flow (Earth = 1). Hotter mantles drive faster plates, more rifting and more volcanism."
      />
      <Num
        label="Hotspots"
        min={0}
        max={40}
        step={1}
        value={t.hotspotCount}
        onChange={(v) => edit((c) => void (c.tectonics.hotspotCount = Math.round(v)))}
        tip="Mantle plumes that build island chains (like Hawaii) and large igneous provinces, and can trigger rifts."
      />
      <Select
        label="Secular cooling"
        value={t.secularCooling}
        options={[
          ["off", "Off (constant)"],
          ["sluggish", "Sluggish past (Korenaga)"],
          ["conventional", "Vigorous past"],
        ]}
        onChange={(v) => edit((c) => void (c.tectonics.secularCooling = v))}
        tip="The mantle cools as the planet ages. Sluggish: a hot young mantle made stiff plates that moved slower. Vigorous: faster plates in the past. Both melt more mantle (more volcanic CO₂) when young."
      />
      {t.secularCooling !== "off" && (
        <Num
          label="Planet age today"
          unit="Gyr"
          min={0.5}
          max={10}
          step={0.1}
          value={t.planetAgeGyr}
          onChange={(v) => edit((c) => void (c.tectonics.planetAgeGyr = v))}
          tip="Age of the planet at the end of the timeline (Earth: 4.5). The history starts its duration earlier."
        />
      )}
      <Toggle
        label="Auto oceanic plate count"
        checked={t.oceanicPlateCount === null}
        onChange={(on) => edit((c) => void (c.tectonics.oceanicPlateCount = on ? null : 7))}
        tip="Oceanic plates fill the space around the continental plates. Auto picks a count from the planet size."
      />
      {t.oceanicPlateCount !== null && (
        <Num
          label="Oceanic plates"
          min={1}
          max={40}
          step={1}
          value={t.oceanicPlateCount}
          onChange={(v) => edit((c) => void (c.tectonics.oceanicPlateCount = Math.round(v)))}
        />
      )}
      <Num
        label="Continental crust fraction"
        min={0.05}
        max={0.7}
        step={0.01}
        value={t.continentalCrustFraction}
        onChange={(v) => edit((c) => void (c.tectonics.continentalCrustFraction = v))}
        tip="Share of the surface covered by buoyant continental crust (including shelves). Earth ≈ 0.35–0.40."
      />
      <Toggle
        label="Quick tectonics"
        checked={t.quick}
        onChange={(v) => edit((c) => void (c.tectonics.quick = v))}
        tip="Coarser steps and simplified collisions. Much faster history, less detailed orogens."
      />
    </>
  );
}

export function ContinentsSection({ cfg, edit }: SectionProps) {
  const seeds = cfg.tectonics.continentalSeeds;
  const selected = useStore((s) => s.selectedSeed);
  const select = useStore((s) => s.selectSeed);
  const tool = useStore((s) => s.tool);
  const setTool = useStore((s) => s.setTool);
  const sel = selected !== null ? seeds[selected] : undefined;

  return (
    <>
      <div className="row gap">
        <button className={tool === "seed" ? "active" : ""} onClick={() => setTool(tool === "seed" ? "inspect" : "seed")}>
          {tool === "seed" ? "Placing seeds…" : "Place seeds"}
        </button>
        <button
          onClick={() => {
            edit((c) => void (c.tectonics.continentalSeeds = randomSeeds()));
            select(null);
          }}
        >
          Randomize
        </button>
        <button
          disabled={!seeds.length}
          onClick={() => {
            edit((c) => void (c.tectonics.continentalSeeds = []));
            select(null);
          }}
        >
          Clear
        </button>
      </div>
      <p className="hint">
        {seeds.length === 0
          ? "No seeds: continents are placed procedurally. Click the map with “Place seeds” to add cratons."
          : "Click a seed to select it, drag to move, Delete to remove. Arrows show 50 Myr of drift."}
      </p>
      {seeds.length > 0 && (
        <ul className="list compact">
          {seeds.map((s, i) => (
            <li key={i} className={i === selected ? "selected" : ""} {...clickable(() => select(i), i === selected)}>
              <span>
                #{i + 1} · {s.lat.toFixed(1)}°, {s.lon.toFixed(1)}°
              </span>
              <span className="muted small">
                size {s.size.toFixed(2)} {s.drift ? `· ${s.drift.cmPerYr} cm/yr` : "· random drift"}
              </span>
            </li>
          ))}
        </ul>
      )}
      {sel && selected !== null && (
        <div className="subpanel">
          <div className="subpanel-head">
            <strong>Seed #{selected + 1}</strong>
            <button
              className="danger small"
              onClick={() => {
                edit((c) => void c.tectonics.continentalSeeds.splice(selected, 1));
                select(null);
              }}
            >
              Delete
            </button>
          </div>
          <Num
            label="Size"
            min={0.1}
            max={3}
            step={0.01}
            value={sel.size}
            onChange={(v) => edit((c) => void (c.tectonics.continentalSeeds[selected]!.size = v))}
            tip="Relative craton area (1 ≈ an Australia-sized continent)."
          />
          <Num
            label="Craton age"
            unit="Myr"
            min={200}
            max={4000}
            step={50}
            value={sel.cratonAgeMyr}
            onChange={(v) => edit((c) => void (c.tectonics.continentalSeeds[selected]!.cratonAgeMyr = v))}
            tip="Age of the stable continental core. Old cratons are thick, cold, flat and resist rifting."
          />
          <Toggle
            label="Specify drift"
            checked={sel.drift !== null}
            onChange={(on) => edit((c) => void (c.tectonics.continentalSeeds[selected]!.drift = on ? { bearingDeg: 90, cmPerYr: 3 } : null))}
            tip="Initial plate motion. Off lets the simulation choose a direction and speed."
          />
          {sel.drift && (
            <>
              <Num
                label="Bearing"
                unit="°"
                min={0}
                max={359}
                step={1}
                value={sel.drift.bearingDeg}
                onChange={(v) => edit((c) => void (c.tectonics.continentalSeeds[selected]!.drift!.bearingDeg = v))}
                tip="Direction of motion, clockwise from north."
              />
              <Num
                label="Speed"
                unit="cm/yr"
                min={0}
                max={15}
                step={0.1}
                value={sel.drift.cmPerYr}
                onChange={(v) => edit((c) => void (c.tectonics.continentalSeeds[selected]!.drift!.cmPerYr = v))}
                tip="Plate speed. Earth's plates move 1–10 cm/yr (fingernail growth ≈ 3 cm/yr)."
              />
            </>
          )}
        </div>
      )}
      <h3>Plates</h3>
      <TectonicsParams cfg={cfg} edit={edit} />
    </>
  );
}

export function TimelineSection({ cfg, edit }: SectionProps) {
  const t = cfg.timeline;
  const frames = Math.floor(t.durationMyr / Math.max(0.1, t.frameIntervalMyr));
  return (
    <>
      <Num
        label="Duration"
        unit="Myr"
        min={20}
        max={4000}
        step={10}
        value={t.durationMyr}
        onChange={(v) => edit((c) => void (c.timeline.durationMyr = v))}
        tip="How much geological time Phase H simulates. A supercontinent cycle takes roughly 300–500 Myr."
      />
      <Advanced label="Steps and recording">
        <Num
          label="Step"
          unit="Myr"
          min={0.5}
          max={10}
          step={0.5}
          value={t.stepMyr}
          onChange={(v) => edit((c) => void (c.timeline.stepMyr = v))}
          tip="Simulation time step. Smaller is more accurate and slower."
        />
        <Num
          label="Frame interval"
          unit="Myr"
          min={1}
          max={50}
          step={1}
          value={t.frameIntervalMyr}
          onChange={(v) => edit((c) => void (c.timeline.frameIntervalMyr = v))}
          tip="How often a lightweight scrub frame is recorded for the timeline."
        />
        <Num
          label="Checkpoint interval"
          unit="Myr"
          min={5}
          max={200}
          step={5}
          value={t.checkpointIntervalMyr}
          onChange={(v) => edit((c) => void (c.timeline.checkpointIntervalMyr = v))}
          tip="How often the exact resumable state is saved. Finishing or forking between checkpoints re-simulates from the previous one."
        />
      </Advanced>
      <p className="hint">
        {frames} frames · {Math.floor(t.durationMyr / Math.max(1, t.checkpointIntervalMyr))} checkpoints
      </p>
    </>
  );
}

export function ClimateSection({ cfg, edit }: SectionProps) {
  const lf = { ...defaultConfig().landforms, ...cfg.landforms };
  return (
    <>
      <Toggle
        label="Ice-age cycles"
        checked={cfg.climate.iceAgeCycles}
        onChange={(v) => edit((c) => void (c.climate.iceAgeCycles = v))}
        tip="Orbital (Milankovitch-style) forcing in the recent epoch: glacial carving, moraines, pluvial lakes and lowered sea level."
      />
      <Num
        label="Climate variability"
        min={0}
        max={1}
        step={0.01}
        value={cfg.climate.variability}
        onChange={(v) => edit((c) => void (c.climate.variability = v))}
        tip="Year-to-year noise: droughts, wet spells and extreme events in the recent epoch."
      />
      <h3>Water</h3>
      <Num
        label="Erosion strength"
        min={0}
        max={3}
        step={0.01}
        value={cfg.hydrology.erosionStrength}
        onChange={(v) => edit((c) => void (c.hydrology.erosionStrength = v))}
        tip="Stream-power erosion multiplier. Higher values carve deeper valleys and lower, rounder mountains."
      />
      <Num
        label="River threshold"
        unit="m³/s"
        min={1}
        max={1000}
        step={1}
        log
        value={cfg.hydrology.riverThresholdM3s}
        onChange={(v) => edit((c) => void (c.hydrology.riverThresholdM3s = v))}
        tip="Minimum mean discharge drawn as a river. Lower values show more, smaller streams."
      />
      <Num
        label="Lake evaporation"
        min={0.1}
        max={3}
        step={0.01}
        value={cfg.hydrology.lakeEvaporationFactor}
        onChange={(v) => edit((c) => void (c.hydrology.lakeEvaporationFactor = v))}
        tip="Evaporation multiplier for lakes. Higher values shrink lakes and create more salt pans and endorheic basins."
      />
      <h3>Landforms</h3>
      <Num
        label="Labelled landforms"
        min={LANDFORMS_MAX_LABELLED_RANGE.min}
        max={LANDFORMS_MAX_LABELLED_RANGE.max}
        step={1}
        value={lf.maxLabelled}
        onChange={(v) => edit((c) => void (c.landforms = { ...lf, ...c.landforms, maxLabelled: Math.round(v) }))}
        tip="How many canyons, fjords, deltas, moraines and other landforms get a map label; the largest of each kind are labelled first. Every notable feature is still generated and shown in the inspector. The simulation usually yields about 70–175 notable features on Standard, so very high values may label fewer than requested."
      />
      <Toggle
        label="Limit per kind"
        checked={lf.perKindCap !== null}
        onChange={(v) => edit((c) => void (c.landforms = { ...lf, ...c.landforms, perKindCap: v ? 4 : null }))}
        tip="Caps how many features of each kind are generated (e.g. at most 4 alluvial fans). Off: every notable feature the simulation produces is kept."
      />
      {lf.perKindCap !== null && (
        <Num
          label="Per kind"
          min={1}
          max={50}
          step={1}
          value={lf.perKindCap}
          onChange={(v) => edit((c) => void (c.landforms = { ...lf, ...c.landforms, perKindCap: Math.round(v) }))}
          tip="Most features per common kind (rarer kinds such as eskers and drumlins scale down; calderas stay at 2)."
        />
      )}
    </>
  );
}

const RANK: Record<PopulationDetail, number> = { off: 0, low: 1, medium: 2, high: 3, extreme: 4 };

/** Setup note: extra bookkeeping when the chronicle is deeper than the population tier. */
function chronicleCost(pop: PopulationDetail, chron: PopulationDetail | undefined): string | null {
  if (!chron || RANK[chron] <= RANK[pop]) return null;
  const extra = chron === "extreme" ? "settlements, regions and band agents (≈ +5–10 s on Standard)" : chron === "high" ? "settlements, regions and routes (≈ +1–3 s on Standard)" : "settlements (≈ +0.5 s)";
  return `Chronicle deeper than the population detail: the finish also tracks ${extra}. Population density is unchanged.`;
}

const DETAIL: readonly (readonly [PopulationDetail, string])[] = [
  ["off", "Off"],
  ["low", "Low"],
  ["medium", "Medium"],
  ["high", "High"],
  ["extreme", "Extreme"],
];

export function PeopleSection({ cfg, edit }: SectionProps) {
  const p = cfg.population;
  const tool = useStore((s) => s.tool);
  const setTool = useStore((s) => s.setTool);
  const off = p.detail === "off";
  return (
    <>
      <Select
        label="Detail"
        value={p.detail}
        options={DETAIL}
        onChange={(v) => edit((c) => void (c.population.detail = v))}
        tip="Low: density only. Medium: settlements and regions. High: routes and a chronicle. Extreme: migrations and agent-level history."
      />
      <Toggle
        label="Historical eras"
        disabled={off}
        checked={p.eras}
        onChange={(v) => edit((c) => void (c.population.eras = v))}
        tip="Simulate eras of expansion, conflict and collapse; produces the Chronicle."
      />
      <Select
        label="Chronicle detail"
        value={p.chronicleDetail ?? (p.detail === "off" ? "low" : p.detail)}
        options={DETAIL.slice(1) as readonly (readonly [Exclude<PopulationDetail, "off">, string])[]}
        onChange={(v) =>
          edit((c) => {
            // Same as the population tier = the default (kept out of the recipe).
            if (v === c.population.detail) delete c.population.chronicleDetail;
            else c.population.chronicleDetail = v;
          })
        }
        tip="Depth of the written history, independent of the population detail. Low: the ages and their climate. Medium: + towns founded and abandoned. High: + regions, civilizations, routes and migrations, era maps by region. Extreme: + causes, lineages and older name forms."
      />
      {!off && p.eras && chronicleCost(p.detail, p.chronicleDetail) && <p className="hint">{chronicleCost(p.detail, p.chronicleDetail)}</p>}
      <Num
        label="Simulated years"
        unit="yr"
        min={1000}
        max={200000}
        step={500}
        log
        disabled={off}
        value={p.simYears}
        onChange={(v) => edit((c) => void (c.population.simYears = Math.round(v)))}
        tip="Length of human history simulated before the present."
      />
      <Num
        label="Tech mobility"
        min={0}
        max={1}
        step={0.01}
        disabled={off}
        value={p.techMobility}
        onChange={(v) => edit((c) => void (c.population.techMobility = v))}
        tip="How easily people cross seas, deserts and mountains. Low values keep cultures isolated."
      />
      <h3>Spawn points</h3>
      <div className="row gap">
        <button disabled={off} className={tool === "spawn" ? "active" : ""} onClick={() => setTool(tool === "spawn" ? "inspect" : "spawn")}>
          {tool === "spawn" ? "Placing spawns…" : "Place spawns"}
        </button>
        <button disabled={!p.spawns.length} onClick={() => edit((c) => void (c.population.spawns = []))}>
          Auto
        </button>
      </div>
      {p.spawns.length === 0 ? (
        <p className="hint">Auto: origins are chosen from the most habitable regions.</p>
      ) : (
        p.spawns.map((s, i) => (
          <div key={i} className="subpanel">
            <div className="subpanel-head">
              <strong>
                Spawn #{i + 1} · {s.lat.toFixed(1)}°, {s.lon.toFixed(1)}°
              </strong>
              <button className="danger small" onClick={() => edit((c) => void c.population.spawns.splice(i, 1))}>
                Delete
              </button>
            </div>
            <Num
              label="Start"
              unit="kyr BP"
              min={1}
              max={Math.max(1, Math.floor(p.simYears / 1000))}
              step={1}
              value={s.startKyrBp}
              onChange={(v) => edit((c) => void (c.population.spawns[i]!.startKyrBp = v))}
              tip="When this population appears, in thousands of years before present (within the simulated years; earlier starts are clamped)."
            />
            <Num
              label="Initial size"
              min={10}
              max={100000}
              step={10}
              log
              value={s.initialSize}
              onChange={(v) => edit((c) => void (c.population.spawns[i]!.initialSize = Math.round(v)))}
              tip="Founding population."
            />
          </div>
        ))
      )}
    </>
  );
}

export const QUALITIES: readonly (readonly [Quality, string, string])[] = [
  ["draft", "Draft", "41k cells · ~49 km"],
  ["standard", "Standard", "164k cells · ~25 km"],
  ["high", "High", "655k cells · ~12 km"],
  ["ultra", "Ultra", "2.6M cells · ~6 km"],
];

export function QualitySection({ cfg, edit }: SectionProps) {
  return (
    <>
      <Segmented value={cfg.quality} options={QUALITIES.map(([q, n]) => [q, n] as const)} onChange={(q) => edit((c) => void (c.quality = q))} />
      <ul className="list compact">
        {QUALITIES.map(([q, name, cells]) => (
          <li key={q} className={q === cfg.quality ? "selected" : ""} {...clickable(() => edit((c) => void (c.quality = q)), q === cfg.quality)}>
            <span>{name}</span>
            <span className="muted small">{cells}</span>
          </li>
        ))}
      </ul>
      <p className="hint">Mesh resolution for both history and the finished world. Higher tiers take roughly 4× longer each.</p>
    </>
  );
}
