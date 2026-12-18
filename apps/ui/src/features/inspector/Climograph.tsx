const MONTH_LETTERS = "JFMAMJJASOND";

/** Walter–Lieth-style climograph: precipitation bars (mm) and a temperature line (°C). */
export function Climograph({ temperature, precipitation }: { temperature: number[]; precipitation: number[] }) {
  const W = 260;
  const H = 140;
  const L = 30;
  const R = 34;
  const T = 18;
  const B = 18;
  const pw = W - L - R;
  const ph = H - T - B;
  const tMin = Math.min(-10, Math.floor(Math.min(...temperature) / 10) * 10);
  const tMax = Math.max(30, Math.ceil(Math.max(...temperature) / 10) * 10);
  const pMax = Math.max(100, Math.ceil(Math.max(...precipitation) / 50) * 50);
  const bw = pw / 12;
  const ty = (t: number) => T + ph - ((t - tMin) / (tMax - tMin)) * ph;
  const py = (p: number) => T + ph - (p / pMax) * ph;
  const line = temperature.map((t, i) => `${i ? "L" : "M"}${(L + bw * (i + 0.5)).toFixed(1)},${ty(t).toFixed(1)}`).join("");
  const annualT = temperature.reduce((a, b) => a + b, 0) / 12;
  const annualP = precipitation.reduce((a, b) => a + b, 0);
  const tTicks: number[] = [];
  for (let t = tMin; t <= tMax; t += 10) tTicks.push(t);

  return (
    <figure className="climograph">
      <svg viewBox={`0 0 ${W} ${H}`} width="100%" role="img" aria-label="Climograph">
        {tTicks.map((t) => (
          <g key={t}>
            <line x1={L} x2={W - R} y1={ty(t)} y2={ty(t)} className={t === 0 ? "zero" : "grid"} />
            <text x={L - 4} y={ty(t) + 3} textAnchor="end" className="axis-t">
              {t}
            </text>
          </g>
        ))}
        {[0, 0.5, 1].map((f) => (
          <text key={f} x={W - R + 4} y={py(pMax * f) + 3} className="axis-p">
            {Math.round(pMax * f)}
          </text>
        ))}
        {precipitation.map((p, i) => (
          <rect key={i} x={L + bw * i + 2} y={py(p)} width={bw - 4} height={Math.max(0, T + ph - py(p))} className="bar">
            <title>
              {MONTH_LETTERS[i]}: {p.toFixed(0)} mm, {temperature[i]?.toFixed(1)} °C
            </title>
          </rect>
        ))}
        <path d={line} className="tline" />
        {temperature.map((t, i) => (
          <circle key={i} cx={L + bw * (i + 0.5)} cy={ty(t)} r={2} className="tdot" />
        ))}
        {[...MONTH_LETTERS].map((m, i) => (
          <text key={i} x={L + bw * (i + 0.5)} y={H - 5} textAnchor="middle" className="axis-m">
            {m}
          </text>
        ))}
        <text x={L - 4} y={9} textAnchor="end" className="axis-t">
          °C
        </text>
        <text x={W - R + 4} y={9} className="axis-p">
          mm
        </text>
      </svg>
      <figcaption className="muted small">
        Mean {annualT.toFixed(1)} °C · {Math.round(annualP).toLocaleString()} mm/yr
      </figcaption>
    </figure>
  );
}
