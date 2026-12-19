import type { WorldConfig } from "@terraforge/engine-api";
import { useState } from "react";
import { Modal } from "../../components/Modal";
import { useStore } from "../../store";
import { AtmosphereSection, ClimateSection, TectonicsParams } from "../setup/sections";
import { forkAt, snapTime } from "./actions";

/** Fork a new branch at `tMyr` with a patched config (mantle heat, CO₂, …). */
export function ForkDialog({ tMyr, onClose }: { tMyr: number; onClose: () => void }) {
  const project = useStore((s) => s.project)!;
  const [cfg, setCfg] = useState<WorldConfig>(() => structuredClone(project.config));
  const [name, setName] = useState(`fork-${project.branches.length}`);
  const [t, setT] = useState(tMyr);
  const edit = (fn: (c: WorldConfig) => void) =>
    setCfg((c) => {
      const n = structuredClone(c);
      fn(n);
      return n;
    });

  return (
    <Modal
      title="Fork history"
      onClose={onClose}
      wide
      footer={
        <>
          <button onClick={onClose}>Cancel</button>
          <button
            className="primary-inline"
            disabled={!Number.isFinite(t)}
            onClick={() => {
              onClose();
              void forkAt(t, cfg, name.trim() || "fork");
            }}
          >
            Fork & run
          </button>
        </>
      }
    >
      <div className="row gap">
        <div className="field grow">
          <label htmlFor="fork-name">Branch name</label>
          <input id="fork-name" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="field">
          <label htmlFor="fork-t">Fork at (Myr)</label>
          <input id="fork-t" type="number" value={Number.isFinite(t) ? t : ""} step={project.config.timeline.frameIntervalMyr} onChange={(e) => setT(e.target.value === "" ? NaN : Number(e.target.value))} onBlur={() => Number.isFinite(t) && setT(snapTime(t))} />
        </div>
      </div>
      <p className="hint">The new branch starts from the exact state at this time and runs with the parameters below.</p>
      <div className="columns">
        <div>
          <h3>Tectonics</h3>
          <TectonicsParams cfg={cfg} edit={edit} />
        </div>
        <div>
          <h3>Atmosphere</h3>
          <AtmosphereSection cfg={cfg} edit={edit} />
          <h3>Climate & water</h3>
          <ClimateSection cfg={cfg} edit={edit} />
        </div>
      </div>
    </Modal>
  );
}
