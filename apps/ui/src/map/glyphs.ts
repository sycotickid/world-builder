/**
 * Label fonts. MapLibre needs SDF glyph PBFs at `/glyphs/{fontstack}/{range}.pbf`
 * (see `public/glyphs/README.md`). Missing fonts degrade gracefully: text layers are
 * simply not added and the Layers panel shows a notice.
 */
export function glyphsBase(baseUrl: string = import.meta.env.BASE_URL, docBase: string = typeof document !== "undefined" ? document.baseURI : "http://localhost/"): string {
  // Absolute (MapLibre requires it), resolved against the deployed base: "/" on desktop, "./" on
  // the web build so the site works from any sub-path.
  return new URL(`${baseUrl.replace(/\/?$/, "/")}glyphs/`, docBase).href;
}

const BASE = glyphsBase();

/** MapLibre glyph template (braces kept literal, not URL-encoded). */
export const GLYPHS_URL = `${BASE}{fontstack}/{range}.pbf`;

export interface Fonts {
  regular: string;
  bold: string;
  italic: string;
}

const WANTED: Fonts = { regular: "Noto Sans Regular", bold: "Noto Sans Bold", italic: "Noto Sans Italic" };

async function exists(font: string): Promise<boolean> {
  try {
    const res = await fetch(`${BASE}${encodeURIComponent(font)}/0-255.pbf`);
    if (!res.ok) return false;
    // Vite's SPA fallback answers unknown paths with index.html. Sniff the body rather than
    // trusting the content type: the Tauri asset protocol serves `.pbf` as `text/html`.
    const bytes = new Uint8Array(await res.arrayBuffer());
    if (bytes.byteLength === 0) return false;
    // A glyph PBF starts with a protobuf tag (0x0A: field 1, length-delimited); HTML with `<`
    // (possibly after whitespace or a BOM).
    const head = new TextDecoder().decode(bytes.subarray(0, 64)).trimStart().replace(/^\uFEFF/, "");
    return bytes[0] === 0x0a || !head.startsWith("<");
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
