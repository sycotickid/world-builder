/**
 * Label fonts. MapLibre needs SDF glyph PBFs at `/glyphs/{fontstack}/{range}.pbf`
 * (see `public/glyphs/README.md`). Missing fonts degrade gracefully: text layers are
 * simply not added and the Layers panel shows a notice.
 */
export const GLYPHS_URL = `${typeof location !== "undefined" ? location.origin : ""}/glyphs/{fontstack}/{range}.pbf`;

export interface Fonts {
  regular: string;
  bold: string;
  italic: string;
}

const WANTED: Fonts = { regular: "Noto Sans Regular", bold: "Noto Sans Bold", italic: "Noto Sans Italic" };

async function exists(font: string): Promise<boolean> {
  try {
    const res = await fetch(`/glyphs/${encodeURIComponent(font)}/0-255.pbf`);
    if (!res.ok) return false;
    // Vite's SPA fallback answers unknown paths with index.html.
    const type = res.headers.get("content-type") ?? "";
    if (type.includes("html")) return false;
    return (await res.arrayBuffer()).byteLength > 0;
  } catch {
    return false;
  }
}

/** Fonts that are actually available (bold/italic fall back to regular), or null. */
export async function probeFonts(): Promise<Fonts | null> {
  const [r, b, i] = await Promise.all([exists(WANTED.regular), exists(WANTED.bold), exists(WANTED.italic)]);
  if (!r) return null;
  return { regular: WANTED.regular, bold: b ? WANTED.bold : WANTED.regular, italic: i ? WANTED.italic : WANTED.regular };
}
