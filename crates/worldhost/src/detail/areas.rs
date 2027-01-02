//! Large high-detail areas: what each resolution would take, and areas whose patches live in an
//! [`AreaStore`] instead of the patch cache (`docs/design/region-detail.md`, "Large areas").
//!
//! Planning and storage only handle patch ids. Which land detail erosion changes is asked of
//! `worldcore::detail::cover` alone.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use worldcore::config::WorldConfig;
use worldcore::detail::cover::{DetailCover, plan_levels, plan_parents};
use worldcore::detail::{CubeGrid, GeoBox, Patch, PatchId, patches_at};
use worldcore::detail_view::{PatchLoader, StoredPatches};
use worldcore::math::{self, Vec3};
use worldcore::render;
use worldcore::world::World;

use super::{
    DetailService, Job, MAX_REGIONS, PATCH_SECONDS, REGION_LEVEL, REGION_MAX_KM, Region,
    RegionPlan, RegionState, RegionStatus, WASM_SLOWDOWN, WorldDetail, patch_bytes,
};
use crate::areafiles::{AreaStore, FILE_BYTES};
use crate::patchcache::{self, PatchStore};
use crate::sync::MutexExt;

/// The finest resolution within both of these is suggested.
const SUGGESTED_SECONDS: f64 = 30.0 * 60.0;
const SUGGESTED_BYTES: u64 = 4 << 30;
/// Solved patches a level needs before its measured time replaces the built-in one.
const TIMED_PATCHES: u32 = 4;
/// Weight of the newest batch in a level's measured time.
const TIMING_WEIGHT: f64 = 0.1;
const TIMINGS_NOTE: &str = "timings";
/// Sides (km) of the area suggested on the nearest rugged or high land.
const NEAREST_KM: (f64, f64) = (50.0, 1000.0);

/// One resolution an area can be solved at.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaOption {
    pub level: usize,
    pub res_m: f64,
    /// Patches still to solve per level (coarsest first), and patches already there.
    pub patches: Vec<usize>,
    pub cached: usize,
    /// Rough wall time (s) on this host.
    pub estimate_seconds: f64,
    /// Bytes the area takes in memory or, when `stored`, in the area store.
    pub bytes: u64,
    pub stored: bool,
    /// Why this resolution is not available (`None` = it is).
    pub refused: Option<String>,
}

/// The rugged or high land closest to an area that has none.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NearestRugged {
    pub bounds: [f64; 4],
    pub distance_km: f64,
}

/// Patches of an accepted plan.
pub(super) struct Needs {
    pub level: usize,
    pub patches: Vec<Vec<PatchId>>,
    pub stored: bool,
}

/// Where a region's patches are when not in the patch cache.
#[derive(Clone)]
pub(super) struct StoredArea {
    /// Name in the store.
    pub name: String,
    pub world_key: u64,
    /// What the area's world is recognized by when it is opened again.
    config: Arc<WorldConfig>,
    time_myr: f64,
}

impl StoredArea {
    pub fn world_label(&self) -> String {
        format!(
            "seed {}, {:.0} million years",
            self.config.seed, self.time_myr
        )
    }

    /// The engine version inside the settings does not count: an update changes it.
    fn is_of(&self, config: &WorldConfig, time_myr: f64) -> bool {
        let json = |config: &WorldConfig, time: f64| {
            let config = WorldConfig {
                engine_version: self.config.engine_version.clone(),
                ..config.clone()
            };
            serde_json::to_value((config, time)).unwrap_or_default()
        };
        same_values(&json(&self.config, self.time_myr), &json(config, time_myr))
    }
}

/// Whether two JSON values are equal but for the last digits of fractions, which change when a
/// number is saved and read again.
fn same_values(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) if a.is_f64() || b.is_f64() => {
            let (a, b) = (a.as_f64().unwrap_or(0.0), b.as_f64().unwrap_or(0.0));
            (a - b).abs() <= 1e-12 * a.abs().max(b.abs())
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_values(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(name, a)| b.get(name).is_some_and(|b| same_values(a, b)))
        }
        _ => a == b,
    }
}

/// What the store keeps about an area, to list it again after a restart.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AreaRecord {
    engine_version: String,
    world_key: u64,
    config: WorldConfig,
    time_myr: f64,
    bounds: [f64; 4],
    level: usize,
    benefit: f64,
    width_km: f64,
    height_km: f64,
    /// `(face, column, row)` of the patches per level, coarsest first.
    patches: Vec<Vec<(u8, u32, u32)>>,
    files: Vec<String>,
}

impl AreaRecord {
    /// Whether its numbers can be those of an area: a damaged file may hold anything.
    fn is_sound(&self) -> bool {
        self.bounds.iter().all(|b| b.is_finite())
            && self.level <= REGION_LEVEL
            && self.patches.len() <= REGION_LEVEL + 1
            && self.patches.iter().flatten().all(|&(face, _, _)| face < 6)
    }
}

/// Core-seconds one patch takes per level, measured on this machine.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct PatchTimes {
    levels: [(f64, u32); 4],
}

impl PatchTimes {
    pub fn seconds(&self, level: usize) -> f64 {
        let level = level.min(PATCH_SECONDS.len() - 1);
        let (seconds, patches) = self.levels[level];
        if patches >= TIMED_PATCHES {
            return seconds;
        }
        let slower = if cfg!(target_arch = "wasm32") {
            WASM_SLOWDOWN
        } else {
            1.0
        };
        PATCH_SECONDS[level] * slower
    }

    pub fn add(&mut self, level: usize, seconds: f64, patches: u32) {
        let Some((mean, count)) = self.levels.get_mut(level) else {
            return;
        };
        let total = *count + patches;
        let weight = (f64::from(patches) / f64::from(total)).max(TIMING_WEIGHT);
        *mean += (seconds - *mean) * weight;
        *count = total;
    }
}

/// Reads stored patches for exports.
struct StoreLoader {
    store: Arc<dyn PatchStore>,
    world_key: u64,
    levels: Vec<worldcore::detail::DetailParams>,
    gaps: AtomicUsize,
}

impl PatchLoader for StoreLoader {
    fn load(&self, level: usize, id: PatchId) -> Option<Patch> {
        let prm = &self.levels[level];
        let patch = DetailService::load_patch(self.store.as_ref(), self.world_key, level, prm, id);
        if patch.is_none()
            && let Some(areas) = self.store.areas()
        {
            areas.discard(&patchcache::patch_key(self.world_key, level, prm, id));
        }
        patch
    }

    fn left_out(&self) {
        self.gaps.fetch_add(1, Ordering::Relaxed);
    }

    fn gaps(&self) -> usize {
        self.gaps.load(Ordering::Relaxed)
    }
}

fn size_text(bytes: u64) -> String {
    let megabytes = bytes as f64 / f64::from(1 << 20);
    if megabytes >= 1024.0 {
        format!("{:.1} GB", megabytes / 1024.0)
    } else {
        format!("{megabytes:.0} MB")
    }
}

