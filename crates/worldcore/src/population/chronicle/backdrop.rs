//! The geological backdrop: a short preface on how the continents, ranges, seas and ice
//! ages came to be, from the plate history's frame metrics and auto markers (SPEC §6.3)
//! and the finished world's geography. Each backdrop event carries its history time, so
//! the chronicle panel can jump to that frame of the plate-history timeline.

use serde::Serialize;

use crate::history::{Marker, Metrics};
use crate::labels::AutoLabel;
use crate::math;
use crate::world::World;

use super::prose::{self, list_and};

/// Plate history of the world's branch up to the world's time.
#[derive(Clone, Debug, Default)]
pub struct BackdropInput {
    /// History time of the finished world (Myr since the start of the history).
    pub end_myr: f64,
    /// Frame metrics, oldest first.
    pub metrics: Vec<Metrics>,
    /// Auto markers, oldest first.
    pub markers: Vec<Marker>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backdrop {
    pub paragraphs: Vec<String>,
    pub events: Vec<BackdropEvent>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackdropEvent {
    pub key: String,
    /// History time (Myr since the start), for the timeline link.
    pub time_myr: f64,
    /// Million years before the finished world's time.
    pub ago_myr: f64,
    /// supercontinent | dispersal | snowball | rift | collision | ice
    pub kind: String,
    pub text: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

fn myr_ago(m: f64) -> String {
    if m < 1.5 {
        "less than a million years ago".into()
    } else {
        let r = m.round() as u64;
        format!("some {} million years ago", prose::number(r))
    }
}

fn dist_km(world: &World, a: (f64, f64), b: (f64, f64)) -> f64 {
    math::angle(math::from_lat_lon(a.0, a.1), math::from_lat_lon(b.0, b.1)) * world.radius_km()
}

pub fn build(world: &World, labels: &[AutoLabel], input: Option<&BackdropInput>) -> Backdrop {
    let mut paras: Vec<String> = Vec::new();
    let mut events: Vec<BackdropEvent> = Vec::new();
    let named = |kind: &str, n: usize| -> Vec<String> {
        let mut v: Vec<&AutoLabel> = labels.iter().filter(|l| l.kind == kind).collect();
        v.sort_by(|a, b| b.rank.total_cmp(&a.rank).then(a.text.cmp(&b.text)));
        v.into_iter().take(n).map(|l| l.text.clone()).collect()
    };
    if let Some(h) = input.filter(|h| !h.metrics.is_empty()) {
        let end = h.end_myr;
        let m0 = &h.metrics[0];
        paras.push(format!(
            "Before there were people there was the land, and the land is old. When the world was young, {}, {} {} rose from the sea, and dry land covered {} parts in a hundred of its face.",
            myr_ago(end - m0.time_myr),
            prose::number(u64::from(m0.continent_count.max(1))),
            if m0.continent_count == 1 { "land" } else { "lands" },
            prose::number((m0.land_fraction * 100.0).round() as u64)
        ));
        // Markers → events (snowball runs collapse to their first frame; rifts and
        // collisions are thinned to at most 10, evenly through time).
        let mut tect: Vec<&Marker> = h
            .markers
            .iter()
            .filter(|m| matches!(m.kind, "rift" | "collision"))
            .collect();
        if tect.len() > 10 {
            let step = tect.len() as f64 / 10.0;
            tect = (0..10).map(|i| tect[(i as f64 * step) as usize]).collect();
        }
        let mut last_snow = f64::NEG_INFINITY;
        let mut chosen: Vec<&Marker> = Vec::new();
        for m in &h.markers {
            match m.kind {
                "supercontinent" | "dispersal" => chosen.push(m),
                "snowball" => {
                    if m.time_myr - last_snow > 15.0 {
                        chosen.push(m);
                    }
                    last_snow = m.time_myr;
                }
                "rift" | "collision" if tect.iter().any(|t| std::ptr::eq(*t, m)) => chosen.push(m),
                _ => {}
            }
        }
        chosen.sort_by(|a, b| a.time_myr.total_cmp(&b.time_myr));
        let ranges: Vec<&AutoLabel> = labels.iter().filter(|l| l.kind == "range").collect();
        let mut supers = 0;
        let mut raised: Vec<String> = Vec::new();
        for m in &chosen {
            let ago = end - m.time_myr;
            let text = match m.kind {
                "supercontinent" => {
                    supers += 1;
                    format!(
                        "The lands gather into one great continent ({})",
                        detail(&m.label)
                    )
                }
                "dispersal" => {
                    format!("The continents drift farthest apart ({})", detail(&m.label))
                }
                "snowball" => "Ice closes over almost the whole world".to_string(),
                "rift" => "A continent is torn apart and a new sea opens".to_string(),
                _ => {
                    // Name the range it raised when the collision is recent enough for the
                    // range to stand near where it happened.
                    let near = match (m.lat, m.lon) {
                        (Some(la), Some(lo)) if ago < 90.0 => ranges
                            .iter()
                            .map(|r| (dist_km(world, (la, lo), (r.lat, r.lon)), r))
                            .filter(|(d, _)| *d < 1600.0 * world.radius_km() / 6371.0)
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                            .map(|(_, r)| r.text.clone()),
                        _ => None,
                    };
                    match near {
                        Some(r) => {
                            if !raised.contains(&r) {
                                raised.push(r.clone());
                            }
                            format!("Land strikes land, and the {r} begin to rise")
                        }
                        None => "Land strikes land, and mountains rise".to_string(),
                    }
                }
            };
            events.push(BackdropEvent {
                key: format!("bd:{}", events.len()),
                time_myr: m.time_myr,
                ago_myr: ago,
                kind: m.kind.to_string(),
                text,
                lat: m.lat,
                lon: m.lon,
            });
        }
        let mut story: Vec<String> = Vec::new();
        if let Some(s) = chosen.iter().rev().find(|m| m.kind == "supercontinent") {
            story.push(format!(
                "{} the lands drew together into one great continent{}",
                prose::cap(&myr_ago(end - s.time_myr)),
                if supers > 1 {
                    format!(
                        ", not for the first time: {} times in all the world was gathered so",
                        prose::number(supers)
                    )
                } else {
                    String::new()
                }
            ));
            if let Some(r) = chosen
                .iter()
                .find(|m| m.kind == "rift" && m.time_myr > s.time_myr)
            {
                story.push(format!(
                    "in time it was torn apart, and the first rifts opened {}",
                    myr_ago(end - r.time_myr)
                ));
            }
        }
        if let Some(d) = chosen.iter().rev().find(|m| m.kind == "dispersal") {
            story.push(format!(
                "the lands drifted farthest apart {}",
                myr_ago(end - d.time_myr)
            ));
        }
        if !story.is_empty() {
            paras.push(format!("{}.", prose::cap(&story.join("; "))));
        }
        let snow = chosen.iter().filter(|m| m.kind == "snowball").count();
        let mut third = String::new();
        if !raised.is_empty() {
            third.push_str(&format!(
                "Where land struck land, mountains were raised: so rose {}.",
                list_and(
                    &raised
                        .iter()
                        .map(|r| format!("the {r}"))
                        .collect::<Vec<_>>()
                )
            ));
        } else if chosen.iter().any(|m| m.kind == "collision") {
            third.push_str(
                "Where land struck land, mountains were raised, and the oldest of them are worn low now.",
            );
        }
        if snow > 0 {
            if !third.is_empty() {
                third.push(' ');
            }
            third.push_str(&format!(
                "{} the whole world all but froze, and thawed again as the fire-mountains breathed.",
                if snow == 1 { "Once".to_string() } else { format!("{} times", prose::cap(&prose::number(snow as u64))) }
            ));
        }
        if !third.is_empty() {
            paras.push(third);
        }
    }
    // The present face of the world.
    let continents = named("continent", 4);
    let ranges = named("range", 3);
    let oceans = named("ocean", 3);
    let mut now = String::new();
    if !continents.is_empty() {
        now.push_str(&format!(
            "Now there {} {} {}: {}. The greatest is {}.",
            if continents.len() == 1 { "is" } else { "are" },
            prose::number(continents.len() as u64),
            if continents.len() == 1 {
                "continent"
            } else {
                "continents"
            },
            list_and(&continents),
            continents[0]
        ));
    }
    if !ranges.is_empty() {
        now.push_str(&format!(
            " The highest mountains are {}.",
            list_and(
                &ranges
                    .iter()
                    .map(|r| format!("the {r}"))
                    .collect::<Vec<_>>()
            )
        ));
    }
    if !oceans.is_empty() {
        now.push_str(&format!(
            " Between the lands lie {}.",
            list_and(
                &oceans
                    .iter()
                    .map(|r| format!("the {r}"))
                    .collect::<Vec<_>>()
            )
        ));
    }
    if !now.is_empty() {
        paras.push(now.trim_start().to_string());
    }
    // The latest ice age.
    if let Some(ep) = &world.epoch {
        let gm = ep.glacial_max_kyr;
        let s = ep.sample_at(gm);
        let ice: f64 = (0..world.mesh.len())
            .filter(|&c| ep.ice_lgm[c] >= 0.5)
            .map(|c| world.cell_area_km2(c))
            .sum();
        if ice > 1e5 || s.sea_level_m < -20.0 {
            let bridges = ep
                .land_bridges
                .iter()
                .filter(|b| b.open_at(s.sea_level_m))
                .count();
            paras.push(format!(
                "In the latest age of ice, {}, the ice lay over {} km² and the seas stood {:.0} m below today's shores{}. It is in the long waning of that age that the story of the peoples begins.",
                prose::ago(gm),
                prose::grouped((ice / 1e4).round() as u64 * 10_000),
                -s.sea_level_m,
                if bridges > 0 {
                    format!(", so that {} {} of dry land joined shores now parted by the sea", prose::number(bridges as u64), if bridges == 1 { "bridge" } else { "bridges" })
                } else {
                    String::new()
                }
            ));
            let end = input.map_or(world.time_myr, |h| h.end_myr);
            events.push(BackdropEvent {
                key: format!("bd:{}", events.len()),
                time_myr: end,
                ago_myr: f64::from(gm) / 1000.0,
                kind: "ice".into(),
                text: format!(
                    "The latest ice age reaches its height; the seas stand {:.0} m lower",
                    -s.sea_level_m
                ),
                lat: None,
                lon: None,
            });
        }
    }
    Backdrop {
        paragraphs: paras,
        events,
    }
}

/// The detail of a marker label: "Max dispersal (6 continents)" → "6 continents".
fn detail(label: &str) -> String {
    match (label.find('('), label.rfind(')')) {
        (Some(a), Some(b)) if b > a + 1 => label[a + 1..b].to_string(),
        _ => label.to_lowercase(),
    }
}
