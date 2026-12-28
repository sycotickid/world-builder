# Handoff: lakes cover the level way to their outlet (`feature/lake-level-sills`)

## Status

PR against `master` c90018f, engine 0.16.22, SPEC v0.4.34 (§6.8b).

- **Fault.** `validate_hydro` failed with "lake … sends … to …, but … flow to …" on warm worlds without
  an ocean. In a closed basin, the way from a full lake to its outlet was exactly level with the lake
  for one or two cells before the outlet. These cells stayed dry, since a lake covers only lower ground.
- **Where level ground comes from.** On master, seed hd2: `cut_dams` lowers a dam to the water below it.
  The three worlds that fail with R25 were not traced to a process.
- **Why the check was right.** The path is possible, but the water was not. Rivers end on the level
  cells, and the loss of the lake was taken off only at the last one. With R25, juniper carried
  12,616 m³/s on one level cell and 11,634 m³/s on the next. A wider check would have hidden that.
- **Fix.** `hydro::reroute_over_sills`, the last routing of the landforms stage, lowers these cells by
  1 cm and routes again until none is left. The lake covers them, takes in their rivers and evaporates
  from them. Generated worlds needed one round; a constructed one needs two. The loop has no limit: it
  lowers only dry cells, never below a lake bed, and can be canceled. `validate_hydro` is unchanged.
  Level cells between two parts of a lake are left alone.

## Measured (Draft, worlds that fail `validate_hydro`)

| Worlds | master | master, fixed | R25 (21064fc) | R25, fixed |
|---|---|---|---|---|
| no ocean, 1600 W/m², 60 Myr (31) | 1 | 0 | 3 | 0 |
| no ocean, 2600 W/m², no lake evaporation, 60 Myr (11) | 0 | 0 | 0 | 0 |
| default ocean, 1550 W/m², 60 Myr (20) | 0 | 0 | 0 | 0 |
| default settings, 400 Myr (12) | 0 | 0 | 0 | 0 |

The other 73 worlds on master and 71 with R25 have the same elevation, rivers and lakes, bit for bit.
In the four that failed, the lake grows by one or two cells and the river below loses what evaporates
there (19 to 1,773 m³/s), down to the closed lake where it ends.

## Left to do

- **Longer level ground between two parts of one lake.** With two or more such cells in a row,
  `validate_hydro` still fails, because `joins_lake_parts` (`landforms/edit.rs`) accepts only one. The
  review saw it only on artificially leveled ground (38 of 56 surfaces); the water balance closes there.
  Suggested: let the check follow the whole level stretch.
- Only the last routing wears level ground. The hydrology stage before it had no such lake in the 148
  runs with the fix.
- quince at 1550 W/m² after 60 Myr, noted earlier with five level cells at -50 m, passes on engine
  0.16.21 before and after the fix, at the default ocean, so that case was not seen again.
