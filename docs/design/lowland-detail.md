# Lowland detail: valleys, hillslopes and floodplains on low-relief land (62.5 m)

Status: part 1 of the lowland work (fluvial lowland: hills, river valleys, gently rolling land),
inside high-detail areas only (`docs/design/region-detail.md`).
Code: `crates/worldcore/src/detail/lowland.rs`, measurement `crates/worldcore/src/detail/stats.rs`
and `cargo run -p terraforge-worldcore --release --example lowland_stats -- <out> [seeds] [draft|standard] [box_km] [kinds]`;
the statistical checks are `crates/worldcore/tests/lowland.rs`.

## Problem

The owner asked for "a high detail terrain for just that area" for any area they zoom into, so
exports of a small area are not low resolution. #26 gave high-detail areas a 62.5 m level, but
only rugged land gains from it: detail erosion is gated to land with coarse relief above
350 m (full at 650 m) and elevation above 50 m (full at 250 m). On the Draft `terraforge` world
65 % of land (by area, cell centres) has zero weight. There a 62.5 m export shows the plain
sampler: the coarse surface interpolated, plus fBm noise whose finest octave is about 2.5 km.
Below 2 km it is featureless: 1 km relief 2–6 m, 100 % of slopes under 8 %, no valley under the
drawn rivers (the river sits ~2 m above the lowest point within 500 m).

## What goes wrong if the gate is simply opened

`lowland_stats` takes one site of each kind on a world (plain, hills, coast, river valley,
desert; 24 km boxes at 62.5 m, the product cascade) and measures three surfaces: the plain
sampler, the cascade with the gate opened on all land (land kept ≥ 1 m), and what is rendered
today. Draft `terraforge` (Standard `alpha` and `terraforge` in the PR):

| site (coarse relief) | surface | 1 km relief | 9.6 km relief | slopes < 8 % | p50 / p90 slope | flats < 0.1 % | HI | 5 km mean shift (rms / max) |
|---|---|---|---|---|---|---|---|---|
| plain (71 m) | plain | 3.1 m | 34 m | 100 % | 0.003 / 0.005 | 9 % | 0.49 | — |
| | gate opened | 1.1 m | 61 m | 95 % | 0.001 / 0.046 | 52 % | 0.11 | 35 / 52 m |
| hills (189 m) | plain | 5.7 m | 40 m | 100 % | 0.005 / 0.008 | 3 % | 0.53 | — |
| | gate opened | 29 m | 187 m | 86 % | 0.016 / 0.109 | 7 % | 0.22 | 34 / 60 m |
| coast (304 m) | plain | 3.9 m | 35 m | 100 % | 0.003 / 0.006 | 5 % | 0.44 | — |
| | gate opened | 28 m | 148 m | 86 % | 0.011 / 0.109 | 26 % | 0.23 | 41 / 80 m |
| river valley (57 m, Q 4 000 m³/s) | plain | 2.4 m | 20 m | 100 % | 0.002 / 0.003 | 12 % | 0.51 | — |
| | gate opened | 8.8 m | 71 m | 95 % | 0.003 / 0.047 | 38 % | 0.17 | 41 / 64 m |
| desert (201 m, 25 mm/yr) | plain | 5.7 m | 51 m | 100 % | 0.005 / 0.008 | 2 % | 0.56 | — |
| | gate opened | 31 m | 237 m | 85 % | 0.012 / 0.123 | 17 % | 0.29 | 29 / 73 m |

On Standard `alpha` and `terraforge` (10 sites) the same holds: 73–75 % of land has zero gate
weight, opening the gate moves 5 km means by 7–81 m rms (max 12–165 m), 9.6 km relief rises
from 16–93 m to 38–419 m, HI falls to 0.22–0.38, 17.5 % of the Standard coast's land is
clamped at 1 m, and drawn rivers have their valley at 0–32 % of their length.

