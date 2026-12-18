import { useEffect, useState } from "react";
import { engine } from "../../engine";
import { errorText } from "../../lib/errors";
import { useStore } from "../../store";
import { Markdown } from "./markdown";

/** Population-era chronicle for the finished world, in a right-hand drawer. */
export function ChronicleDrawer() {
  const open = useStore((s) => s.chronicleOpen);
  const setOpen = useStore((s) => s.setChronicleOpen);
  const worldId = useStore((s) => s.world?.id ?? null);
  const [md, setMd] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    if (!open || !worldId) return;
    let alive = true;
    setMd(null);
    setErr(null);
    engine.chronicle(worldId).then(
      (s) => alive && setMd(s),
      (e: unknown) => alive && setErr(errorText(e)),
    );
    return () => {
      alive = false;
    };
  }, [open, worldId]);

  if (!open) return null;
  return (
    <aside className="drawer">
      <header>
        <h3>Chronicle</h3>
        <button className="icon" onClick={() => setOpen(false)} aria-label="Close">
          ×
        </button>
      </header>
      <div className="drawer-body">
        {!md && !err && <p className="hint">Loading…</p>}
        {err && <p className="hint warn">{err}</p>}
        {md && <Markdown source={md} />}
      </div>
    </aside>
  );
}
