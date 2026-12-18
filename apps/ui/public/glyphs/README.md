# Label glyphs

MapLibre renders text from SDF glyph PBFs loaded from `/glyphs/{fontstack}/{range}.pbf`.

Shipped stacks: `Noto Sans Regular`, `Noto Sans Bold`, `Noto Sans Italic` (prebuilt by
[openmaptiles/fonts](https://github.com/openmaptiles/fonts) v2.0). Only the Latin, Greek,
Cyrillic, Latin Extended Additional and General Punctuation ranges are included
(`0-1279`, `7680-8447`); generated names use these scripts. Copy further ranges from the same
release if needed.

Noto Sans is licensed under the SIL Open Font License 1.1 (see `OFL.txt`).