At the coast 20 % of land sits on the 1 m floor (the eroded surface goes below sea level);
drawn rivers have their valley (a cell carrying ≥ 25 % of the river's area within 250 m) at
0–17 % of their length. The problems, all measured:

1. **Large-scale elevations move.** 5 km block means move by 30–40 m rms, as much as the
   whole local relief of a plain. The cascade's mean constraint is set at the coarse scale (its
   level-0/1 errors are 20–90 m, `detail-erosion.md`), fine for mountains, not for plains.
2. **Terraces and scarps.** 26–52 % of land becomes flat (slope < 0.1 %) while the p90 slope
   jumps to 5–12 %: the slope distribution is bimodal (p90 / p50 of 7–46). Wide flats come from
   the trunk floodplain cap and from stream power integrating near-zero slopes at low uplift;
   the relief constraint then puts the remaining relief into steps at rock-threshold slopes
   (S_max 0.45–0.85, a rock-strength limit that soil-mantled lowland slopes never reach).
3. **Hypsometry inverted.** HI of 9.6 km windows falls to 0.11–0.29 (flat floors with isolated
   high blocks); plains and mature landscapes on Earth are near 0.4–0.6.
4. **Relief too high in hills and deserts.** 9.6 km relief 150–240 m in terrain whose coarse
   surface is a plain or low hills; Hammond plains have under 90 m.
5. **Coast.** The eroded surface drops below sea level near the coast (20 % of land clamped).
6. **Rivers not in valleys.** Drawn rivers are the coarse polylines; the solved network does
   not follow them below the trunk threshold.
7. **No climate.** The desert gets the same fluvial relief as humid land.

So the cascade cannot be "switched on" for lowlands; it needs different processes and a
different constraint. The plain sampler, on the other hand, holds the large scale well (its
10 km relief is in the Hammond plains range) and lacks only the sub-2 km structure.

## Earth targets

Sources were found through web search; publisher sites (USGS, Copernicus) could not be opened
from this environment, so **none was read in full**. Values marked (S) come from search
summaries of the source, (M) from memory of the literature; they are checked against several
sources where possible and the pass bounds are deliberately wide.

| # | statistic | Earth | source |
|---|---|---|---|
| T1 | Local relief in a 9.6 km window: plains | < 91 m (flat 0–15, smooth 15–30, irregular 30–90 m); hills 90–300 m | Hammond 1964 relief classes 0–100 / 100–300 ft (S); MoRAP flat / smooth / irregular plains (S); Karagulle et al. 2017 global Hammond regions at 250 m (S) |
| T2 | Gently sloping (< 8 %) share: plains | > 80 % (class A) or 50–80 % (B) | Hammond 1964 slope classes (S) |
| T3 | Relief scaling from 1 km to 10 km | σ(L) ∝ L^H, H ≈ 0.5–0.9 below ~10 km, so R(1 km) / R(9.6 km) ≈ 0.13–0.32 | Gagnon, Lovejoy & Schertzer 2006 (M); the cascade's own `relief_scale` uses 0.65 (M) |
| T4 | Hypsometric integral, mature / old landscapes | 0.35–0.6 | Strahler 1952 (M) |
| T5 | Slope distribution | unimodal, right-skewed (log-normal or gamma-like): p90 / p50 ≈ 2–6 | Evans 1972; Speight 1971 (M) |
| T6 | Drainage density of mapped channels | global mean ≈ 0.70 km⁻¹, small watersheds 0.5–1.6 km⁻¹; glaciated Central Lowlands median ≈ 1.5 km⁻¹ | Schneider et al. 2017, HESS (S); 2025 NHD study of the Central Lowlands (S) |
| T7 | Drainage density and climate | highest in semi-arid climates, lower in humid (vegetation) and hyper-arid ones | Melton 1957; Abrahams 1984 review (M) |
| T8 | Floodplain share of land | 6.6 % of all land (9.9 × 10⁶ km², 90 m) | SHIFT, ESSD 16, 3873, 2024 (S) |
| T9 | Flood-prone width | width at twice the maximum bankfull depth | Rosgen 1994 (M) |
| T10 | Bankfull geometry | W = 7.2 Q^0.5 (m); depth 0.27 Q^0.39 (m) | Moody & Troutman 2002 (M), as used by the trunks |
| T11 | Valley-floor width vs drainage area | W ∝ A^d, d ≈ 0.3–0.4 | Appalachian Plateau d ≈ 0.3 ± 0.06 (S); Brocard & van der Beek, western Alps 0.3–0.4 (S) |
| T12 | Hillslope shape, soil-mantled | convex hilltops from creep (parabolic under uniform lowering) | Gilbert 1909; Roering et al. 2007 (M) |