/// How many regions count against [`MAX_REGIONS`]: areas that only wait on disk for their
/// world, or to be made again, do not.
pub(super) fn in_use(regions: &[Region]) -> usize {
    regions
        .iter()
        .filter(|r| !matches!(r.status.state, RegionState::Saved | RegionState::Outdated))
        .count()
}

impl Region {
    /// The stored area of a world that is not open.
    fn saved_area(&self) -> Option<&StoredArea> {
        self.stored
            .as_ref()
            .filter(|_| self.status.world_id.is_empty())
    }

    fn need_lists(&self) -> Vec<Vec<PatchId>> {
        self.needs
            .iter()
            .map(|ids| ids.iter().copied().collect())
            .collect()
    }
}

impl DetailService {
    fn cover(wd: &WorldDetail, world: &World) -> Arc<DetailCover> {
        if let Some(cover) = wd.cover.get() {
            return cover.clone();
        }
        // Built outside `get_or_init`: it runs parallel work, and racing builders agree.
        let _ = wd.cover.set(Arc::new(DetailCover::new(world)));
        wd.cover.get().expect("just set").clone()
    }

    fn solver_threads() -> f64 {
        if cfg!(target_arch = "wasm32") {
            1.0
        } else {
            std::thread::available_parallelism()
                .map(|n| (n.get() / 2).max(1))
                .unwrap_or(2) as f64
        }
    }

    fn longest_side(&self, world: &World, bbox: &GeoBox) -> f64 {
        let (w, h) = bbox.size_km(world.radius_km());
        w.max(h)
    }

    /// What generating a high-detail area over `bounds` would take at each resolution, and the
    /// patches of `level` (or of the suggested one) when it is available.
    pub(super) fn plan_with_needs(
        &self,
        world_id: &str,
        world: &Arc<World>,
        bounds: [f64; 4],
        level: Option<usize>,
    ) -> (RegionPlan, Option<Needs>) {
        let bbox = GeoBox::from_bounds(bounds);
        let (w, h) = bbox.size_km(world.radius_km());
        let cascade = &self.shared.cascade;
        let mut plan = RegionPlan {
            width_km: w,
            height_km: h,
            level: REGION_LEVEL,
            res_m: cascade.levels[REGION_LEVEL].res_km * 1000.0,
            patches: vec![0; REGION_LEVEL + 1],
            cached: 0,
            estimate_seconds: 0.0,
            bytes: 0,
            stored: false,
            benefit: 0.0,
            options: Vec::new(),
            flat: false,
            nearest: None,
            refused: None,
        };
        if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 {
            plan.refused = Some("The area is empty.".into());
            return (plan, None);
        }
        let covering = self.covering_region(world_id, &bbox);
        let finest_covered = covering.as_ref().map(|r| r.level);
        if finest_covered != Some(REGION_LEVEL) && in_use(&self.shared.regions.lck()) >= MAX_REGIONS
        {
            plan.refused = Some(format!(
                "At most {MAX_REGIONS} high-detail areas are kept. Remove one first."
            ));
            return (plan, None);
        }
        let wd = self.world_detail(world_id, world);
        let large = self.longest_side(world, &bbox) > REGION_MAX_KM;
        plan.benefit = if large {
            Self::cover(&wd, world).mean_weight(&bbox)
        } else {
            Self::region_benefit(world, &bbox)
        };
        if plan.benefit <= 0.0 {
            plan.flat = true;
            plan.nearest = Self::nearest_rugged(world, &bbox);
            plan.refused = Self::benefit_refusal(plan.benefit);
            return (plan, None);
        }
        let mut needs: Vec<Option<Needs>> = Vec::new();
        for l in 0..=REGION_LEVEL {
            let covered = covering.as_ref().filter(|r| r.level >= l);
            let (option, patches) = self.plan_level(world_id, world, &wd, &bbox, l, covered);
            plan.options.push(option);
            needs.push(patches);
        }
        let chosen = level.filter(|&l| l <= REGION_LEVEL).unwrap_or_else(|| {
            // A host without an area store has nowhere to put what memory cannot hold.
            let fixed = !large && self.store().is_none_or(|s| s.areas().is_none());
            if fixed {
                REGION_LEVEL
            } else {
                Self::suggested(&plan.options)
            }
        });
        let option = &plan.options[chosen];
        plan.level = chosen;
        plan.res_m = option.res_m;
        plan.patches.clone_from(&option.patches);
        plan.cached = option.cached;
        plan.estimate_seconds = option.estimate_seconds;
        plan.bytes = option.bytes as usize;
        plan.stored = option.stored;
        plan.refused.clone_from(&option.refused);
        let needs = needs.swap_remove(chosen);
        (plan, needs)
    }

    /// The finest area of the world that already covers the box.
    fn covering_region(&self, world_id: &str, bbox: &GeoBox) -> Option<RegionStatus> {
        self.shared
            .regions
            .lck()
            .iter()
            .filter(|r| {
                r.status.world_id == world_id
                    && !matches!(
                        r.status.state,
                        RegionState::Failed | RegionState::Saved | RegionState::Outdated
                    )
                    && GeoBox::from_bounds(r.status.bounds).contains_box(bbox)
            })
            .map(|r| r.status.clone())
            .max_by_key(|s| s.level)
    }

    /// The finest available resolution that stays within the suggested time and size, or the
    /// coarsest available one.
    fn suggested(options: &[AreaOption]) -> usize {
        let open = || options.iter().filter(|o| o.refused.is_none());
        open()
            .rev()
            .find(|o| o.estimate_seconds <= SUGGESTED_SECONDS && o.bytes <= SUGGESTED_BYTES)
            .or_else(|| open().next())
            .map_or(REGION_LEVEL, |o| o.level)
    }

