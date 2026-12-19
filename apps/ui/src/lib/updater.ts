/**
 * Desktop auto-update (Tauri updater → GitHub Releases `latest.json`). No-op in the browser.
 */
export interface UpdateInfo {
  version: string;
  notes: string | null;
  install: (onProgress?: (fraction: number) => void) => Promise<void>;
}

const isTauri = () => "__TAURI_INTERNALS__" in window;

export async function checkForUpdate(): Promise<UpdateInfo | null> {
  // The web build never updates itself (and does not bundle the Tauri plugins).
  if (import.meta.env.MODE === "web" || !isTauri()) return null;
  const { check } = await import("@tauri-apps/plugin-updater");
  const update = await check();
  if (!update) return null;
  return {
    version: update.version,
    notes: update.body ?? null,
    install: async (onProgress) => {
      let total = 0;
      let done = 0;
      await update.downloadAndInstall((e) => {
        if (e.event === "Started") total = e.data.contentLength ?? 0;
        if (e.event === "Progress") {
          done += e.data.chunkLength;
          if (total > 0) onProgress?.(done / total);
        }
      });
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    },
  };
}