## Process set of part 1

Low-relief land is shaped mostly by rivers and soil creep: a branching valley network with
convex soil-mantled hillslopes between the valleys, and flat floodplains along the larger
rivers. The owner asked for hills, river valleys and gently rolling land first ("some detail
with hills, rivers, and other less rugged but not completely flat terrain"); oceans need none
and truly flat land gets none. Deserts (aeolian dunes), glacial plains (moraines, drumlins,
kettles) and coastal features (beach ridges, deltas) are other processes, queued below. Part 1
builds the fluvial lowland from fields the world already has (the plain surface, coarse
relief, runoff, drawn rivers, lakes and the sea), one 62.5 m patch at a time:

1. **Valley network.** Routing on the plain surface, seeded by a perturbation that stands for
   the irregular initial surface channels start on (its amplitude is never added to heights),
   with the world's drawn rivers (coarse lines and the trunks' meandering planforms) laid down
   first as fixed channel paths, so every drawn river is in a valley. Each cell drains to a
   lower neighbour picked with probability ∝ slope² by a hash of its global position.
   Hollows of the routing surface up to one valley relief deep are filled so flow crosses
   them; deeper basins of the plain surface drain internally. Drainage area is counted over
   3 km of flow distance upstream (drawn rivers carry their own drainage area). These three
   choices keep the network the same in every patch that holds a place's surroundings.
   Channel heads at the drainage area that gives the climate's drainage density (T6, T7):
   0.6 km⁻¹ in wet climates, 1.2 km⁻¹ near 80 mm/yr of runoff, lower again when hyper-arid.
2. **Valley relief.** Valleys bring the 1 km relief to what Earth's relief scaling gives the
   plain surface's own relief: 0.36 × its relief in a 4.8 km window ((1/4.8)^0.65, T3), less
   (in quadrature) the 1 km relief the plain surface already has; clamped to 2–15 m. Valleys
   are deeper along larger channels (0.4 + 0.5 ln(A / A_head) times the relief, at most 1.9
   times), capped at 80 % of the local height so land stays land. Truly flat land (coarse
   relief under 20 m, full relief from 80 m) gets none.
3. **Channel floors.** A channel's floor is 0.6 valley depths below the plain surface. A
   river keeps its course, cuts through rises of the plain surface and fills its dips over a
   1.5 km reach (the scale of knickpoints and pools), so it runs downhill at that scale;
   longer swells of the plain surface stay as gentle reversals (bounding the reach keeps
   patches independent). Drawn rivers are graded first; tributaries are graded to the valley
   floor they join.
4. **Floodplains.** Along drawn rivers, a flat floor of the flood-prone width (T9, from T10),
   at the river's level with a 5 × 10⁻⁴ lateral slope, where that floor is within a valley
   depth of the land. Where the river has cut deeper (through a rise) the valley is narrow,
   with hillslope sides: an incised reach.
5. **Hillslopes.** Height above the nearest channel or floodplain follows the parabolic creep
   profile up to the divide (T12), scaled to the valley depth.
