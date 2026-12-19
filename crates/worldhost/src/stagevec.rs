//! Vector kinds and helpers backed by the climate and population stages.

use rayon::prelude::*;
use serde_json::{Value, json};
use worldcore::population::chronicle::NameOverrides;
use worldcore::population::{People, Settlement, SettlementTier};
use worldcore::world::World;

fn fc(features: Vec<Value>) -> String {
    json!({"type": "FeatureCollection", "features": features}).to_string()
}

/// Coordinates are rounded to 1e-5° (≈ 1 m): f32 sources printed at full f64 precision
/// tripled the payload (HOST-17).
fn r5(v: f64) -> f64 {
    (v * 1e5).round() / 1e5
}

fn point(lat: f64, lon: f64, props: Value) -> Value {
    json!({"type": "Feature", "geometry": {"type": "Point", "coordinates": [r5(lon), r5(lat)]}, "properties": props})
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
        parts
            .last_mut()
            .expect("non-empty")
            .push([r5(lon), r5(lat)]);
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

/// Size class at a time from the settlement's size history: (UI tier, class).
fn class_at(p: &People, s: &Settlement, kyr: f32) -> (u8, &'static str, f32) {
    let i = p
        .snapshot_kyr
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - kyr).abs().total_cmp(&(b.1 - kyr).abs()))
        .map(|x| x.0);
    let size = i
        .and_then(|i| s.size_history.get(i).copied())
        .unwrap_or(s.population);
    if size >= 20_000.0 {
        (1, "city", size)
    } else if size >= 2_000.0 {
        (2, "town", size)
    } else {
        (3, "village", size)
    }
}

/// Global era containing `kyr` (for era name forms).
fn era_index(p: &People, kyr: f32) -> Option<usize> {
    p.eras.as_ref().and_then(|e| {
        e.global
            .iter()
            .position(|g| kyr <= g.start_kyr_bp + 1e-4 && kyr >= g.end_kyr_bp - 1e-4)
    })
}

/// Settlements, ruins and routes as they stood at `kyr` BP (chronicle era snapshots).
fn era_vectors(p: &People, names: &NameOverrides, name: &str, kyr: f32) -> Vec<Value> {
    match name {
        "era-settlements" => {
            let era = era_index(p, kyr);
            p.settlements
                .iter()
                .filter(|s| s.founded_kyr_bp >= kyr - 1e-4)
                .filter_map(|s| {
                    let alive = s.occupied.iter().any(|sp| sp[0] >= kyr && sp[1] <= kyr);
                    if !alive && s.tier == SettlementTier::Village {
                        return None; // village ruins only clutter a snapshot
                    }
                    let (tier, class, size) = if alive {
                        class_at(p, s, kyr)
                    } else {
                        (4, "ruin", 0.0)
                    };
                    // A user's name (rename or civilization name list) replaces the drift forms.
                    let form = era
                        .filter(|_| !names.settlements.contains_key(&s.id))
                        .and_then(|e| s.names_by_era.get(e))
                        .filter(|f| !f.is_empty() && **f != s.name);
                    let label = form.map_or_else(|| names.settlement(p, s.id).to_string(), Clone::clone);
                    Some(point(
                        f64::from(s.lat),
                        f64::from(s.lon),
                        json!({"name": label, "key": format!("s:{}", s.id), "id": s.id, "tier": tier, "class": class,
                               "population": size, "rank": s.rank, "port": s.port, "ruin": !alive, "region": s.region,
                               "foundedKyrBp": s.founded_kyr_bp}),
                    ))
                })
                .collect()
        }
        "era-routes" => p
            .routes
            .iter()
            .filter(|r| r.active_from_kyr_bp >= kyr - 1e-4 && r.active_to_kyr_bp.unwrap_or(0.0) <= kyr + 1e-4)
            .filter_map(|r| {
                let kind = match r.kind {
                    worldcore::population::RouteKind::Track => "track",
                    worldcore::population::RouteKind::Road => "road",
                    worldcore::population::RouteKind::TradeRoute => "trade",
                    worldcore::population::RouteKind::SeaLane => "sea",
                };
                let parts = line_parts(r.path.iter().map(|q| [f64::from(q[0]), f64::from(q[1])]));
                multiline(parts, json!({"kind": kind, "traffic": r.traffic, "abandoned": false, "lengthKm": r.length_km}))
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub fn vectors(world: &World, name: &str, arg: Option<&str>) -> Result<Option<String>, String> {
    vectors_named(world, name, arg, &NameOverrides::default())
}

/// [`vectors`] with the user's chronicle renames applied to settlement, region and people
/// names.
pub fn vectors_named(
    world: &World,
    name: &str,
    arg: Option<&str>,
    names: &NameOverrides,
) -> Result<Option<String>, String> {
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
                        json!({"name": names.settlement(p, s.id), "key": format!("s:{}", s.id), "id": s.id, "tier": tier, "class": class, "population": s.population, "rank": s.rank,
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
            // Regions in parallel (order-preserving collect), one indicator field each.
            let per: Vec<Vec<Value>> = p.regions.par_iter().map(|r| {
                let mut f = Vec::new();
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
                                ring.points.iter().map(|q| [r5(q[1]), r5(q[0])]).collect();
                            if let Some(&first) = v.first() {
                                v.push(first);
                            }
                            v
                        })
                        .collect();
                    f.push(json!({"type": "Feature", "geometry": {"type": "Polygon", "coordinates": coords},
                        "properties": {"id": r.id, "key": format!("r:{}", r.id), "name": names.region(p, r.id), "population": r.population, "colorIndex": r.id % 12}}));
                }
                f
            }).collect();
            per.into_iter().flatten().collect()
        }
        "labels" => {
            let regions = world
                .people
                .as_ref()
                .map(|p| names.region_text_map(p))
                .unwrap_or_default();
            worldcore::labels::auto_labels(world)
                .into_iter()
                .map(|l| {
                    let text = if l.kind == "region" {
                        regions.get(&l.text).cloned().unwrap_or(l.text)
                    } else {
                        l.text
                    };
                    point(
                        l.lat,
                        l.lon,
                        json!({"text": text, "name": text, "kind": l.kind, "rank": l.rank, "tier": l.tier}),
                    )
                })
                .collect()
        }
        "era-settlements" | "era-routes" => {
            let Some(p) = &world.people else {
                return Ok(None);
            };
            let kyr: f32 = arg.and_then(|a| a.parse().ok()).unwrap_or(0.0);
            era_vectors(p, names, name, kyr)
        }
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
