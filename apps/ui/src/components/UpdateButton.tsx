import { useEffect, useState } from "react";
import { checkForUpdate, type UpdateInfo } from "../lib/updater";

/** Shows "Update to vX" when the desktop updater finds a newer release. Silent otherwise. */
export function UpdateButton() {
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [progress, setProgress] = useState<number | null>(null);
  const [failed, setFailed] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    // Offline, no published release yet, or browser build: stay silent.
    checkForUpdate()
      .then((u) => alive && setUpdate(u))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  if (!update) return null;
  const install = () => {
    setProgress(0);
    setFailed(null);
    update.install((f) => setProgress(f)).catch((e: unknown) => {
      setProgress(null);
      setFailed(String(e));
    });
  };
  return (
    <button
      className="small primary"
      onClick={install}
      disabled={progress !== null}
      title={failed ?? update.notes ?? `Install version ${update.version} and restart`}
    >
      {progress !== null ? `Updating… ${Math.round(progress * 100)}%` : `Update to v${update.version}`}
    </button>
  );
}
