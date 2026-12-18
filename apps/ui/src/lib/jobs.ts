import type { ProgressEvent } from "@terraforge/engine-api";
import { engine } from "../engine";
import { type JobKind, store } from "../store";
import { errorText, isCancelled } from "./errors";

/**
 * Runs one long engine job with progress in the top bar, cancel support and error toasts.
 * Returns null when it failed or was cancelled.
 */
export async function runJob<T>(
  kind: JobKind,
  label: string,
  fn: (onProgress: (e: ProgressEvent) => void) => Promise<T>,
  onProgress?: (e: ProgressEvent) => void,
): Promise<T | null> {
  if (store().job) {
    store().pushToast("error", `Busy: ${store().job?.label}. Wait or cancel it first.`);
    return null;
  }
  store().startJob(kind, label);
  try {
    return await fn((e) => {
      store().updateJob(e);
      onProgress?.(e);
    });
  } catch (e) {
    if (isCancelled(e)) store().pushToast("info", `${label}: cancelled`);
    else store().pushToast("error", `${label} failed: ${errorText(e)}`);
    return null;
  } finally {
    store().endJob();
  }
}

/** Short one-off call with an error toast (no progress). */
export async function attempt<T>(label: string, fn: () => Promise<T>): Promise<T | null> {
  try {
    return await fn();
  } catch (e) {
    store().pushToast("error", `${label}: ${errorText(e)}`);
    return null;
  }
}

export async function cancelJob(): Promise<void> {
  const id = store().job?.jobId;
  if (!id) {
    store().pushToast("info", "Job has not reported an id yet; try again in a moment.");
    return;
  }
  await attempt("Cancel", () => engine.cancel(id));
}