    fn plan_level(
        &self,
        world_id: &str,
        world: &Arc<World>,
        wd: &Arc<WorldDetail>,
        bbox: &GeoBox,
        level: usize,
        covered: Option<&RegionStatus>,
    ) -> (AreaOption, Option<Needs>) {
        let cascade = &self.shared.cascade;
        let prm = &cascade.levels[level];
        let mut option = AreaOption {
            level,
            res_m: prm.res_km * 1000.0,
            patches: vec![0; REGION_LEVEL + 1],
            cached: 0,
            estimate_seconds: 0.0,
            bytes: 0,
            stored: false,
            refused: None,
        };
        if let Some(r) = covered {
            let why = match r.state {
                RegionState::Ready => "This area already has high detail.",
                RegionState::Paused => {
                    "High detail for this area is paused. Resume it in the list of areas."
                }
                _ => "High detail for this area is already being solved.",
            };
            option.refused = Some(why.into());
            return (option, None);
        }
        let store = self.store();
        let areas = store.as_ref().and_then(|s| s.areas());
        // Areas that are not finished will still take what they were promised.
        let room = areas.map_or(0, |a| a.room().saturating_sub(a.promised()));
        let persists = areas.is_some_and(AreaStore::persists);
        let large = self.longest_side(world, bbox) > REGION_MAX_KM;
        let finest = if large {
            Self::cover(wd, world).patches_in(prm, bbox)
        } else {
            patches_at(world, prm, &Self::region_points(world, prm, bbox))
        };
        let too_big = |bytes: u64| {
            if persists {
                format!(
                    "Needs about {} of disk; {} is available for detailed areas.",
                    size_text(bytes),
                    size_text(room)
                )
            } else {
                format!(
                    "Needs about {} of memory; {} is left for detailed areas here.",
                    size_text(bytes),
                    size_text(room)
                )
            }
        };
        let file_bytes = |l: usize, patches: usize| FILE_BYTES[l] * patches as u64;
        let shared = || self.stored_patch_count(Self::world_key(wd, world, cascade), level);
        if large
            && areas.is_some()
            && file_bytes(level, finest.len().saturating_sub(shared())) > room
        {
            option.patches[level] = finest.len();
            option.stored = true;
            option.bytes = file_bytes(level, finest.len());
            option.estimate_seconds = finest.len() as f64 * self.shared.times.lck().seconds(level)
                / Self::solver_threads();
            option.refused = Some(too_big(option.bytes));
            return (option, None);
        }
        let needs = plan_levels(world, cascade, level, finest);
        let held = self.region_bytes(world_id, None);
        let with = self.region_bytes(world_id, Some(&needs));
        let cap = self.shared.region_cap.load(Ordering::Relaxed);
        option.stored = areas.is_some() && (persists || large || with > cap);
        option.bytes = if option.stored {
            needs
                .iter()
                .enumerate()
                .map(|(l, ids)| file_bytes(l, ids.len()))
                .sum()
        } else {
            (with - held) as u64
        };
        let missing = self.missing_patches(world, wd, &needs, option.stored);
        for (l, ids) in missing.iter().enumerate() {
            option.patches[l] = ids.len();
            option.cached += needs[l].len() - ids.len();
        }
        let times = self.shared.times.lck().clone();
        let seconds: f64 = missing
            .iter()
            .enumerate()
            .map(|(l, ids)| ids.len() as f64 * times.seconds(l))
            .sum();
        // Levels run one after another, so a level with fewer patches than threads idles some.
        let widest = needs.iter().map(Vec::len).max().unwrap_or(1).max(1) as f64;
        option.estimate_seconds = seconds / Self::solver_threads().min(widest);
        let added = areas.filter(|_| option.stored).map_or(0, |areas| {
            let world_key = Self::world_key(wd, world, cascade);
            areas.added(&self.area_files(world_key, &needs))
        });
        if added > room {
            option.refused = Some(too_big(added));
        } else if !option.stored && with > cap {
            option.refused = Some(format!(
                "High-detail areas would hold {} MB (at most {} MB). Remove an area first.",
                with >> 20,
                cap >> 20
            ));
        }
        let accepted = option.refused.is_none().then_some(Needs {
            level,
            patches: needs,
            stored: option.stored,
        });
        (option, accepted)
    }

    /// How many patches of a level the stored areas of a world have or will have.
    fn stored_patch_count(&self, world_key: u64, level: usize) -> usize {
        let regions = self.shared.regions.lck();
        regions
            .iter()
            .filter(|r| r.stored.as_ref().is_some_and(|s| s.world_key == world_key))
            .filter_map(|r| r.needs.get(level))
            .map(BTreeSet::len)
            .sum()
    }

    /// The patches of `needs` that have to be solved: neither stored nor, for areas held in
    /// memory, in the patch cache. An area's damaged files count as missing.
    fn missing_patches(
        &self,
        world: &World,
        wd: &WorldDetail,
        needs: &[Vec<PatchId>],
        in_store: bool,
    ) -> Vec<Vec<PatchId>> {
        use crate::sync::RwLockExt;
        let store = self.store();
        let cascade = &self.shared.cascade;
        let world_key = store.as_ref().map(|_| Self::world_key(wd, world, cascade));
        needs
            .iter()
            .enumerate()
            .map(|(l, ids)| {
                let prm = &cascade.levels[l];
                let cached: BTreeSet<PatchId> = if in_store {
                    BTreeSet::new()
                } else {
                    let c = wd.cache.rd();
                    ids.iter()
                        .copied()
                        .filter(|id| c.sets[l].contains_key(id))
                        .collect()
                };
                ids.par_iter()
                    .copied()
                    .filter(|&id| {
                        let stored = || match (&store, world_key) {
                            (Some(s), Some(k)) => {
                                let key = patchcache::patch_key(k, l, prm, id);
                                match s.areas().filter(|_| in_store) {
                                    Some(areas) => areas.whole(&key),
                                    None => s.contains(&key),
                                }
                            }
                            _ => false,
                        };
                        !cached.contains(&id) && !stored()
                    })
                    .collect()
            })
            .collect()
    }

    /// Rugged or high land closest to the middle of a box that has none, as an area of about its size.
    fn nearest_rugged(world: &World, bbox: &GeoBox) -> Option<NearestRugged> {
        let middle = math::from_lat_lon(
            0.5 * (bbox.lat_min + bbox.lat_max),
            0.5 * (bbox.lon_min + bbox.lon_max),
        );
        let relief = world.relief();
        let mut sampler = render::Sampler::new(world);
        let mut cells: Vec<(f64, usize)> = (0..world.mesh.len())
            .filter(|&c| render::detail_gate_possible(world, world.elevation[c], relief[c]))
            .map(|c| (math::angle(middle, world.mesh.points[c]), c))
            .collect();
        cells.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let (angle, cell) = cells
            .into_iter()
            .find(|&(_, c)| sampler.detail_gate(world.mesh.points[c]) >= 0.5)?;
        let radius = world.radius_km();
        let (w, h) = bbox.size_km(radius);
        let side = (w * h).sqrt().clamp(NEAREST_KM.0, NEAREST_KM.1);
        let (lat, lon) = math::to_lat_lon(world.mesh.points[cell]);
        let around = GeoBox::around(lat, lon, side, radius);
        Some(NearestRugged {
            bounds: [
                around.lon_min,
                around.lat_min,
                around.lon_max,
                around.lat_max,
            ],
            distance_km: angle * radius,
        })
    }

    fn area_files(&self, world_key: u64, patches: &[Vec<PatchId>]) -> Vec<String> {
        patches
            .iter()
            .enumerate()
            .flat_map(|(l, ids)| {
                let prm = self.shared.cascade.levels[l];
                ids.iter()
                    .map(move |&id| patchcache::patch_key(world_key, l, &prm, id))
            })
            .collect()
    }

    /// Where a new area of a world will keep its patches.
    pub(super) fn new_stored_area(&self, world_id: &str, world: &Arc<World>) -> Option<StoredArea> {
        let store = self.store()?;
        let wd = self.world_detail(world_id, world);
        Some(StoredArea {
            name: store.areas()?.new_area(),
            world_key: Self::world_key(&wd, world, &self.shared.cascade),
            config: Arc::new(world.config.clone()),
            time_myr: world.time_myr,
        })
    }

