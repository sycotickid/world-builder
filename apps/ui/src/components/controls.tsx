import { type ReactNode, useEffect, useState } from "react";

/** Small "?" badge that reveals an explanatory tooltip on hover/focus. */
export function Tip({ text }: { text: string }) {
  return (
    <span className="tip" tabIndex={0} aria-label={text}>
      ?<span className="tip-body">{text}</span>
    </span>
  );
}

export function FieldLabel({ label, tip, value }: { label: ReactNode; tip?: string | undefined; value?: ReactNode }) {
  return (
    <div className="field-label">
      <span>
        {label}
        {tip && <Tip text={tip} />}
      </span>
      {value !== undefined && <span className="field-value">{value}</span>}
    </div>
  );
}

interface NumProps {
  label: ReactNode;
  value: number;
  onChange: (v: number) => void;
  min: number;
  max: number;
  step?: number;
  unit?: string;
  tip?: string;
  /** Logarithmic slider (for quantities spanning decades, e.g. CO₂). */
  log?: boolean;
  disabled?: boolean;
  digits?: number;
}

/** Slider + numeric input pair. */
export function Num({ label, value, onChange, min, max, step = 0.01, unit, tip, log, disabled, digits }: NumProps) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(fmt(value, digits ?? decimals(step))), [value, step, digits]);
  const toSlider = (v: number) => (log ? Math.log10(Math.max(v, min)) : v);
  const fromSlider = (v: number) => (log ? round(10 ** v, step) : v);
  const commit = (s: string) => {
    const v = Number(s);
    if (Number.isFinite(v)) onChange(Math.max(min, Math.min(max, v)));
    else setText(String(value));
  };
  return (
    <div className={`num ${disabled ? "disabled" : ""}`}>
      <FieldLabel label={label} tip={tip} />
      <div className="num-row">
        <input
          type="range"
          disabled={disabled}
          min={toSlider(min)}
          max={toSlider(max)}
          step={log ? (toSlider(max) - toSlider(min)) / 200 : step}
          value={toSlider(value)}
          onChange={(e) => onChange(fromSlider(Number(e.target.value)))}
        />
        <input
          type="number"
          disabled={disabled}
          value={text}
          step={step}
          min={min}
          max={max}
          onChange={(e) => setText(e.target.value)}
          onBlur={(e) => commit(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && commit((e.target as HTMLInputElement).value)}
        />
        {unit && <span className="unit">{unit}</span>}
      </div>
    </div>
  );
}

function decimals(step: number): number {
  const s = String(step);
  return s.includes(".") ? s.split(".")[1]!.length : 0;
}

function round(v: number, step: number): number {
  return Math.round(v / step) * step;
}

function fmt(v: number, d: number): string {
  return Number.isInteger(v) && d === 0 ? String(v) : v.toFixed(Math.min(4, d));
}

export function Toggle({ label, checked, onChange, tip, disabled }: { label: ReactNode; checked: boolean; onChange: (v: boolean) => void; tip?: string; disabled?: boolean }) {
  return (
    <label className={`toggle ${disabled ? "disabled" : ""}`}>
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span>{label}</span>
      {tip && <Tip text={tip} />}
    </label>
  );
}

export function Select<T extends string>({
  label,
  value,
  options,
  onChange,
  tip,
}: {
  label: ReactNode;
  value: T;
  options: readonly (readonly [T, string])[];
  onChange: (v: T) => void;
  tip?: string;
}) {
  return (
    <div className="select">
      <FieldLabel label={label} tip={tip} />
      <select value={value} onChange={(e) => onChange(e.target.value as T)}>
        {options.map(([v, name]) => (
          <option key={v} value={v}>
            {name}
          </option>
        ))}
      </select>
    </div>
  );
}

export function Segmented<T extends string>({ value, options, onChange }: { value: T; options: readonly (readonly [T, string])[]; onChange: (v: T) => void }) {
  return (
    <div className="segmented">
      {options.map(([v, name]) => (
        <button key={v} className={v === value ? "active" : ""} onClick={() => onChange(v)}>
          {name}
        </button>
      ))}
    </div>
  );
}

export function Section({ title, children, actions }: { title: ReactNode; children: ReactNode; actions?: ReactNode }) {
  return (
    <section className="panel-section">
      <header>
        <h2>{title}</h2>
        {actions}
      </header>
      {children}
    </section>
  );
}

export function Advanced({ children, label = "Advanced" }: { children: ReactNode; label?: string }) {
  return (
    <details className="advanced">
      <summary>{label}</summary>
      {children}
    </details>
  );
}

export function ProgressBar({ fraction }: { fraction: number }) {
  return (
    <div className="progress">
      <div style={{ width: `${Math.round(Math.max(0, Math.min(1, fraction)) * 100)}%` }} />
    </div>
  );
}
