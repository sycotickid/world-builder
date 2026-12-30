# True crust positions through resampling

Engine 0.16.26-pos2, SPEC v0.4.40. Continents changed shape while they drifted without touching another
one. Two causes were found: mantle swells that came and went too strongly (R9, released in 0.16.25) and
copying errors, which this change reduces.

## 1. The fault
Crust lives in a reference that is turned with its plate and looked up by the nearest cell. About eight
times per 50 Myr (every 10 Myr and after plate events) the current cells became the new reference, and
every parcel of crust was taken to lie at the center of its cell. That moved it by up to half a cell each
time, in a direction that varies from cell to cell. About 6.5 % of the continental cells then showed a
copy of a neighbor, and as many parcels were lost. After 50 Myr 63 % of the parcels of a continent were left.

## 2. The change
- `CrustRef::position` holds where each parcel really lay at the resample (`f32`, about half a meter).
- Inside a plate a cell shows the nearest parcel of any plate, if it belongs to the plate. The search covers
  the nearest cell and its neighbors.
- Beside a plate boundary a cell belongs to a plate that has a parcel in it. So the edge of a plate moves with
  its crust at any speed. If two plates have one there, the usual rules decide which stays on top.
- When two cells show one parcel, another parcel nearby is shown by none. `show_hidden_parcels` passes
  parcels on along the shortest chain of cells from the hidden parcel to the copy, first only among crust of
  the same kind, which keeps coasts in place. Where plates converge and there is no copy, the chain ends in
  a cell of the plate below, and the front advances.
- A copy beside a boundary that no hidden parcel needs marks a gap where plates move apart: new floor.
- New floor starts with the mean offset of its neighbors on the same plate, copies start at cell centers, and so
  do parcels more than 1.5 cell spacings from their cell.
- Smoothing plate outlines no longer hands the tip of a continent to a plate that has only ocean floor there, and
  the regulation of continental area leaves alone coastal cells whose parcel lies in another cell.

**The first version (pos1) had a fault.** Parcels beside a boundary started again at cell centers at every
resample. A front that moves less than half a cell in 10 Myr therefore stood still, while the inside of
the plate ran into it or away from it. After 400 Myr at 0.3–0.7 cm/yr a continent kept 0.57–0.11 of its area at
a leading edge and grew to 1.42–1.70 at a trailing one. The rule is gone.

## 3. Results
Criteria were written before the runs. The measurements of pos1 no longer apply and were replaced. A first set
of 7 worlds on 0.16.26 (fennel) showed too much crust created by regulation and led to the rule for unused
copies, so the final runs use other seeds (teasel). Base: engine 0.16.26. ± is one standard error over seeds,
in the pairs over continents.

**A continent beside a boundary** (two plates, 2 Myr steps; share of its area left after 400 Myr):

| cm/yr | 0.3 | 0.4 | 0.5 | 0.7 | 1 | 2 | 5 |
|---|---|---|---|---|---|---|---|
| leading edge, before | 1.000 | 1.000 | 1.000 | 0.988 | 1.028 | 0.940 | 0.929 |
| leading edge, after | 1.020 | 1.018 | 1.018 | 1.014 | 1.006 | 1.003 | 0.981 |
| trailing edge, before | 1.000 | 1.000 | 1.000 | 1.022 | 1.084 | 1.034 | 1.079 |
| trailing edge, after | 1.001 | 0.999 | 1.003 | 0.999 | 1.003 | 0.998 | 1.027 |

Up to 0.5 cm/yr the old value is exact only because the plates did not move there: a turn of less than half a
cell in 10 Myr was rounded away. The new floor at such a ridge was 0 of what opened, and is now 1.00 (pole
90° from the ridge) to 1.18 (pole at 30° from it) at 0.4 cm/yr, 0.99–1.08 at 1 cm/yr and 0.94–0.95 at 5 cm/yr.

**The same start, 50 Myr** (Draft, 200–900 Myr, 8 seeds, 32 isolated continents from each kind of state):

| Overlap with the rigidly moved outline | start made by the old scheme | start made by the new scheme |
|---|---|---|
| copying alone | 0.784 → 0.884 (+0.100 ± 0.013) | 0.834 → 0.905 (+0.071 ± 0.007) |
| actual land | 0.681 → 0.700 (+0.018 ± 0.006) | 0.752 → 0.768 (+0.016 ± 0.005) |
| parcels left | 0.60 → 0.94 | 0.60 → 0.93 |
| continental cells showing a copy at a resample | 6.5 → 0.2 % | 6.5 → 0.2 % |

With seeds instead of continents as the sample, the errors of the actual land are 0.006 and 0.008.

**Whole histories** (created and drowned: continental crust added and removed by the regulation of its area, in
km·sr; mean over seeds, 200 Myr to the end):

| | seeds, end | created | drowned | net change by advection | volume of continental crust | land (points of the sphere) |
|---|---|---|---|---|---|---|
| default | 8, 1,000 Myr | 59.6 → 60.0 | 34.0 → 29.9 | −51 → −54 (−2 ± 9) | +0.5 ± 0.4 % | +0.4 ± 0.2 |
| 0.5 Myr steps | 4, 600 | 35.0 → 43.3 | 26.3 → 29.6 | −19 → −27 (−8 ± 7) | +0.8 ± 0.4 % | +0.6 ± 0.6 |
| 10 Myr steps | 4, 1,000 | 43.6 → 56.3 | 21.2 → 17.9 | −51 → −66 (−15 ± 15) | −2.2 ± 0.7 % | −1.3 ± 0.4 |
| mantle heat 0.3 | 6, 800 | 22.2 → 28.4 | 8.8 → 11.2 | −0.9 → −9.0 (−8.1 ± 2.6) | −1.2 ± 1.0 % | −1.1 ± 1.0 |
| radius 2 | 4, 600 | 27.1 → 30.1 | 55.5 → 45.6 | −50 → −69 (−18.3 ± 1.6) | +0.5 ± 0.6 % | +0.5 ± 0.3 |

Limits set beforehand and missed: at 10 Myr steps 29 % more crust is created (limit 25 %) and the volume falls by
2.2 % (limit 2 % or two standard errors); at mantle heat 0.3 and at radius 2 advection loses more crust than
before, by more than two standard errors. At mantle heat 0.3 many plates are so slow that they used to stand
still. That may explain the difference there; it was not tested. Regulation makes up for the loss: the area of
the continents changes by at most 0.1 points of the sphere, except at 10 Myr steps (−0.4 ± 0.2).

**Side effects on default worlds** (8 seeds):
- Single cells of sea enclosed by land rise from 3.5 to 7.6 per Draft state; counting those with one sea neighbor,
  from 51 to 84.
- Volcanic arcs cover 0.56 instead of 0.73 % of the sphere (−0.17 ± 0.04 points). In a separate look at four
  worlds, 6–7 % of the old arc cells were copies of another one (0.1 % now), and fewer new ones formed.
- History takes about 37 % more processor time (2 seeds, 600 Myr, three runs each).
- Plate count, highest thickness and mountain belts do not change measurably.

## 4. What remains
Copying alone still takes about 10 % of the overlap in 50 Myr, and the actual land loses 23–30 %. The rest is sea level,
erosion, sediment and the thinning and growth of margins.