    /// Records a stored area and protects its patches, before anything is solved.
    pub(super) fn store_area(&self, region: &Region) -> Result<(), String> {
        let store = self.store();
        let (Some(stored), Some(areas)) = (&region.stored, store.as_ref().and_then(|s| s.areas()))
        else {
            return Ok(());
        };
        if !self.write_record(areas, region) {
            areas.release(&stored.name);
            eprintln!("The record of a high-detail area could not be saved.");
            return Err(
                "The area could not be saved. Check that the disk is not full and that the \
                 app's cache folder can be written, then try again."
                    .into(),
            );
        }
        let files = self.area_files(stored.world_key, &region.need_lists());
        areas.protect(&stored.name, files);
        Ok(())
    }

    fn write_record(&self, areas: &dyn AreaStore, region: &Region) -> bool {
        let Some(stored) = &region.stored else {
            return false;
        };
        let (status, needs) = (&region.status, region.need_lists());
        let record = AreaRecord {
            engine_version: worldcore::ENGINE_VERSION.into(),
            world_key: stored.world_key,
            config: WorldConfig::clone(&stored.config),
            time_myr: stored.time_myr,
            bounds: status.bounds,
            level: status.level,
            benefit: status.benefit,
            width_km: status.width_km,
            height_km: status.height_km,
            files: self.area_files(stored.world_key, &needs),
            patches: needs
                .iter()
                .map(|ids| ids.iter().map(|id| (id.face, id.pi, id.pj)).collect())
                .collect(),
        };
        serde_json::to_vec(&record).is_ok_and(|json| areas.write_record(&stored.name, &json))
    }

    /// Solves an area's missing patches again. Its record is written again too, as another
    /// running app may have removed both.
    fn solve_again(&self, id: u64) {
        let store = self.store();
        let Some(areas) = store.as_ref().and_then(|s| s.areas()) else {
            return;
        };
        let job = {
            let regions = self.shared.regions.lck();
            let region = regions.iter().find(|r| r.status.id == id);
            region.and_then(|r| {
                if !self.write_record(areas, r) {
                    eprintln!("The record of high-detail region {id} could not be saved.");
                }
                Some((
                    r.world.upgrade()?,
                    r.status.world_id.clone(),
                    r.status.level,
                ))
            })
        };
        if let Some((world, world_id, level)) = job {
            self.queue_region(id, &world_id, &world, level);
        }
    }

    /// The store for solving and reading patches of a world: none on hosts that only store
    /// areas while the world has no stored area.
    pub(super) fn store_for(&self, world_id: &str) -> Option<Arc<dyn PatchStore>> {
        self.store().filter(|store| {
            store.areas().is_none_or(AreaStore::persists)
                || self
                    .shared
                    .regions
                    .lck()
                    .iter()
                    .any(|r| r.stored.is_some() && r.status.world_id == world_id)
        })
    }

    /// Deletes a stored area's patches and record.
    pub(super) fn release_area(&self, area: Option<&StoredArea>) {
        if let Some(area) = area
            && let Some(store) = self.store()
            && let Some(areas) = store.areas()
        {
            areas.release(&area.name);
        }
    }

    /// Lists the areas saved by earlier sessions and protects their patches. Patches solved by
    /// another engine version are deleted; the area stays listed as outdated.
    pub(super) fn load_saved_areas(&self) {
        let Some(store) = self.store() else { return };
        let Some(areas) = store.areas() else { return };
        if let Some(times) = areas
            .read_note(TIMINGS_NOTE)
            .and_then(|json| serde_json::from_slice(&json).ok())
        {
            *self.shared.times.lck() = times;
        }
        let mut records = areas.records();
        records.sort_by(|a, b| a.0.cmp(&b.0));
        for (name, json) in records {
            let record = serde_json::from_slice::<AreaRecord>(&json).ok();
            let Some(mut record) = record.filter(AreaRecord::is_sound) else {
                eprintln!("The saved high-detail area {name} is unreadable; removing its record.");
                areas.release(&name);
                continue;
            };
            let outdated = record.engine_version != worldcore::ENGINE_VERSION;
            areas.protect(&name, std::mem::take(&mut record.files));
            if outdated {
                self.discard_area_files(areas, &name, &mut record);
            }
            self.list_saved(name, record, outdated);
        }
        store.prune();
    }

    /// Deletes an area's patches but keeps its record, so it can be generated again.
    fn discard_area_files(&self, areas: &dyn AreaStore, name: &str, record: &mut AreaRecord) {
        areas.release(name);
        record.files.clear();
        record.patches.clear();
        if let Ok(json) = serde_json::to_vec(&record) {
            areas.write_record(name, &json);
        }
    }

    fn list_saved(&self, name: String, record: AreaRecord, outdated: bool) {
        let id = self.shared.next_region.fetch_add(1, Ordering::Relaxed);
        let level = record.level.min(REGION_LEVEL);
        self.shared.regions.lck().push(Region {
            status: RegionStatus {
                id,
                world_id: String::new(),
                bounds: record.bounds,
                level,
                res_m: self.shared.cascade.levels[level].res_km * 1000.0,
                state: if outdated {
                    RegionState::Outdated
                } else {
                    RegionState::Saved
                },
                total: 0,
                done: 0,
                error: None,
                waiting: None,
                world_label: None,
                benefit: record.benefit,
                width_km: record.width_km,
                height_km: record.height_km,
                stored: true,
                stored_bytes: 0,
            },
            world: std::sync::Weak::new(),
            needs: record
                .patches
                .iter()
                .map(|ids| {
                    ids.iter()
                        .map(|&(face, pi, pj)| PatchId { face, pi, pj })
                        .collect()
                })
                .collect(),
            retried: false,
            stored: Some(StoredArea {
                name,
                world_key: record.world_key,
                config: Arc::new(record.config),
                time_myr: record.time_myr,
            }),
        });
    }

    /// Gives a world that was just opened its saved areas back; unfinished ones go on solving.
    /// Outdated ones are listed with the `finished` world of the same settings and time.
    pub fn attach_world(&self, world_id: &str, world: &Arc<World>, finished: bool) {
        let waiting = |r: &Region| {
            r.saved_area()
                .is_some_and(|s| s.is_of(&world.config, world.time_myr))
        };
        if !self.shared.regions.lck().iter().any(waiting) {
            return;
        }
        let wd = self.world_detail(world_id, world);
        let world_key = Self::world_key(&wd, world, &self.shared.cascade);
        let mut found: Vec<(u64, Vec<Vec<PatchId>>)> = Vec::new();
        for r in self.shared.regions.lck().iter_mut().filter(|r| waiting(r)) {
            let same = r.stored.as_ref().is_some_and(|s| s.world_key == world_key);
            let outdated = r.status.state == RegionState::Outdated;
            let belongs = if outdated { finished } else { same };
            if !belongs {
                continue;
            }
            r.status.world_id = world_id.to_string();
            r.world = Arc::downgrade(world);
            if !outdated {
                r.status.state = RegionState::Queued;
                r.status.total = r.needs.iter().map(BTreeSet::len).sum();
                r.status.done = 0;
                found.push((r.status.id, r.need_lists()));
            }
        }
        for (id, needs) in found {
            let missing: usize = self
                .missing_patches(world, &wd, &needs, true)
                .iter()
                .map(Vec::len)
                .sum();
            // The user may have paused or removed it, or closed the world, meanwhile.
            let goes_on = {
                let mut regions = self.shared.regions.lck();
                let region = regions.iter_mut().find(|r| {
                    r.status.id == id
                        && r.status.world_id == world_id
                        && matches!(r.status.state, RegionState::Queued | RegionState::Paused)
                });
                region.is_some_and(|r| {
                    r.status.done = r.status.total - missing;
                    if missing == 0 {
                        r.status.state = RegionState::Ready;
                        r.status.error = None;
                    }
                    r.status.state == RegionState::Queued
                })
            };
            if goes_on {
                self.solve_again(id);
            }
        }
        self.shared.version.fetch_add(1, Ordering::Relaxed);
    }