6. **Constraint and drainage.** The added relief is made zero-mean at 1.5 km (Gaussian σ)
   against the plain surface on land outside floodplains, so everything above a few km
   (elevations, 10 km relief, coastlines) is the plain surface's. One pass of soil-creep
   diffusion rounds one-cell notches; creep is a quarter as fast in dry land (runoff under
   20 mm/yr, rising to the full rate at 100 mm/yr: thin soil, sparse vegetation). Closed depressions up to 2 m deep fill to drain; deeper
   ones are closed basins of the coarse surface (playas, potholes) and keep their floor.
7. **Guards.** Sea and lakes keep the plain surface (lake shores fade in), and so does the
   patch rim; land stays at least min(plain, 0.5 m).

Model constants are `LowlandModel::default()` in `crates/worldcore/src/detail/lowland.rs`.

## Where it applies, and what stays unchanged

- **High-detail areas only**, at the 62.5 m level: rendered heights are
  `lowland + gate · (eroded − lowland)`, so rugged land is as in #26 and low land gets the
  lowland surface. At the area's edge the lowland field cross-fades to the plain sampler over
  the level's blend band, like the region levels do.
- **Ordinary deep zoom is unchanged.** At 250 m the plain sampler is a fair picture of low
  land (the missing structure is below 2 km, under 8 px at z ≥ 9), solving lowland patches for
  every map tile would cost the tile budget, and it keeps the promise that nothing changes
  without a high-detail area. Worlds, goldens and exports without an area are unchanged.
- **Honest reports.** The plan and the export report count lowland detail separately from
  detail erosion: "Lowland detail (valleys, floodplains) over N %".

## Pass bounds (checked on several seeds, Draft and Standard)

For each site kind (plain, hills, coast, river valley, desert), on land in the box, the
lowland surface must give:

| # | check | bound |
|---|---|---|
| B1 | 5 km block mean shift against the plain sampler | rms ≤ 3 m, max ≤ 8 m |
| B2 | 9.6 km relief against the plain sampler | within max(10 m, 25 %) |
| B3 | R(1 km) / R(9.6 km) outside floodplains (T3) | 0.12–0.45 |
| B4 | slopes < 8 % (T2): plains / other kinds | ≥ 80 % / ≥ 50 % |
| B5 | p90 / p50 slope outside floodplains (T5) | 1.8–8 |
| B6 | flats (< 0.1 %) outside floodplains | ≤ 25 % |
| B7 | HI of 9.6 km windows (T4) | 0.35–0.65 |
| B8 | drainage density of the valley network (channel cells) (T6) | 0.4–1.8 km⁻¹ |
| B9 | drawn rivers with their valley within 250 m | ≥ 90 % of river length on land |
| B10 | sea pixels / lake pixels changed; land below 0.5 m | 0 / 0 / ≤ 1 % |
| B11 | patch overlap disagreement (rms between two neighbouring patches where both carry blend weight) | ≤ 25 % of the 1 km relief |

How they are measured, with the reasons: floodplains are flat depositional floors, not
hillslopes, so B3, B5 and B6 are taken outside them (a site along a big river would otherwise
fail for being a river valley). The bounds on the shape of the relief (B3, B5–B8) apply where
the mean lowland weight over the box is at least 0.5; below that the box is mostly near-flat
land that keeps the plain surface by design. The bounds against harm (B1, B2, B4, B9, B10)
apply everywhere.

## Measured results

20 sites: Draft `terraforge`, Draft `alpha`, Standard `alpha` and Draft `meridian`, one of
each kind, 24 km boxes at 62.5 m (`lowland_stats`); the test `lowland_meets_the_earth_targets`
checks every bound on Draft `terraforge`, Draft `alpha` and Standard `alpha`. All bounds pass
on all sites.

