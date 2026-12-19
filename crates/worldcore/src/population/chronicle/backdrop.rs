//! The geological backdrop: a short preface on how the continents, ranges, seas and ice
//! ages came to be, from the plate history's frame metrics and auto markers (SPEC §6.3)
//! and the finished world's geography. Each backdrop event carries its history time, so
//! the chronicle panel can jump to that frame of the plate-history timeline.

use serde::Serialize;

use crate::history::{Marker, Metrics};
use crate::labels::AutoLabel;
use crate::math;
use crate::world::World;

use super::prose::{self, list_and, number};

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
    /// Events, repeated ones merged (the panel links each to its plate-history frame).
    pub events: Vec<BackdropEvent>,
    /// The events told as prose, one short section per group (the book and Markdown).
    pub groups: Vec<BackdropGroup>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackdropGroup {
    pub title: String,
    pub text: String,
    /// Keys of its events.
    pub events: Vec<String>,
}

/// "some sixty-two million years ago", or "in the recent past" within the last million.
pub fn when(ago_myr: f64) -> String {
    if ago_myr < 1.0 {
        "in the recent past".into()
    } else {
        myr_ago(ago_myr)
    }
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
    /// Share of land in the supercontinent (%) or number of lands at dispersal.
    #[serde(skip)]
    pub num: Option<u64>,
    /// The range a collision raised.
    #[serde(skip)]
    pub range: Option<String>,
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
        for m in &chosen {
            let ago = end - m.time_myr;
            let text = match m.kind {
                "supercontinent" => match leading_number(&detail(&m.label)) {
                    Some(p) => format!(
                        "The lands gather into one great continent, holding {} parts in a hundred of all dry land",
                        prose::number(p)
                    ),
                    None => "The lands gather into one great continent".to_string(),
                },
                "dispersal" => match leading_number(&detail(&m.label)) {
                    Some(n) => format!(
                        "The continents drift farthest apart, scattered into {} lands",
                        prose::number(n)
                    ),
                    None => "The continents drift farthest apart".to_string(),
                },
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
                        Some(r) => format!("Land strikes land, and the {r} begin to rise"),
                        None => "Land strikes land, and mountains rise".to_string(),
                    }
                }
            };
            events.push(BackdropEvent {
                key: format!("bd:{}", events.len()),
                time_myr: m.time_myr,
                ago_myr: ago,
                kind: m.kind.to_string(),
                num: matches!(m.kind, "supercontinent" | "dispersal")
                    .then(|| leading_number(&detail(&m.label)))
                    .flatten(),
                range: (m.kind == "collision")
                    .then(|| {
                        text.split_once("and the ")
                            .and_then(|(_, r)| r.split_once(" begin to rise"))
                            .map(|(r, _)| r.to_string())
                    })
                    .flatten(),
                text,
                lat: m.lat,
                lon: m.lon,
            });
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
                num: None,
                range: None,
            });
        }
    }
    let (events, groups) = finish(events);
    Backdrop {
        paragraphs: paras,
        events,
        groups,
    }
}

/// The detail of a marker label: "Max dispersal (6 continents)" → "6 continents".
fn detail(label: &str) -> String {
    match (label.find('('), label.rfind(')')) {
        (Some(a), Some(b)) if b > a + 1 => label[a + 1..b].to_string(),
        _ => label.to_lowercase(),
    }
}

fn leading_number(s: &str) -> Option<u64> {
    let d: String = s.chars().take_while(char::is_ascii_digit).collect();
    d.parse().ok()
}

/// "some 340, 330 and 296 million years ago".
fn myr_list(agos: &[f64]) -> String {
    match agos {
        [] => String::new(),
        [one] => when(*one),
        _ => {
            let n: Vec<String> = agos
                .iter()
                .map(|a| (a.round().max(1.0) as u64).to_string())
                .collect();
            format!("some {} million years ago", list_and(&n))
        }
    }
}

/// Merges repeats (the same kind following each other) into one event told with all its
/// times (the panel list), and tells each group of events as prose.
fn finish(events: Vec<BackdropEvent>) -> (Vec<BackdropEvent>, Vec<BackdropGroup>) {
    let groups = groups(&events);
    let mut merged: Vec<(BackdropEvent, Vec<f64>)> = Vec::new();
    let mut index: Vec<usize> = Vec::new();
    for e in events {
        if let Some(last) = merged.last_mut() {
            let same_kind = last.0.kind == e.kind
                && matches!(
                    e.kind.as_str(),
                    "supercontinent" | "dispersal" | "snowball" | "rift"
                );
            if same_kind || last.0.text == e.text {
                last.1.push(e.ago_myr);
                index.push(merged.len() - 1);
                continue;
            }
        }
        index.push(merged.len());
        merged.push((e, Vec::new()));
    }
    let mut out = Vec::new();
    for (i, (mut e, again)) in merged.into_iter().enumerate() {
        e.key = format!("bd:{i}");
        if !again.is_empty() {
            let more: Vec<String> = again.iter().map(|&a| when(a)).collect();
            e.text = format!("{}, and again {}", e.text, list_and(&more));
        }
        out.push(e);
    }
    let groups = groups
        .into_iter()
        .map(|(title, text, members)| {
            let mut keys: Vec<String> = members
                .iter()
                .map(|&m| format!("bd:{}", index[m]))
                .collect();
            keys.dedup();
            BackdropGroup {
                title,
                text,
                events: keys,
            }
        })
        .collect();
    (out, groups)
}