    /// Keeps a world's stored areas listed while the world is not open. Hosts whose areas end
    /// with the process delete them instead.
    pub(super) fn detach_world(&self, world_id: &str) {
        let Some(store) = self.store() else { return };
        let Some(areas) = store.areas() else { return };
        let mut regions = self.shared.regions.lck();
        for r in regions.iter_mut().filter(|r| r.status.world_id == world_id) {
            let Some(stored) = &r.stored else { continue };
            if !areas.persists() {
                areas.release(&stored.name);
                r.stored = None;
                continue;
            }
            r.status.world_id = String::new();
            r.world = std::sync::Weak::new();
            if r.status.state != RegionState::Outdated {
                r.status.state = RegionState::Saved;
            }
        }
    }

    /// Deletes the saved areas of worlds a deleted project finished, unless `kept` (the worlds
    /// of the projects that are left) needs them. Areas of open worlds stay.
    pub fn forget_worlds(&self, gone: &[(WorldConfig, f64)], kept: &[(WorldConfig, f64)]) {
        let ids: Vec<u64> = self
            .shared
            .regions
            .lck()
            .iter()
            .filter(|r| {
                r.saved_area().is_some_and(|s| {
                    let among = |worlds: &[(WorldConfig, f64)]| {
                        worlds.iter().any(|(config, time)| s.is_of(config, *time))
                    };
                    among(gone) && !among(kept)
                })
            })
            .map(|r| r.status.id)
            .collect();
        for id in ids {
            self.remove_region(id);
        }
    }

    /// Stops solving an area until [`DetailService::resume_region`]; its patches stay.
    pub fn pause_region(&self, id: u64) -> bool {
        self.pause_with(id, None)
    }

    pub(super) fn pause_with(&self, id: u64, why: Option<String>) -> bool {
        let paused = {
            let mut regions = self.shared.regions.lck();
            let region = regions.iter_mut().find(|r| {
                r.status.id == id
                    && matches!(r.status.state, RegionState::Queued | RegionState::Solving)
            });
            region.is_some_and(|r| {
                r.status.state = RegionState::Paused;
                r.status.error = why;
                true
            })
        };
        if paused {
            self.unqueue_region(id);
        }
        paused
    }

    /// Goes on solving a paused area.
    pub fn resume_region(&self, id: u64) -> bool {
        let job = {
            let mut regions = self.shared.regions.lck();
            let region = regions
                .iter_mut()
                .find(|r| r.status.id == id && r.status.state == RegionState::Paused);
            region.and_then(|r| {
                let world = r.world.upgrade()?;
                r.status.state = RegionState::Queued;
                r.status.error = None;
                Some((world, r.status.world_id.clone(), r.status.level))
            })
        };
        let Some((world, world_id, level)) = job else {
            return false;
        };
        self.queue_region(id, &world_id, &world, level);
        true
    }

    pub(super) fn queue_region(&self, id: u64, world_id: &str, world: &Arc<World>, level: usize) {
        let mut q = self.shared.queue.lck();
        let started = q.slots().any(|a| a.job.region == Some(id));
        if !started && !q.regions.iter().any(|j| j.region == Some(id)) {
            q.regions.push(Job {
                world_id: world_id.to_string(),
                world: Arc::downgrade(world),
                level,
                points: Vec::new(),
                ids: Vec::new(),
                region: Some(id),
            });
        }
        self.start_worker(&mut q);
        self.shared.wake.notify_one();
    }

