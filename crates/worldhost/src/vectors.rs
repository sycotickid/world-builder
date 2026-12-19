//! GeoJSON overlays for the map (`EngineAPI.vectors`). Stage-dependent kinds return an
//! empty collection when their stage has not run.

use rayon::prelude::*;
use serde_json::{Value, json};
use worldcore::vector::{self, Polyline};
use worldcore::world::World;
use worldexport::features::{self, LineStyle};
use worldexport::geojson::{Feature, Geometry};

fn collection(features: Vec<Feature>) -> String {
    let v: Vec<Value> = features.par_iter().map(Feature::to_json).collect();
    json!({"type": "FeatureCollection", "features": v}).to_string()
}

fn lines(ls: Vec<Polyline>, props: Value) -> Vec<Feature> {
    ls.iter()
        .filter(|l| l.points.len() >= 2)
        .map(|l| Feature::from_polyline(l, props.clone()))
        .collect()
}

fn graticule(step: f64) -> Vec<Feature> {
    let mut out = Vec::new();
    let mut lon = -180.0;
    while lon <= 180.0 {
        let pts = (0..=36)
            .map(|i| [-90.0 + 5.0 * f64::from(i), lon])
            .collect();
        out.push(Feature::new(
            Geometry::LineString(pts),
            json!({"kind": "meridian", "value": lon}),
        ));
        lon += step;
    }
    let mut lat = -90.0 + step;
    while lat < 90.0 {
        let pts = (0..=72)
            .map(|i| [lat, -180.0 + 5.0 * f64::from(i)])
            .collect();
        out.push(Feature::new(
            Geometry::LineString(pts),
            json!({"kind": if lat.abs() < 1e-9 { "equator" } else { "parallel" }, "value": lat}),
        ));
        lat += step;
    }
    out
}

/// Plate boundaries: isolines of each plate's indicator field.
fn plate_boundaries(world: &World) -> Vec<Feature> {
    let Some(g) = &world.geology else {
        return Vec::new();
    };
    let max = g.plate.iter().copied().max().unwrap_or(0);
    // Plates in parallel; the per-plate lists are concatenated in plate order.
    (0..=max)
        .into_par_iter()
        .map(|p| {
            let mut out = Vec::new();
            let ind: Vec<f32> = g
                .plate
                .iter()
                .map(|&x| if x == p { 1.0 } else { 0.0 })
                .collect();
            if ind.iter().all(|&v| v == 0.0) {
                return out;
            }
            for l in vector::isolines(&world.mesh, &ind, 0.5) {
                out.extend(split_by_boundary(world, &g.boundary, &l, p));
            }
            out
        })
        .collect::<Vec<_>>()
        .concat()
}

/// Splits a boundary line into runs of one boundary type (from the nearest cell).
fn split_by_boundary(world: &World, boundary: &[u8], l: &Polyline, plate: u16) -> Vec<Feature> {
    use worldcore::tectonics::Boundary;
    let kind = |b: u8| match b {
        x if x == Boundary::Convergent as u8 || x == Boundary::Subduction as u8 => "convergent",
        x if x == Boundary::Divergent as u8 => "divergent",
        _ => "transform",
    };
    let mut pts = l.points.clone();
    if l.closed && !pts.is_empty() {
        pts.push(pts[0]);
    }
    let feature = |run: Vec<[f64; 2]>, k: &str| {
        Feature::new(
            Geometry::LineString(run),
            json!({"plate": plate, "kind": k, "type": k}),
        )
    };
    let mut out = Vec::new();
    let mut run: Vec<[f64; 2]> = Vec::new();
    let mut cur = "";
    let mut hint = None;
    for p in pts {
        let c = world
            .mesh
            .nearest(worldcore::math::from_lat_lon(p[0], p[1]), hint);
        hint = Some(c);
        let k = kind(boundary[c as usize]);
        if k != cur && !run.is_empty() {
            run.push(p);
            if run.len() >= 2 {
                out.push(feature(std::mem::take(&mut run), cur));
            }
            run.clear();
        }
        cur = k;
        run.push(p);
    }
    if run.len() >= 2 {
        out.push(feature(run, cur));
    }
    out
}

fn lake_polygons(world: &World) -> Vec<Feature> {
    let Some(h) = world
        .hydro
        .as_ref()
        .filter(|h| h.lake.len() == world.mesh.len())
    else {
        return Vec::new();
    };
    let ind: Vec<f32> = h
        .lake
        .iter()
        .map(|&l| if l != 0 { 1.0 } else { 0.0 })
        .collect();
    let rings = vector::band_polygons(&world.mesh, &ind, 0.5, f32::INFINITY);
    vector::group_rings(&rings)
        .iter()
        .map(|poly| {
            // Classify by the lake under the exterior ring's first vertex.
            let salt = poly
                .first()
                .and_then(|r| r.points.first())
                .is_some_and(|p| {
                    let c = world
                        .mesh
                        .nearest(worldcore::math::from_lat_lon(p[0], p[1]), None)
                        as usize;
                    let id = h.lake[c];
                    h.lakes.iter().any(|l| l.id == id && l.salt)
                });
            Feature::from_polygon(poly, json!({"salt": salt}))
        })
        .collect()
}

pub fn vectors(world: &World, kind: &str) -> Result<String, String> {
    vectors_named(
        world,
        kind,
        &worldcore::population::chronicle::NameOverrides::default(),
    )
}

/// [`vectors`] with chronicle renames applied (settlements, regions, peoples).
pub fn vectors_named(
    world: &World,
    kind: &str,
    names: &worldcore::population::chronicle::NameOverrides,
) -> Result<String, String> {
    let style = LineStyle::default();
    let (name, arg) = kind
        .split_once(':')
        .map_or((kind, None), |(a, b)| (a, Some(b)));
    let f = match name {
        "graticule" => graticule(arg.and_then(|a| a.parse().ok()).unwrap_or(30.0)),
        "coastline" => lines(
            features::coastlines(world, &style),
            json!({"kind": "coastline"}),
        ),
        "contours" => {
            let step = arg
                .and_then(|a| a.parse::<f32>().ok())
                .unwrap_or(500.0)
                .max(10.0);
            features::contours(world, step, false, &style)
                .into_iter()
                .flat_map(|(level, ls)| lines(ls, json!({"elevation": level, "index": (level / step).round() as i64 % 5 == 0})))
                .collect()
        }
        "rivers" => worldcore::hydro::river_polylines(
            world,
            world.config.hydrology.river_threshold_m3s as f32,
        )
        .into_iter()
        .map(|r| {
            Feature::new(
                Geometry::LineString(r.points),
                json!({"order": r.order, "discharge": r.discharge}),
            )
        })
        .collect(),
        "lakes" => lake_polygons(world),
        "plates" => plate_boundaries(world),
        // Filled by later stages; empty until present.
        "jets" | "settlements" | "routes" | "regions" | "migrations" | "labels"
        | "era-settlements" | "era-routes" => {
            return crate::stagevec::vectors_named(world, name, arg, names)
                .map(|v| v.unwrap_or_else(|| collection(Vec::new())));
        }
        other => return Err(format!("unknown vector kind `{other}`")),
    };
    Ok(collection(f))
}
