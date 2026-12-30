# True crust positions through resampling

Engine 0.16.25-pos1, SPEC v0.4.40. Continents changed shape while they drifted without touching another
one. Two causes were found: mantle swells that came and went too strongly (R9, released in 0.16.25) and
copying errors, which this change removes inside plates.

## 1. The fault
Crust lives in a reference that is turned with its plate and looked up by the nearest cell. About eight
times per 50 Myr (every 10 Myr and after plate events) the current cells became the new reference, and
every parcel of crust was taken to lie at the center of its cell. That moved it by up to half a cell each
time, in a direction that varies from cell to cell. About 6.5 % of the continental cells then showed a
copy of a neighbor, and as many parcels were lost. After 50 Myr 63 % of the parcels of a continent were left.

## 2. The change
- `CrustRef::position` holds where each parcel really lay at the resample (`f32`, about half a meter).
- A cell shows the nearest parcel among its nearest cell and that cell's neighbors.
- When two cells show one parcel, another parcel nearby is shown by none. `show_hidden_parcels` passes
  parcels on along the shortest chain of cells from the hidden parcel to the copy. Without it, 17 % of
  the parcels of a rigid plate were lost at a resample, more than before the change.
- Parcels beside a plate boundary start again at cell centers, so that neighboring plates tile cleanly.
  Without this rule advection destroyed about 1.3 to 1.7 times as much continental crust (net) as before.
- So do parcels more than 1.5 cell spacings from their cell.

## 3. Results
Criteria were written before the runs. Two pilots (32 seeds) shaped the design; the figures come from 16
other seeds. After the pilots, and before the new seeds, the test for total land overlap was changed from
whole histories to pairs that start from the same state, because whole histories isolate different
continents and scatter too much. Both are given. ± is one standard error over seeds.

| Draft, 200–900 Myr, 50 Myr windows | before | after | change |
|---|---|---|---|
| Rigid test, 8 resamples at 2, 5, 9 cm/yr | 0.91–0.94 | 0.98 | |
| **Same start, 60 continents:** overlap, copying alone | 0.861 | 0.925 | +0.064 ± 0.006 |
| – overlap of the actual land | 0.803 | 0.813 | +0.010 ± 0.003 |
| – plate count | 21.23 | 21.23 | 0.00 ± 0.05 |
| **Whole histories:** overlap, copying alone | 0.861 | 0.899 | +0.039 ± 0.010 |
| – overlap of the actual land | 0.807 | 0.801 | −0.006 ± 0.015 |
| – parcels left after 50 Myr | 0.63 | 0.90 | +0.27 ± 0.01 |
| – continental cells showing a copy | 6.5 % | 1.1 % | −5.3 ± 0.1 points |
| – net crust lost by advection (of the sphere, 50 Myr) | 0.85 % | 0.83 % | −0.02 ± 0.09 points |
| – continental crust (of the sphere) | 34.90 % | 35.04 % | +0.14 ± 0.02 points |
| – land (of the sphere) | 27.4 % | 27.5 % | +0.1 ± 0.3 points |
| – land under 100 m (of the land) | 10.2 % | 10.7 % | +0.6 ± 0.3 points |

The pairs were run with positions in `f64`, the whole histories with the released `f32`.

**Side effect: more single-cell shallows.** Single cells of sea inside land rise from 45 to 64 per Draft state
(8 seeds, 200–900 Myr; per 1,000 land cells +1.8 ± 0.3), single-cell islands from 123 to 147. Not planned
for in the criteria; found on the images. Nearly all these shallows are less than 100 m deep and lie on
continental crust, at any distance from plate boundaries. They do not come from parcels changing places: on a
rigid plate that error is smaller than in the old scheme and hardly grows between 8 and 16 resamples.
Copying used to wipe out such low spots in coastal plains.

**Steps of 5 and 10 Myr** (6 seeds, 11 and 10 continents, same start): copying alone +0.059 ± 0.013 and
+0.053 ± 0.010; actual land +0.003 ± 0.007 and −0.006 ± 0.006, so no gain can be shown there.

**Cost:** 600 Myr of history takes about 8 % more processor time; memory with 25 checkpoints rises from
269 to 282 MB.

## 4. What remains
Copying alone now takes 7 to 10 % of the overlap in 50 Myr, and the actual land 19 to 20 %. The rest is
sea level, erosion, sediment and the thinning and growth of margins. Gains from copying do not add up with
those, probably because coastal cells that copying used to move are often moved by these processes too.
Beside plate boundaries motion is still rounded.
