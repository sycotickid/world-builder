import { type ComponentType, useState } from "react";
import { Tip } from "../../components/controls";
import { useStore } from "../../store";
import { createAndRun, previewPlates } from "../timeline/actions";
import { PRESETS, presetConfig, randomSeed } from "./presets";
import {
  AtmosphereSection,
  ClimateSection,
  ContinentsSection,
  PeopleSection,
  PlanetSection,
  QualitySection,
  type SectionProps,
  TimelineSection,
} from "./sections";

const STEPS: { id: string; name: string; Body: ComponentType<SectionProps> }[] = [
  { id: "planet", name: "Planet", Body: PlanetSection },
  { id: "atmosphere", name: "Atmosphere", Body: AtmosphereSection },
  { id: "continents", name: "Continents", Body: ContinentsSection },
  { id: "timeline", name: "Timeline", Body: TimelineSection },
  { id: "climate", name: "Climate & water", Body: ClimateSection },
  { id: "people", name: "People", Body: PeopleSection },
  { id: "quality", name: "Quality", Body: QualitySection },
];

export function SetupPanel() {
  const config = useStore((s) => s.config);
  const setConfig = useStore((s) => s.setConfig);
  const replaceConfig = useStore((s) => s.replaceConfig);
  const name = useStore((s) => s.projectName);
  const setName = useStore((s) => s.setProjectName);
  const busy = useStore((s) => s.job !== null);
  const setTool = useStore((s) => s.setTool);
  const [step, setStep] = useState(0);
  const [preset, setPreset] = useState("");
  const current = STEPS[step]!;

  const go = (i: number) => {
    setStep(i);
    // Placement tools belong to their screens.
    const tool = useStore.getState().tool;
    if ((tool === "seed" && STEPS[i]!.id !== "continents") || (tool === "spawn" && STEPS[i]!.id !== "people")) setTool("inspect");
  };

  return (
    <div className="setup">
      <section className="panel-section">
        <div className="field">
          <label htmlFor="proj-name">Project name</label>
          <input id="proj-name" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="field">
          <label htmlFor="seed">
            Seed <Tip text="Every world is a pure function of its seed and config: the same seed always gives the same planet." />
          </label>
          <div className="row">
            <input id="seed" className="grow" value={config.seed} onChange={(e) => setConfig((c) => void (c.seed = e.target.value))} />
            <button className="icon-btn" title="Random seed" onClick={() => setConfig((c) => void (c.seed = randomSeed()))}>
              🎲
            </button>
          </div>
        </div>
        <div className="field">
          <label htmlFor="preset">Preset</label>
          <select aria-label="Preset"
            id="preset"
            value={preset}
            onChange={(e) => {
              const p = PRESETS.find((x) => x.id === e.target.value);
              setPreset(e.target.value);
              if (p) replaceConfig(presetConfig(p, useStore.getState().config));
            }}
          >
            <option value="">Choose a preset…</option>
            {PRESETS.map((p) => (
              <option key={p.id} value={p.id} title={p.description}>
                {p.name}
              </option>
            ))}
          </select>
          {preset && <p className="hint">{PRESETS.find((p) => p.id === preset)?.description}</p>}
        </div>
      </section>

      <nav className="stepper">
        {STEPS.map((s, i) => (
          <button key={s.id} className={i === step ? "active" : ""} onClick={() => go(i)}>
            <span className="step-num">{i + 1}</span>
            {s.name}
          </button>
        ))}
      </nav>

      <section className="panel-section step-body">
        <header>
          <h2>{current.name}</h2>
        </header>
        <current.Body cfg={config} edit={setConfig} />
        <div className="row gap step-nav">
          <button disabled={step === 0} onClick={() => go(step - 1)}>
            ← Back
          </button>
          <button disabled={step === STEPS.length - 1} onClick={() => go(step + 1)}>
            Next →
          </button>
        </div>
      </section>

      <footer className="setup-footer">
        <button disabled={busy} onClick={() => void previewPlates()} title="Instant Draft plate layout, no history">
          Preview plates
        </button>
        <button className="primary" disabled={busy} onClick={() => void createAndRun()}>
          Create & run history
        </button>
      </footer>
    </div>
  );
}