| bound | measured range over the 20 sites |
|---|---|
| B1 5 km mean shift | rms 0.0–0.3 m, max 0.0–0.9 m |
| B2 9.6 km relief, lowland against plain | −0.6 to +9.8 m (−3 % to +34 %, all within 10 m or 25 %) |
| B3 R(1 km) / R(9.6 km) | 0.12–0.25 |
| B4 slopes < 8 % | 99.3–100 % |
| B5 p90 / p50 slope | 1.86–2.95 where it applies (plain surface: 1.6–1.9) |
| B6 flats | 0.2–10 % |
| B7 HI | 0.44–0.57 |
| B8 drainage density | 0.46–1.63 km⁻¹ |
| B9 drawn rivers in valleys | 100 % at every site with rivers (13 of 20); the river is 0.4–3.5 m above the lowest land within 500 m (plain surface: 2–8 m, with no valley) |
| B10 water, land below 0.5 m | unchanged, 0 pixels |
| B11 patch overlap | heights within 25 % of the 1 km relief and 86–100 % of channel cells shared (test `overlapping_patches_agree`) |

1 km relief goes from 2.1–13.8 m on the plain surface to 2.5–19.1 m. Floodplains cover 0–42 %
of land in the boxes: 30–42 % at the four sites on large rivers (2 000–4 300 m³/s, broad
alluvial valleys), under 15 % elsewhere (T8: 6.6 % of all land). Typical result on a plain:
the 1 km relief roughly doubles, the p90 slope doubles to triples, drawn rivers run in valleys
with floodplain strips and bluffs, and small valleys branch off them.

**Share of land that gains detail.** At cell centres (the share of land by area whose lowland
weight is full / ramping / zero because flat; the rest is rugged land with detail erosion):

| world | detail erosion | lowland full | lowland ramping | flat, none |
|---|---|---|---|---|
| Draft `terraforge` | 34.8 % | 52.8 % | 12.2 % | 0.3 % |
| Standard `alpha` | 25.0 % | 43.4 % | 27.6 % | 4.0 % |
| Draft `meridian` | 34.7 % | 50.0 % | 14.7 % | 0.6 % |
| Draft `alpha` | 30.0 % | 54.7 % | 14.8 % | 0.4 % |

So inside a high-detail area 96–99.7 % of land now gains 62.5 m relief, against 25–35 %
before. Ocean and lakes keep the plain surface, by design.

**Cost.** One lowland patch (320 × 320 cells at 62.5 m plus a 96-cell margin, 32 km across)
takes 0.5–1.6 s on one desktop thread here (`LOWLAND_PATCH_SECONDS` = 0.8 s is the plan's
estimate). A 100 km × 100 km area of low land is 40–49 patches: 10–39 s on 4 threads of this
shared machine, about 35 s on one thread, so about 1.5–2 minutes in the browser's single
worker (wasm is about 2.8 times slower). Detail erosion is now solved only where its gate is
open, so an area of low land solves no eroded patches. Lowland patches are stored like region
patches (9 bytes a cell, 2.4 MB a patch), so a 100 km area of low land holds about 105 MB,
inside the web cap of 192 MB; a 100 km web area that needs both many eroded and many lowland
patches can go over the cap and is refused up front with the existing message (the desktop
cap is 640 MB).

## Queue (later parts), by the share of low land each would improve

Shares of land measured on Draft `terraforge`, Draft and Standard `alpha` and Draft `meridian`.

1. Coastal plains: beach ridges, barrier islands, deltas and estuaries within ~20 km of the
   sea (3.9–6.6 % of land, from the mesh coastline length × 20 km). The owner put coasts after hills and rivers.
2. Aeolian landforms (dunes, sand sheets, desert pavement) where runoff is under 40 mm/yr:
   21.7–24.4 % of land. These areas get fluvial valleys today (dry valleys and wadis are
   real, but dunes are missing).
3. Glacial and periglacial plains (moraines, drumlins, kettle lakes) where the world had ice:
   not measured (needs the recent epoch's ice extent).
4. Meanders, oxbows and levees on small rivers (the trunks already meander), alluvial fans at
   mountain fronts, karst: not measured.