    /// Takes an area's work off the queue and stops its batch.
    pub(super) fn unqueue_region(&self, id: u64) {
        let mut q = self.shared.queue.lck();
        q.regions.retain(|j| j.region != Some(id));
        if q.drop_started(|job| job.region == Some(id)) {
            self.shared.interrupts.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(super) fn stored_area(&self, id: u64) -> Option<StoredArea> {
        let regions = self.shared.regions.lck();
        regions
            .iter()
            .find(|r| r.status.id == id)
            .and_then(|r| r.stored.clone())
    }

    /// The work left for a stored area: its missing patches, from its middle outward, and the
    /// missing patches they are solved from.
    pub(super) fn plan_stored(
        &self,
        world: &World,
        wd: &WorldDetail,
        id: u64,
    ) -> Vec<Vec<PatchId>> {
        let Some((needs, bounds)) = self
            .shared
            .regions
            .lck()
            .iter()
            .find(|r| r.status.id == id)
            .map(|r| (r.need_lists(), r.status.bounds))
        else {
            return Vec::new();
        };
        let mut plan = self.missing_patches(world, wd, &needs, true);
        let bbox = GeoBox::from_bounds(bounds);
        let middle = math::from_lat_lon(
            0.5 * (bbox.lat_min + bbox.lat_max),
            0.5 * (bbox.lon_min + bbox.lon_max),
        );
        for (l, ids) in plan.iter_mut().enumerate() {
            let prm = &self.shared.cascade.levels[l];
            let grid = CubeGrid::new(world.radius_km(), prm.res_km);
            let core = |k: u32| (f64::from(k) + 0.5) * f64::from(prm.patch);
            ids.sort_by_cached_key(|id| {
                let p = grid.point(id.face, core(id.pi), core(id.pj));
                ((math::angle(middle, p) * 1e9) as u64, *id)
            });
        }
        plan
    }

    /// Brings the patches that `ids` are solved from into the cache. Returns whether they are
    /// all there; those that cannot be read are discarded, so the next plan solves them again.
    pub(super) fn load_parents(
        &self,
        world: &World,
        wd: &WorldDetail,
        world_key: u64,
        level: usize,
        ids: &[PatchId],
    ) -> bool {
        use crate::sync::RwLockExt;
        let Some(store) = self.store() else {
            return false;
        };
        let cascade = &self.shared.cascade;
        let parents = plan_parents(world, cascade, level, ids);
        let missing: Vec<PatchId> = {
            let c = wd.cache.rd();
            let set = &c.sets[level - 1];
            parents
                .iter()
                .copied()
                .filter(|id| !set.contains_key(id))
                .collect()
        };
        let prm = &cascade.levels[level - 1];
        let loaded: Vec<Option<Patch>> = missing
            .par_iter()
            .map(|&id| Self::load_patch(store.as_ref(), world_key, level - 1, prm, id))
            .collect();
        for (&id, _) in missing.iter().zip(&loaded).filter(|(_, p)| p.is_none()) {
            if let Some(areas) = store.areas() {
                areas.discard(&patchcache::patch_key(world_key, level - 1, prm, id));
            }
        }
        let complete = loaded.iter().all(Option::is_some);
        let now = self.tick();
        let mut c = wd.cache.wr();
        let mut stamps = wd.stamps.lck();
        for p in loaded.into_iter().flatten() {
            c.sets[level - 1].insert(p.id, Arc::new(p));
        }
        for id in parents {
            stamps.insert((level - 1, id), now);
        }
        complete
    }

    /// Patches of `level` near `points` that stored areas of the world have and the cache
    /// lacks, each with a point that needs it. Areas still being solved are included, so what
    /// the user looks at is solved first.
    pub(super) fn stored_patches_at(
        &self,
        world_id: &str,
        world: &World,
        wd: &WorldDetail,
        level: usize,
        points: &[Vec3],
    ) -> BTreeMap<PatchId, Vec3> {
        use crate::sync::RwLockExt;
        let mut wanted = BTreeMap::new();
        let prm = &self.shared.cascade.levels[level];
        let regions = self.shared.regions.lck();
        let sets: Vec<&BTreeSet<PatchId>> = regions
            .iter()
            .filter(|r| {
                r.stored.is_some()
                    && r.status.world_id == world_id
                    && matches!(
                        r.status.state,
                        RegionState::Ready | RegionState::Solving | RegionState::Queued
                    )
            })
            .filter_map(|r| r.needs.get(level))
            .collect();
        if sets.is_empty() {
            return wanted;
        }
        let c = wd.cache.rd();
        for &p in points {
            for id in patches_at(world, prm, &[p]) {
                if !c.sets[level].contains_key(&id) && sets.iter().any(|set| set.contains(&id)) {
                    wanted.entry(id).or_insert(p);
                }
            }
        }
        wanted
    }

    /// Queues the ready stored areas of a world that lost files, or have damaged ones, again.
    /// Returns how many there were.
    pub fn solve_lost_files(&self, world_id: &str) -> usize {
        let ready: Vec<_> = self
            .shared
            .regions
            .lck()
            .iter()
            .filter(|r| r.stored.is_some() && r.status.world_id == world_id)
            .filter(|r| r.status.state == RegionState::Ready)
            .filter_map(|r| Some((r.status.id, r.need_lists(), r.world.upgrade()?)))
            .collect();
        let mut lost = 0;
        for (id, needs, world) in ready {
            let wd = self.world_detail(world_id, &world);
            let missing: usize = self
                .missing_patches(&world, &wd, &needs, true)
                .iter()
                .map(Vec::len)
                .sum();
            if missing == 0 {
                continue;
            }
            eprintln!("High-detail region {id} lost {missing} files; solving them again.");
            self.with_region(id, |r| {
                r.state = RegionState::Queued;
                r.done = r.total.saturating_sub(missing);
            });
            self.solve_again(id);
            lost += 1;
        }
        lost
    }

    /// Patches of ready stored areas, for exports to load as they go: ids per level and the
    /// loader. An area that lost files is queued again and left out.
    pub(super) fn stored_for_exports(&self, world_id: &str) -> Option<StoredPatches> {
        let store = self.store()?;
        self.solve_lost_files(world_id);
        let mut ids: Vec<BTreeSet<PatchId>> = vec![BTreeSet::new(); REGION_LEVEL + 1];
        let mut key = None;
        for r in self.shared.regions.lck().iter() {
            if let Some(stored) = &r.stored
                && r.status.world_id == world_id
                && r.status.state == RegionState::Ready
            {
                key = Some(stored.world_key);
                for (all, set) in ids.iter_mut().zip(&r.needs) {
                    all.extend(set);
                }
            }
        }
        let loader: Arc<dyn PatchLoader> = Arc::new(StoreLoader {
            store,
            world_key: key?,
            levels: self.shared.cascade.levels.clone(),
            gaps: AtomicUsize::new(0),
        });
        Some((ids, loader))
    }

    /// Finest patches stored areas have a use for, by world: kept in the cache like any tile
    /// patch, and never dropped for belonging to no area.
    pub(super) fn stored_ids(
        regions: &[Region],
        world_id: &str,
        level: usize,
    ) -> BTreeSet<PatchId> {
        regions
            .iter()
            .filter(|r| r.stored.is_some() && r.status.world_id == world_id)
            .filter_map(|r| r.needs.get(level))
            .flatten()
            .copied()
            .collect()
    }

    pub(super) fn add_timing(&self, level: usize, seconds: f64, patches: u32) {
        let times = {
            let mut times = self.shared.times.lck();
            times.add(level, seconds, patches);
            times.clone()
        };
        if let Some(store) = self.store()
            && let Some(areas) = store.areas()
            && let Ok(json) = serde_json::to_vec(&times)
        {
            areas.write_note(TIMINGS_NOTE, &json);
        }
    }

    /// Bytes an area holds now: its stored patches, or what its patches take in memory.
    pub(super) fn held_bytes(&self, region: &Region) -> u64 {
        match &region.stored {
            Some(area) => self
                .store()
                .and_then(|s| s.areas().map(|areas| areas.held(&area.name)))
                .unwrap_or(0),
            None => self.memory_bytes(&region.needs),
        }
    }

    fn memory_bytes(&self, needs: &[BTreeSet<PatchId>]) -> u64 {
        needs
            .iter()
            .enumerate()
            .map(|(l, ids)| (ids.len() * patch_bytes(&self.shared.cascade, l)) as u64)
            .sum()
    }
}

#[cfg(test)]
mod stored_tests;

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicU64;

    use worldcore::detail_view::PatchSource;
    use worldcore::project::Projection;
    use worldexport::raster::{DetailReport, RasterSpec, height_rows, with_known_patches};

    use super::super::CAP_BYTES;
    use super::super::test_support::{
        box_around, cell_where, plateau_world, rugged_bounds, small_cascade, small_service, world,
    };
    use super::*;
    use crate::areafiles::{DISK_RESERVE_BYTES, MemoryStore};
    use crate::patchcache::DirStore;
    use crate::sync::RwLockExt;

    pub(super) struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("terracana-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        pub fn patches(&self) -> usize {
            files(&self.0, "tcdp").len() + files(&self.0.join("areas"), "tcdp").len()
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(super) fn files(dir: &Path, extension: &str) -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == extension))
            .collect()
    }

    pub(super) fn with_dir(dir: &TempDir, free: &Arc<AtomicU64>) -> DetailService {
        let svc = small_service();
        let free = free.clone();
        svc.set_store(Some(Arc::new(DirStore::with_free_space(
            dir.0.clone(),
            0,
            Box::new(move || free.load(Ordering::Relaxed)),
        ))));
        svc
    }

    pub(super) fn plenty() -> Arc<AtomicU64> {
        Arc::new(AtomicU64::new(u64::MAX))
    }

    pub(super) fn only(svc: &DetailService) -> RegionStatus {
        let regions = svc.status().regions;
        assert_eq!(regions.len(), 1, "{regions:?}");
        regions[0].clone()
    }

    pub(super) fn heights(
        svc: &DetailService,
        w: &World,
        bounds: [f64; 4],
    ) -> (Vec<f32>, DetailReport) {
        let [west, south, east, north] = bounds;
        let (width, height) = (300, 200);
        let (rows, _) = with_known_patches(svc.known_patches("w1"), || {
            let mut spec =
                RasterSpec::new(Projection::Equirectangular, width, height).with_crop(Some([
                    (west + 180.0) / 360.0,
                    (90.0 - north) / 180.0,
                    (east + 180.0) / 360.0,
                    (90.0 - south) / 180.0,
                ]));
            assert_eq!(spec.enable_detail(w), Some(1.0));
            let rows = height_rows(w, &spec, 0, i64::from(height));
            (rows, spec.report_detail(w).unwrap())
        });
        rows
    }

    pub(super) const KM_1: usize = 1;

    /// An area far larger than the patch cache solves, exports exactly like one held in
    /// memory, comes back after a restart, and takes its files along when it is removed.
    #[test]
    fn stored_areas_match_memory_and_outlive_the_session() {
        let w = world();
        let bounds = rugged_bounds(&w, 700.0, 0.0);
        let crop = rugged_bounds(&w, 180.0, 0.0);
        let memory = small_service();
        memory
            .generate_region_at("w1", &w, bounds, Some(KM_1))
            .unwrap();
        memory.drain();
        assert!(!only(&memory).stored);
        let expected = heights(&memory, &w, crop);
        assert!(expected.1.km.is_some(), "{:?}", expected.1);

        let dir = TempDir::new("areas");
        let svc = with_dir(&dir, &plenty());
        let cap = 40 * patch_bytes(&svc.shared.cascade, 0);
        svc.set_caps(cap, CAP_BYTES);
        let plan = svc.plan_region("w1", &w, bounds);
        let total: usize = plan.options[KM_1].patches.iter().sum();
        assert!(total > 200, "{total} patches");
        svc.generate_region_at("w1", &w, bounds, Some(KM_1))
            .unwrap();
        svc.drain();
        let ready = only(&svc);
        assert_eq!(ready.state, RegionState::Ready);
        assert!(ready.stored && ready.stored_bytes > 0);
        assert_eq!(dir.patches(), total);
        let held = svc.status().patches * patch_bytes(&svc.shared.cascade, 0);
        assert!(held <= cap, "{held} bytes in memory");
        assert_eq!(heights(&svc, &w, crop), expected);

        drop(svc);
        let svc = with_dir(&dir, &plenty());
        assert_eq!(only(&svc).state, RegionState::Saved);
        assert_eq!(dir.patches(), total, "kept over a cache cap of 0");
        svc.attach_world("w1", &w, true);
        assert_eq!(only(&svc).state, RegionState::Ready);
        assert_eq!(heights(&svc, &w, crop), expected);
        assert_eq!(svc.status().solved, 0);

        svc.release_world("w1");
        assert_eq!(only(&svc).state, RegionState::Saved);
        assert!(svc.remove_region(only(&svc).id));
        assert_eq!(dir.patches(), 0);
        assert!(files(&dir.0.join("areas"), "json").is_empty());
    }

    /// A full disk pauses an area with its patches kept; it resumes to the same result.
    #[test]
    fn a_full_disk_pauses_an_area() {
        let w = world();
        let dir = TempDir::new("full");
        let free = plenty();
        let svc = with_dir(&dir, &free);
        let bounds = rugged_bounds(&w, 500.0, 0.0);
        svc.generate_region_at("w1", &w, bounds, Some(0)).unwrap();
        for _ in 0..3 {
            svc.step_batch(usize::MAX);
        }
        let solved = only(&svc).done;
        assert!(solved > 0);
        free.store(DISK_RESERVE_BYTES + 1000, Ordering::Relaxed);
        svc.drain();
        let paused = only(&svc);
        assert_eq!(paused.state, RegionState::Paused);
        assert!(paused.error.unwrap().contains("too full"));
        assert_eq!(dir.patches(), solved);

        let refused = svc.plan_region("w1", &w, rugged_bounds(&w, 900.0, 0.0));
        assert!(refused.options.iter().all(|o| o.refused.is_some()));

        free.store(u64::MAX, Ordering::Relaxed);
        assert!(svc.resume_region(paused.id));
        svc.drain();
        let ready = only(&svc);
        assert_eq!(ready.state, RegionState::Ready);
        assert_eq!(dir.patches(), ready.total);
    }

    /// The user can pause, too; a restart goes on with an unfinished area.
    #[test]
    fn unfinished_areas_go_on_after_a_restart() {
        let w = world();
        let dir = TempDir::new("unfinished");
        let svc = with_dir(&dir, &plenty());
        svc.generate_region_at("w1", &w, rugged_bounds(&w, 500.0, 0.0), Some(0))
            .unwrap();
        svc.step_batch(usize::MAX);
        assert!(svc.pause_region(only(&svc).id));
        svc.drain();
        let done = dir.patches();
        assert!(done > 0);
        drop(svc);
        let svc = with_dir(&dir, &plenty());
        svc.attach_world("w1", &w, true);
        let listed = only(&svc);
        assert_eq!((listed.state, listed.done), (RegionState::Queued, done));
        svc.drain();
        assert_eq!(only(&svc).state, RegionState::Ready);
        assert_eq!(svc.status().solved as usize, listed.total - done);
    }

    /// Patches of another engine version are deleted, and the area asks to be made again.
    #[test]
    fn areas_of_another_version_are_outdated() {
        let w = world();
        let dir = TempDir::new("outdated");
        let svc = with_dir(&dir, &plenty());
        svc.generate_region_at("w1", &w, rugged_bounds(&w, 500.0, 0.0), Some(0))
            .unwrap();
        svc.drain();
        drop(svc);
        let record = files(&dir.0.join("areas"), "json").pop().unwrap();
        let text = std::fs::read_to_string(&record).unwrap();
        let old = text.replace(worldcore::ENGINE_VERSION, "0.0.1");
        assert_ne!(old, text);
        std::fs::write(&record, old).unwrap();
        for _ in 0..2 {
            let svc = with_dir(&dir, &plenty());
            assert_eq!(only(&svc).state, RegionState::Outdated);
            assert_eq!(dir.patches(), 0);
            svc.attach_world("w1", &w, true);
            let listed = only(&svc);
            assert_eq!(listed.state, RegionState::Outdated);
            assert_eq!(listed.world_id, "w1");
            assert!(svc.known_patches("w1").is_none());
            assert!(svc.plan_region("w1", &w, listed.bounds).refused.is_none());
        }
    }

    /// Deleting a project deletes its worlds' areas, unless another project has the world.
    #[test]
    fn areas_go_with_their_project() {
        let w = world();
        let dir = TempDir::new("project");
        let svc = with_dir(&dir, &plenty());
        svc.generate_region_at("w1", &w, rugged_bounds(&w, 500.0, 0.0), Some(0))
            .unwrap();
        svc.drain();
        let worlds = [(w.config.clone(), w.time_myr)];
        svc.forget_worlds(&worlds, &[]);
        assert_eq!(only(&svc).state, RegionState::Ready, "the world is open");
        svc.release_world("w1");
        svc.forget_worlds(&worlds, &worlds);
        assert_eq!(only(&svc).state, RegionState::Saved);
        svc.forget_worlds(&worlds, &[]);
        assert!(svc.status().regions.is_empty());
        assert_eq!(dir.patches(), 0);
    }

    /// No box is refused for its size: across the 180° meridian, at a pole, the whole planet.
    #[test]
    fn every_size_has_a_resolution() {
        let w = world();
        let dir = TempDir::new("sizes");
        let svc = with_dir(&dir, &plenty());
        for bounds in [
            [-180.0, -90.0, 180.0, 90.0],
            [150.0, -40.0, 210.0, 40.0],
            [-170.0, 40.0, 170.0, 89.9],
            [100.0, -30.0, 280.0, 50.0],
        ] {
            let plan = svc.plan_region("w1", &w, bounds);
            assert_eq!(plan.refused, None, "{bounds:?}");
            assert_eq!(plan.options.len(), REGION_LEVEL + 1);
            assert!(plan.benefit > 0.0 && plan.benefit < 1.0);
            let sizes: Vec<u64> = plan.options.iter().map(|o| o.bytes).collect();
            assert!(sizes.is_sorted(), "{sizes:?}");
        }
    }

    #[test]
    fn flat_areas_name_the_nearest_rugged_land() {
        let w = world();
        let sea = cell_where(&w, |c| w.elevation[c] < -1500.0);
        let bounds = box_around(&w, sea, 20.0);
        let plan = small_service().plan_region("w1", &w, bounds);
        assert!(plan.flat && plan.refused.is_some());
        let nearest = plan.nearest.expect("rugged or high land somewhere");
        assert!(nearest.distance_km > 20.0);
        let there = small_service().plan_region("w1", &w, nearest.bounds);
        assert!(there.benefit > 0.0 && there.refused.is_none());
    }

    /// A level plateau counts as land that high detail changes, from the plan to the surface.
    #[test]
    fn level_high_ground_is_planned_found_and_solved() {
        let w = plateau_world();
        let svc = small_service();
        let top = math::from_lat_lon(10.0, 30.0);
        for km in [20.0, 1500.0] {
            let plan = svc.plan_region("w1", &w, box_around(&w, top, km));
            assert_eq!(plan.refused, None, "{km} km");
            assert!(
                !plan.flat && plan.benefit > 0.99,
                "{} of {km} km",
                plan.benefit
            );
        }

        let low = math::from_lat_lon(-10.0, -150.0);
        let flat = svc.plan_region("w1", &w, box_around(&w, low, 400.0));
        assert!(flat.flat && flat.refused.is_some());
        let nearest = flat.nearest.expect("the plateau");
        let there = svc.plan_region("w1", &w, nearest.bounds);
        assert!(there.refused.is_none() && there.benefit > 0.3);

        let bounds = box_around(&w, top, 500.0);
        svc.generate_region_at("w1", &w, bounds, Some(0)).unwrap();
        svc.drain();
        assert_eq!(only(&svc).state, RegionState::Ready);
        let prm = small_cascade().levels[0];
        let detail = svc.world_detail("w1", &w);
        let cache = detail.cache.rd();
        let solved = PatchSource::new(&prm, Some(&cache.sets[0]));
        let mut plain = render::Sampler::new(&w);
        let mut eroded = render::Sampler::with_detail(&w, Some(&solved));
        let points = GeoBox::from_bounds(bounds).cover_points(50.0, w.radius_km());
        let changed = points
            .iter()
            .filter(|&&p| plain.elevation(p) != eroded.elevation(p))
            .count();
        assert!(
            changed * 10 > points.len() * 9,
            "{changed} of {}",
            points.len()
        );
        assert!(solved.take_missing().is_empty());
    }

    /// Without a disk, areas live compressed in memory and end with their world.
    #[test]
    fn memory_areas_end_with_their_world() {
        let w = world();
        let svc = small_service();
        svc.set_store(Some(Arc::new(MemoryStore::new(64 << 20))));
        let bounds = rugged_bounds(&w, 500.0, 0.0);
        svc.generate_region_at("w1", &w, bounds, Some(0)).unwrap();
        svc.drain();
        let ready = only(&svc);
        assert_eq!(ready.state, RegionState::Ready);
        assert!(ready.stored && ready.stored_bytes > 0);
        assert!(svc.known_patches("w1").is_some());
        svc.release_world("w1");
        assert!(svc.status().regions.is_empty());
        let areas = svc.store().unwrap();
        assert_eq!(areas.areas().unwrap().room(), 64 << 20);
    }

    /// Looking at a part of a stored area solves that part first, at the area's level.
    #[test]
    fn tiles_bring_in_stored_patches() {
        let w = world();
        let dir = TempDir::new("tiles");
        let svc = with_dir(&dir, &plenty());
        svc.set_max_level(0);
        let bounds = rugged_bounds(&w, 300.0, 0.0);
        svc.generate_region_at("w1", &w, bounds, Some(KM_1))
            .unwrap();
        let (lat, lon) = (0.5 * (bounds[1] + bounds[3]), 0.5 * (bounds[0] + bounds[2]));
        let point = math::from_lat_lon(lat, lon);
        let wd = svc.world_detail("w1", &w);
        let wanted = svc.stored_patches_at("w1", &w, &wd, KM_1, &[point]);
        assert!(!wanted.is_empty());
        svc.enqueue("w1", &w, KM_1, wanted.clone());
        let all_there = || {
            let c = wd.cache.rd();
            wanted.keys().all(|id| c.sets[KM_1].contains_key(id))
        };
        while !all_there() {
            assert!(svc.step_batch(usize::MAX), "nothing left to solve");
        }
        assert_ne!(only(&svc).state, RegionState::Ready);
    }

    #[test]
    fn measured_times_replace_the_built_in_ones() {
        let mut times = PatchTimes::default();
        assert_eq!(times.seconds(2), PATCH_SECONDS[2]);
        times.add(2, 20.0, 2);
        assert_eq!(times.seconds(2), PATCH_SECONDS[2]);
        times.add(2, 30.0, 2);
        assert_eq!(times.seconds(2), 25.0);
        assert_eq!(times.seconds(3), PATCH_SECONDS[3]);
    }
}
