//! Vector kinds and helpers backed by the climate and population stages.

use serde_json::{Value, json};
use worldcore::world::World;

fn fc(features: Vec<Value>) -> String {
    json!({"type": "FeatureCollection", "features": features}).to_string()
}

fn point(lat: f64, lon: f64, props: Value) -> Value {
    json!({"type": "Feature", "geometry": {"type": "Point", "coordinates": [lon, lat]}, "properties": props})
}

/// Splits a [lat, lon] path at antimeridian jumps into GeoJSON line parts.
fn line_parts(path: impl Iterator<Item = [f64; 2]>) -> Vec<Vec<[f64; 2]>> {
    let mut parts: Vec<Vec<[f64; 2]>> = vec![Vec::new()];
    let mut prev: Option<f64> = None;
    for [lat, lon] in path {
        if let Some(p) = prev
            && (lon - p).abs() > 180.0
        {
            parts.push(Vec::new());
        }
        parts.last_mut().expect("non-empty").push([lon, lat]);
        prev = Some(lon);
    }
    parts.retain(|p| p.len() >= 2);
    parts
}

fn multiline(parts: Vec<Vec<[f64; 2]>>, props: Value) -> Option<Value> {
    (!parts.is_empty()).then(|| {
        json!({"type": "Feature", "geometry": {"type": "MultiLineString", "coordinates": parts}, "properties": props})
    })
}

pub fn vectors(world: &World, name: &str, arg: Option<&str>) -> Result<Option<String>, String> {
    let out = match name {
        "jets" => {
            let Some(c) = &world.climate else {
                return Ok(None);
            };
            let months: Vec<usize> = match arg.and_then(|a| a.parse::<usize>().ok()) {
                Some(m) if m < 12 => vec![m],
                _ => (0..12).collect(),
            };
            let names = ["subtropical-n", "polar-n", "subtropical-s", "polar-s"];
            let mut f = Vec::new();
            for &m in &months {
                let Some(lines) = c.jets.get(m) else { continue };
                for (i, l) in lines.iter().enumerate() {
                    let speed = l.iter().map(|p| p[2]).sum::<f32>() / l.len().max(1) as f32;
                    let parts = line_parts(l.iter().map(|p| [f64::from(p[0]), f64::from(p[1])]));
                    if let Some(v) = multiline(
                        parts,
                        json!({"month": m, "jet": names.get(i).copied().unwrap_or("jet"), "speed": speed}),
                    ) {
                        f.push(v);
                    }
                }
            }
            f
        }
        "settlements" => {
            let Some(p) = &world.people else {
                return Ok(None);
            };
            p.settlements
                .iter()
                .map(|s| {
                    // 1 = largest … 4 = ruin (UI contract).
                    let (tier, class) = if s.ruin {
                        (4, "ruin")
                    } else {
                        match s.tier {
                            worldcore::population::SettlementTier::City => (1, "city"),
                            worldcore::population::SettlementTier::Town => (2, "town"),
                            worldcore::population::SettlementTier::Village => (3, "village"),
                        }
                    };
                    point(
                        f64::from(s.lat),
                        f64::from(s.lon),
                        json!({"name": s.name, "tier": tier, "class": class, "population": s.population, "rank": s.rank,
                               "port": s.port, "ruin": s.ruin, "region": s.region, "foundedKyrBp": s.founded_kyr_bp}),
                    )
                })
                .collect()
        }
        "routes" => {
            let Some(p) = &world.people else {
                return Ok(None);
            };
            p.routes
                .iter()
                .filter_map(|r| {
                    let kind = match r.kind {
                        worldcore::population::RouteKind::Track => "track",
                        worldcore::population::RouteKind::Road => "road",
                        worldcore::population::RouteKind::TradeRoute => "trade",
                        worldcore::population::RouteKind::SeaLane => "sea",
                    };
                    let parts = line_parts(r.path.iter().map(|q| [f64::from(q[0]), f64::from(q[1])]));
                    multiline(parts, json!({"kind": kind, "traffic": r.traffic, "abandoned": r.abandoned, "lengthKm": r.length_km}))
                })
                .collect()
        }
        "migrations" => {
            let Some(p) = &world.people else {
                return Ok(None);
            };
            p.migrations
                .iter()
                .filter_map(|m| {
                    let parts = line_parts(m.path.iter().map(|q| [f64::from(q[0]), f64::from(q[1])]));
                    multiline(parts, json!({"name": m.name, "startKyrBp": m.start_kyr_bp, "endKyrBp": m.end_kyr_bp, "seaCrossing": m.sea_crossing}))
                })
                .collect()
        }
        "regions" => {
            let Some(p) = world
                .people
                .as_ref()
                .filter(|p| p.region.len() == world.mesh.len())
            else {
                return Ok(None);
            };
            let mut f = Vec::new();
            for r in &p.regions {
                let ind: Vec<f32> = p
                    .region
                    .iter()
                    .map(|&x| if x == r.id { 1.0 } else { 0.0 })
                    .collect();
                let rings = worldcore::vector::band_polygons(&world.mesh, &ind, 0.5, f32::INFINITY);
                for poly in worldcore::vector::group_rings(&rings) {
                    let coords: Vec<Vec<[f64; 2]>> = poly
                        .iter()
                        .map(|ring| {
                            let mut v: Vec<[f64; 2]> =
                                ring.points.iter().map(|q| [q[1], q[0]]).collect();
                            if let Some(&first) = v.first() {
                                v.push(first);
                            }
                            v
                        })
                        .collect();
                    f.push(json!({"type": "Feature", "geometry": {"type": "Polygon", "coordinates": coords},
                        "properties": {"id": r.id, "name": r.name, "population": r.population, "colorIndex": r.id % 12}}));
                }
            }
            f
        }
        "labels" => worldcore::labels::auto_labels(world)
            .into_iter()
            .map(|l| {
                point(
                    l.lat,
                    l.lon,
                    json!({"text": l.text, "name": l.text, "kind": l.kind, "rank": l.rank, "tier": l.tier}),
                )
            })
            .collect(),
        _ => return Ok(None),
    };
    Ok(Some(fc(out)))
}

/// Sub-solar point (lat, lon) for a day of year and UTC hour.
pub fn subsolar(world: &World, day_of_year: f64, hour_utc: f64) -> (f64, f64) {
    worldcore::climate::subsolar_point(&world.config.planet, day_of_year, hour_utc)
}

/// Solar azimuth (clockwise from north) and elevation, degrees, at (lat, lon).
pub fn sun_az_el(world: &World, day_of_year: f64, hour_utc: f64, lat: f64, lon: f64) -> (f64, f64) {
    let (el, az) =
        worldcore::climate::solar_position(&world.config.planet, day_of_year, hour_utc, lat, lon);
    (az, el)
}

pub fn chronicle(world: &World) -> Option<String> {
    world
        .people
        .as_ref()
        .filter(|p| !p.settlements.is_empty() || p.eras.is_some())
        .map(|p| p.chronicle_markdown())
}
