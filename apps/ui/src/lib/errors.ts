export function errorText(e: unknown): string {
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

/**
 * True for the engine's user-cancel error only: worldcore's `Cancelled` displays as exactly
 * "cancelled" (the mock engine throws the same), possibly behind an "Error:" prefix.
 */
export function isCancelled(e: unknown): boolean {
  return /^(?:error:\s*)?cancell?ed\.?$/i.test(errorText(e).trim());
}
