# Moisture budget prototype (experiment, not for merge)

A conservative vapor budget on the 220 km climate mesh, run outside the engine on inputs that
`prototype_dump.patch` and `aridity_preview.rs.txt` write out. `wv.py` holds the mesh, the saturated column and the
transport operator, `model.py` the budget, `final.json` the constants. The other scripts read observations
(ITU-R P.836 water vapor, P.837 rain), fit and score. Paths were replaced by `/path/to/scratch`.

`prototype_errors.png` shows the errors against observed rain and water, `prototype_biome.png` the biomes of Earth
and terraforge with the rain of master, candidate A, the prototype and, for Earth, the observations.
