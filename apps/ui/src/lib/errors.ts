export function errorText(e: unknown): string {
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

export function isCancelled(e: unknown): boolean {
  return /cancel/i.test(errorText(e));
}