/// (title, prose, indices of its events) for assembly and break-up, mountain building and
/// the great freezes.
fn groups(events: &[BackdropEvent]) -> Vec<(String, String, Vec<usize>)> {
    let of = |k: &str| -> Vec<(usize, &BackdropEvent)> {
        events
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind == k)
            .collect()
    };
    let agos =
        |v: &[(usize, &BackdropEvent)]| -> Vec<f64> { v.iter().map(|(_, e)| e.ago_myr).collect() };
    let idx = |v: &[(usize, &BackdropEvent)]| -> Vec<usize> { v.iter().map(|(i, _)| *i).collect() };
    let mut out = Vec::new();

    // Gathering and sundering.
    let sup = of("supercontinent");
    let dis = of("dispersal");
    let rif = of("rift");
    let mut s: Vec<String> = Vec::new();
    if let Some((_, last)) = sup.last() {
        if sup.len() == 1 {
            let share = last
                .num
                .map(|p| format!(", holding {} parts in a hundred of all dry land", number(p)))
                .unwrap_or_default();
            s.push(format!(
                "{} the lands gathered into one great continent{share}.",
                prose::cap(&when(last.ago_myr))
            ));
        } else {
            let held = last
                .num
                .map(|p| format!(" held {} parts in a hundred of all dry land", number(p)))
                .unwrap_or_default();
            s.push(format!(
                "{} times the lands gathered into one great continent, {}; the last of these{held}.",
                prose::cap(&number(sup.len() as u64)),
                myr_list(&agos(&sup)),
            ));
        }
    }
    if !rif.is_empty() {
        s.push(format!(
            "Rifts tore {} apart and opened new seas {}.",
            if rif.len() == 1 {
                "a continent"
            } else {
                "the continents"
            },
            myr_list(&agos(&rif))
        ));
    }
    if !dis.is_empty() {
        let widest = dis
            .iter()
            .filter(|(_, e)| e.num.is_some())
            .max_by(|a, b| {
                a.1.num
                    .cmp(&b.1.num)
                    .then(b.1.ago_myr.total_cmp(&a.1.ago_myr))
            })
            .map(|(_, e)| e);
        let mut t = if dis.len() == 1 {
            format!(
                "The lands drifted farthest apart {}",
                when(dis[0].1.ago_myr)
            )
        } else {
            if dis.len() > 4 {
                format!(
                    "Between the gatherings the lands drifted far apart again and again, {} times in all, the last {}",
                    number(dis.len() as u64),
                    when(dis[dis.len() - 1].1.ago_myr)
                )
            } else {
                format!(
                    "Between the gatherings the lands drifted far apart, {}",
                    myr_list(&agos(&dis))
                )
            }
        };
        if let Some(w) = widest.and_then(|w| w.num.map(|n| (w, n))) {
            if dis.len() == 1 {
                t.push_str(&format!(", scattered into {} lands", number(w.1)));
            } else {
                t.push_str(&format!(
                    "; they lay most widely scattered, in {} lands, {}",
                    number(w.1),
                    when(w.0.ago_myr)
                ));
            }
        }
        s.push(format!("{t}."));
    }
    if !s.is_empty() {
        let mut members = idx(&sup);
        members.extend(idx(&rif));
        members.extend(idx(&dis));
        members.sort_unstable();
        out.push((
            "The Gathering and Sundering of the Lands".to_string(),
            s.join(" "),
            members,
        ));
    }

    // Mountains.
    let col = of("collision");
    if !col.is_empty() {
        let (named, plain): (Vec<_>, Vec<_>) =
            col.iter().copied().partition(|(_, e)| e.range.is_some());
        let mut s = Vec::new();
        if !plain.is_empty() {
            s.push(format!(
                "Land struck land {}, and raised mountains that are worn low now.",
                myr_list(&agos(&plain))
            ));
        }
        if !named.is_empty() {
            let mut seen: Vec<&str> = Vec::new();
            let items: Vec<String> = named
                .iter()
                .filter(|(_, e)| {
                    let r = e.range.as_deref().unwrap_or("");
                    let new = !seen.contains(&r);
                    seen.push(r);
                    new
                })
                .map(|(_, e)| {
                    format!(
                        "the {} {}",
                        e.range.as_deref().unwrap_or(""),
                        when(e.ago_myr)
                    )
                })
                .collect();
            s.push(format!(
                "{} rose the mountains that still stand: {}.",
                if plain.is_empty() {
                    "So"
                } else {
                    "More lately"
                },
                list_and(&items)
            ));
        }
        let mut members = idx(&col);
        members.sort_unstable();
        out.push((
            "The Raising of the Mountains".to_string(),
            s.join(" "),
            members,
        ));
    }

    // Freezes.
    let snow = of("snowball");
    let ice = of("ice");
    let mut s = Vec::new();
    // Without a snowball the latest ice age alone is told by the closing paragraph.
    if !snow.is_empty() {
        s.push(format!(
            "Ice closed over almost the whole world {}, and each time it thawed again as the fire-mountains breathed.",
            myr_list(&agos(&snow))
        ));
    }
    if let Some((_, e)) = ice.first().filter(|_| !snow.is_empty()) {
        s.push(format!(
            "{}.",
            prose::cap(&e.text.replace(
                "reaches its height; the seas stand",
                "reached its height in the recent past, and the seas stood"
            ))
        ));
    }
    if !s.is_empty() {
        let mut members = idx(&snow);
        members.extend(idx(&ice));
        out.push(("The Great Freezes".to_string(), s.join(" "), members));
    }
    out
}
