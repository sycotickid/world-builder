/** File-name-safe version of a title (word characters and dashes; everything else becomes `_`). */
export function safeFileName(name: string): string {
  return name.replace(/[^\w-]+/g, "_");
}
