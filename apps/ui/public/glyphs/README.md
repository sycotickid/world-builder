# Label glyphs (to be populated)

MapLibre renders text from SDF glyph PBFs. The UI loads them from

    /glyphs/{fontstack}/{range}.pbf

and expects these single-font stacks (one folder each, 256 ranges `0-255.pbf` … `65280-65535.pbf`):

| Folder              | Used for                                   |
|---------------------|--------------------------------------------|
| `Noto Sans Regular` | settlements, ranges, annotations (required) |
| `Noto Sans Bold`    | continent labels (falls back to Regular)    |
| `Noto Sans Italic`  | oceans, seas, rivers, lakes (falls back to Regular) |

Noto Sans is licensed under the SIL Open Font License 1.1; ship `OFL.txt` alongside the PBFs.

Generate them with e.g. [`build_pbf_glyphs`](https://github.com/stadiamaps/build_pbf_glyphs) or
`fontnik`, or copy the prebuilt `Noto Sans *` stacks from
[openmaptiles/fonts](https://github.com/openmaptiles/fonts) (OFL).

If the folder is empty the app still works: `src/map/glyphs.ts` probes `0-255.pbf` at startup and
skips all text layers (auto labels, settlement names, text annotations), and the Layers panel shows
a notice.
