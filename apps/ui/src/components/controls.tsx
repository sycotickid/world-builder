import { type ReactNode, useEffect, useId, useState } from "react";

/** Plain-text accessible name from a label node (strings/numbers; otherwise undefined). */
function textOf(n: ReactNode): string | undefined {
  if (typeof n === "string" || typeof n === "number") return String(n);
  if (Array.isArray(n)) {
    const parts = n.map(textOf);
    return parts.every((x) => x !== undefined) ? parts.join("") : undefined;
  }
  return undefined;
}

/** Small "?" badge that reveals an explanatory tooltip on hover/focus. */
export function Tip({ text }: { text: string }) {
  return (
    <span className="tip" tabIndex={0} aria-label={text}>
      ?<span className="tip-body">{text}</span>
    </span>
  );
}

export function FieldLabel({ label, tip, value, htmlFor, id }: { label: ReactNode; tip?: string | undefined; value?: ReactNode; htmlFor?: string; id?: string }) {
  return (
    <div className="field-label">
      <span>
        {htmlFor ? (
          <label htmlFor={htmlFor} id={id}>
            {label}
          </label>
        ) : (
          <span id={id}>{label}</span>
        )}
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
  const id = useId();
  const name = textOf(label);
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
      <FieldLabel label={label} tip={tip} htmlFor={`${id}-n`} id={`${id}-l`} />
      <div className="num-row">
        <input
          type="range"
          aria-labelledby={`${id}-l`}
          aria-valuetext={unit ? `${fmt(value, digits ?? decimals(step))} ${unit}` : undefined}
          title={name}
          disabled={disabled}
          min={toSlider(min)}
          max={toSlider(max)}
          step={log ? (toSlider(max) - toSlider(min)) / 200 : step}
          value={toSlider(value)}
          onChange={(e) => onChange(fromSlider(Number(e.target.value)))}
        />
        <input
          type="number"
          id={`${id}-n`}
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
  const id = useId();
  return (
    <div className="select">
      <FieldLabel label={label} tip={tip} htmlFor={id} />
      <select id={id} value={value} onChange={(e) => onChange(e.target.value as T)}>
        {options.map(([v, name]) => (
          <option key={v} value={v}>
            {name}
          </option>
        ))}
      </select>
    </div>
  );
}

export function Segmented<T extends string>({ value, options, onChange, label }: { value: T; options: readonly (readonly [T, string])[]; onChange: (v: T) => void; label?: string }) {
  return (
    <div className="segmented" role="group" aria-label={label}>
      {options.map(([v, name]) => (
        <button key={v} type="button" aria-pressed={v === value} className={v === value ? "active" : ""} onClick={() => onChange(v)}>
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

export function ProgressBar({ fraction, label = "Progress" }: { fraction: number; label?: string }) {
  const pct = Math.round(Math.max(0, Math.min(1, fraction)) * 100);
  return (
    <div className="progress" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
      <div style={{ width: `${pct}%` }} />
    </div>
  );
}
