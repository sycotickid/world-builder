use super::climate_input::LAPSE;
use super::tests::draft_world;
use super::*;
use crate::detail::trunks::{Q_PER_KM2, Trunks};
use crate::hydro::{Hydrology, Lake, NO_FLOW};
use crate::math::Vec3;
use crate::palette;
use crate::progress::Ctx;
use crate::render::{Layer, Sampler};
use crate::tectonics::strata::Lith;

const DESERT: f32 = 0.03;

/// A world of flat land, with the same climate and the same rock in every cell.
fn uniform_world(aridity: f32, annual_temp: f32) -> World {
    let mut world = draft_world();
    let count = world.mesh.len();
    for height in &mut world.elevation {
        *height = if *height < 0.0 { -2000.0 } else { 200.0 };
    }
    world.elevation_changed();
    let class = |land: u8, sea: u8| -> Vec<u8> {
        (0..count)
            .map(|c| if world.elevation[c] < 0.0 { sea } else { land })
            .collect()
    };
    let on_land = |value: f32, sea: f32| -> Vec<f32> {
        (0..count)
            .map(|c| if world.elevation[c] < 0.0 { sea } else { value })
            .collect()
    };
    let snowline_m = (0..count)
        .map(|c| match world.elevation[c] {
            sea if sea < 0.0 => f32::MAX,
            height => height + (annual_temp + 4.0) / LAPSE,
        })
        .collect();
    let life = Life {
        biome: class(id::XERIC_SHRUBLAND, id::OCEAN),
        koppen: class(0, KOPPEN_OCEAN),
        npp: on_land(600.0, 0.0),
        soil: on_land(0.5, 0.0),
        snowline_m,
        aridity: on_land(aridity, 0.0),
        annual_temp: on_land(annual_temp, 0.0),
    };
    world.life = Some(life);
    world.hydro = Some(Hydrology {
        flow_to: vec![NO_FLOW; count],
        discharge: vec![0.0; count],
        lake: vec![0; count],
        sediment: vec![0.0; count],
        ..Default::default()
    });
    let geology = world.geology.as_mut().unwrap();
    geology.lith_top = vec![Lith::Basement as u8; count];
    geology.lith_top_m = vec![0.0; count];
    world
}

fn life(world: &mut World) -> &mut Life {
    world.life.as_mut().unwrap()
}

fn dry_world() -> World {
    uniform_world(DESERT, 26.0)
}

/// Land cells with two rings of land around them.
fn lowlands(world: &World) -> Vec<usize> {
    let surrounded = |c: usize, inside: &dyn Fn(usize) -> bool| {
        let neighbors = world.mesh.neighbors(c);
        inside(c) && neighbors.iter().all(|&near| inside(near as usize))
    };
    let inland = |c: usize| surrounded(c, &|near| world.elevation[near] >= 0.0);
    (0..world.mesh.len())
        .filter(|&c| surrounded(c, &inland))
        .collect()
}

fn color_at(world: &World, position: Vec3) -> [f32; 3] {
    let cell = world.mesh.nearest(position, None) as usize;
    satellite_color(world, position, cell, 100.0).map(f32::from)
}

fn mean_color(world: &World, cells: &[usize]) -> [f32; 3] {
    let colors = cells.iter().map(|&c| color_at(world, world.mesh.points[c]));
    let sum = colors.fold([0.0; 3], |sum, color| {
        std::array::from_fn(|k| sum[k] + color[k])
    });
    sum.map(|total| total / cells.len() as f32)
}

fn brightness(color: [f32; 3]) -> f32 {
    color.iter().sum::<f32>() / 3.0
}

fn greenness(color: [f32; 3]) -> f32 {
    color[1] - color[0]
}

fn largest_change(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max)
}

fn between(world: &World, from: usize, to: usize, share: f64) -> Vec3 {
    let (a, b) = (world.mesh.points[from], world.mesh.points[to]);
    math::normalize(math::add(
        math::scale(a, 1.0 - share),
        math::scale(b, share),
    ))
}

#[test]
fn no_aridity_step_shows_as_a_line() {
    let mut world = dry_world();
    let cell = lowlands(&world)[0];
    let count = world.mesh.len();
    let colors: Vec<_> = (1..=150)
        .map(|k| {
            life(&mut world).aridity = vec![k as f32 * 0.01; count];
            color_at(&world, world.mesh.points[cell])
        })
        .collect();
    for (k, pair) in colors.windows(2).enumerate() {
        let change = largest_change(pair[0], pair[1]);
        assert!(change <= 6.0, "{change} at {}", (k + 1) as f32 * 0.01);
    }
}

#[test]
fn deserts_stand_out_from_dry_grassland_as_on_earth() {
    let mut world = dry_world();
    let cells = lowlands(&world);
    let count = world.mesh.len();
    let geology = world.geology.as_mut().unwrap();
    geology.lith_top = vec![Lith::Sand as u8; count];
    geology.lith_top_m = vec![20.0; count];
    let desert = brightness(mean_color(&world, &cells));
    life(&mut world).aridity = vec![0.42; count];
    let grassland = brightness(mean_color(&world, &cells));
    assert!((140.0..175.0).contains(&desert), "{desert}");
    assert!(desert - grassland > 55.0, "{desert} against {grassland}");
}

#[test]
fn a_few_meters_of_sand_hide_the_rock() {
    let mut world = dry_world();
    let cells = lowlands(&world);
    let count = world.mesh.len();
    let mut with_sand = |meters: f32| {
        let geology = world.geology.as_mut().unwrap();
        geology.lith_top = vec![Lith::Sand as u8; count];
        geology.lith_top_m = vec![meters; count];
        brightness(mean_color(&world, &cells))
    };
    let (none, thin, thick) = (with_sand(0.0), with_sand(10.0), with_sand(500.0));
    assert!(thick - none > 15.0, "{none} to {thick}");
    assert!(thin - none > 0.75 * (thick - none), "{none} {thin} {thick}");
}

#[test]
fn steep_slopes_shed_their_sand() {
    let mut world = dry_world();
    let cells = lowlands(&world);
    let count = world.mesh.len();
    let geology = world.geology.as_mut().unwrap();
    geology.lith_top = vec![Lith::Sand as u8; count];
    geology.lith_top_m = vec![20.0; count];
    let redness = |world: &World| {
        let color = mean_color(world, &cells);
        color[0] / color[2]
    };
    let flat = redness(&world);
    for c in 0..count {
        if world.elevation[c] >= 0.0 {
            world.elevation[c] += if c % 2 == 0 { 1500.0 } else { 0.0 };
            life(&mut world).snowline_m[c] = 9000.0;
        }
    }
    world.elevation_changed();
    let steep = redness(&world);
    let geology = world.geology.as_mut().unwrap();
    geology.lith_top = vec![Lith::Basement as u8; count];
    let bare = redness(&world);
    assert!((steep - bare).abs() < 0.5 * (flat - bare).abs());
}

#[test]
fn old_shields_turn_red() {
    let mut world = dry_world();
    let cells = lowlands(&world);
    let count = world.mesh.len();
    let mut redness = |age: f32| {
        world.geology.as_mut().unwrap().crust_age = vec![age; count];
        let color = mean_color(&world, &cells);
        color[0] - color[2]
    };
    let (young, old) = (redness(500.0), redness(3000.0));
    assert!(old > young + 5.0, "{young} {old}");
    life(&mut world).aridity = vec![0.3; count];
    let mut redness = |age: f32| {
        world.geology.as_mut().unwrap().crust_age = vec![age; count];
        let color = mean_color(&world, &cells);
        color[0] - color[1]
    };
    let (young, old) = (redness(500.0), redness(3000.0));
    assert!(old > young + 5.0, "{young} {old}");
}

#[test]
fn young_lava_darkens_the_ground() {
    let mut world = dry_world();
    let cells = lowlands(&world);
    let count = world.mesh.len();
    let before = brightness(mean_color(&world, &cells));
    let geology = world.geology.as_mut().unwrap();
    geology.volcanic_m = vec![400.0; count];
    geology.volcanic_silicic = vec![0.0; count];
    geology.eruption_age_myr = vec![1.0; count];
    let after = brightness(mean_color(&world, &cells));
    assert!(before - after > 15.0, "{before} {after}");
}

#[test]
fn alluvium_covers_dark_rock() {
    let mut world = dry_world();
    let cells = lowlands(&world);
    let count = world.mesh.len();
    world.geology.as_mut().unwrap().lith_top = vec![Lith::Basalt as u8; count];
    let before = brightness(mean_color(&world, &cells));
    world.hydro.as_mut().unwrap().sediment = vec![60.0; count];
    let after = brightness(mean_color(&world, &cells));
    assert!(after - before > 25.0, "{before} {after}");
}

#[test]
fn cold_deserts_are_grayer_than_hot_ones() {
    let saturation = |annual_temp: f32| {
        let mut world = uniform_world(DESERT, annual_temp);
        let count = world.mesh.len();
        life(&mut world).snowline_m = vec![6000.0; count];
        let color = mean_color(&world, &lowlands(&world));
        color[0] - color[2]
    };
    let (hot, cold) = (saturation(26.0), saturation(3.0));
    assert!(hot - cold > 6.0, "{hot} {cold}");
}

#[test]
fn humid_land_has_rainforest_in_the_heat_and_conifers_in_the_cold() {
    let forest = |annual_temp: f32| {
        let mut world = uniform_world(2.0, annual_temp);
        let count = world.mesh.len();
        life(&mut world).snowline_m = vec![6000.0; count];
        mean_color(&world, &lowlands(&world))
    };
    let (hot, mild, cold) = (forest(26.0), forest(11.0), forest(-3.0));
    assert!(greenness(hot) > 20.0, "{hot:?}");
    assert!(
        brightness(mild) > brightness(cold) + 4.0,
        "{mild:?} {cold:?}"
    );
    assert!(cold[2] > hot[2] + 4.0, "{hot:?} {cold:?}");
}

#[test]
fn soil_moisture_varies_within_a_region() {
    let world = uniform_world(0.25, 26.0);
    let spread: Vec<f32> = lowlands(&world)
        .iter()
        .map(|&c| brightness(color_at(&world, world.mesh.points[c])))
        .collect();
    let mean = spread.iter().sum::<f32>() / spread.len() as f32;
    let variance = spread.iter().map(|b| (b - mean).powi(2)).sum::<f32>() / spread.len() as f32;
    assert!(variance.sqrt() > 2.9, "{}", variance.sqrt());
}

#[test]
fn the_tree_line_is_a_transition() {
    let mut world = uniform_world(1.0, 4.0);
    let cell = lowlands(&world)[0];
    let heights = world.elevation.clone();
    let colors: Vec<_> = (0..=100)
        .map(|k| {
            let warmest_month = 6.0 + 0.08 * k as f32;
            life(&mut world).snowline_m =
                heights.iter().map(|h| h + warmest_month / LAPSE).collect();
            color_at(&world, world.mesh.points[cell])
        })
        .collect();
    for pair in colors.windows(2) {
        assert!(largest_change(pair[0], pair[1]) <= 3.0, "{pair:?}");
    }
    assert!(largest_change(colors[0], colors[100]) > 25.0, "{colors:?}");
}

/// Triangles with one or two corners in the sea, and the edges they share with another.
fn shore_edges(world: &World) -> Vec<(usize, usize)> {
    let sea = |c: usize| world.elevation[c] < 0.0;
    let mut edges = Vec::new();
    for a in 0..world.mesh.len() {
        for &b in world.mesh.neighbors(a) {
            let b = b as usize;
            if a < b && (sea(a) != sea(b) || sea(a)) {
                let near_land = world
                    .mesh
                    .neighbors(a)
                    .iter()
                    .filter(|v| world.mesh.neighbors(b).contains(v))
                    .any(|&v| !sea(v as usize));
                if !sea(a) || !sea(b) || near_land {
                    edges.push((a, b));
                }
            }
        }
    }
    edges
}

#[test]
fn no_mesh_edge_shows_on_a_shore() {
    let mut world = dry_world();
    let count = world.mesh.len();
    for c in 0..count {
        if world.elevation[c] >= 0.0 {
            life(&mut world).aridity[c] = [0.03, 0.3, 1.5][c % 3];
        }
    }
    let step = 1e-3 * world.mesh.spacing;
    for (a, b) in shore_edges(&world).into_iter().step_by(7).take(300) {
        for share in [0.15, 0.5, 0.85] {
            let on_edge = between(&world, a, b, share);
            let across = math::normalize(math::cross(world.mesh.points[a], world.mesh.points[b]));
            let side = |sign: f64| {
                color_at(
                    &world,
                    math::normalize(math::add(on_edge, math::scale(across, sign * step))),
                )
            };
            let change = largest_change(side(1.0), side(-1.0));
            assert!(change <= 4.0, "{change} at {share} between {a} and {b}");
        }
    }
}

#[test]
fn a_shore_has_the_colors_of_its_land() {
    let world = uniform_world(1.5, 26.0);
    let sea = |c: usize| world.elevation[c] < 0.0;
    let inland = mean_color(&world, &lowlands(&world));
    let shore: Vec<[f32; 3]> = shore_edges(&world)
        .into_iter()
        .filter(|&(a, b)| sea(a) != sea(b))
        .map(|(a, b)| {
            color_at(
                &world,
                between(&world, a, b, if sea(a) { 0.2 } else { 0.8 }),
            )
        })
        .collect();
    let mean: [f32; 3] =
        std::array::from_fn(|k| shore.iter().map(|c| c[k]).sum::<f32>() / shore.len() as f32);
    assert!(largest_change(mean, inland) < 12.0, "{mean:?} {inland:?}");
}

#[test]
fn ice_in_dry_land_has_no_dark_green_ring() {
    let mut world = uniform_world(0.25, 8.0);
    let ice = lowlands(&world)[0];
    let height = world.elevation[ice];
    let around = life(&mut world);
    around.biome[ice] = id::ICE;
    around.aridity[ice] = 8.0;
    around.annual_temp[ice] = -12.0;
    around.npp[ice] = 0.0;
    around.snowline_m[ice] = height + 6.0 / LAPSE;
    let plain = uniform_world(0.25, 8.0);
    let mut ring = f32::MIN;
    for &near in world.mesh.neighbors(ice) {
        for k in 1..20 {
            let position = between(&world, ice, near as usize, f64::from(k) / 20.0);
            let light = |world: &World| brightness(color_at(world, position));
            ring = ring.max(light(&plain) - light(&world));
        }
    }
    assert!(ring < 5.0, "{ring}");
}

#[test]
fn cold_wet_cells_do_not_green_their_dry_neighbors() {
    let mut world = uniform_world(0.1, 20.0);
    let cell = lowlands(&world)[0];
    let near = world.mesh.neighbors(cell)[0] as usize;
    let middle = between(&world, cell, near, 0.5);
    life(&mut world).aridity[cell] = 1.5;
    let moist = greenness(color_at(&world, middle));
    life(&mut world).aridity[cell] = 9.0;
    let soaked = greenness(color_at(&world, middle));
    assert!(soaked < moist + 8.0, "{moist} {soaked}");
}

#[test]
fn wetlands_and_ice_show_their_own_color() {
    let mut world = uniform_world(0.6, 20.0);
    let cells = lowlands(&world);
    let count = world.mesh.len();
    let plain = mean_color(&world, &cells);
    life(&mut world).biome = vec![id::WETLAND; count];
    let wetland = mean_color(&world, &cells);
    life(&mut world).biome = vec![id::ICE; count];
    let ice = mean_color(&world, &cells);
    assert!(
        greenness(wetland) > greenness(plain) + 8.0,
        "{plain:?} {wetland:?}"
    );
    assert!(brightness(ice) > 200.0, "{ice:?}");
}

#[test]
fn a_small_salt_lake_is_a_pale_pan() {
    let mut world = dry_world();
    let cell = lowlands(&world)[0];
    let count = world.mesh.len();
    world.geology.as_mut().unwrap().lith_top = vec![Lith::Basalt as u8; count];
    let position = world.mesh.points[cell];
    let before = brightness(color_at(&world, position));
    let hydro = world.hydro.as_mut().unwrap();
    hydro.lake[cell] = 1;
    hydro.lakes = vec![Lake {
        id: 1,
        level: 0.0,
        endorheic: true,
        salt: true,
        outlet: NO_FLOW,
        area_km2: 100.0,
        center: cell as u32,
        depth_m: 1.0,
        inflow_m3s: 1.0,
        outflow_m3s: 0.0,
    }];
    let after = brightness(color_at(&world, position));
    assert!(after - before > 30.0, "{before} {after}");
}

#[test]
fn solved_relief_does_not_repaint_the_vegetation() {
    let world = uniform_world(0.6, 20.0);
    for &cell in lowlands(&world).iter().take(40) {
        let position = world.mesh.points[cell];
        let at = |height: f32| satellite_color(&world, position, cell, height).map(f32::from);
        let change = largest_change(at(150.0), at(450.0));
        assert!(change <= 2.0, "{change}");
    }
}

/// A river through the lowland with sharp bends, and the cells it runs through.
fn winding_river(world: &mut World, discharge: f32) -> Vec<usize> {
    let inside = lowlands(world);
    let free = |path: &[usize], c: usize| {
        inside.contains(&c)
            && path
                .iter()
                .rev()
                .skip(1)
                .all(|&p| !world.mesh.neighbors(p).contains(&(c as u32)) && p != c)
    };
    let turn = |path: &[usize], c: usize| {
        let points = &world.mesh.points;
        let (last, before) = (path[path.len() - 1], path[path.len() - 2]);
        let (out, back) = (
            math::normalize(math::sub(points[c], points[last])),
            math::normalize(math::sub(points[before], points[last])),
        );
        math::dot(out, back)
    };
    let path = inside
        .iter()
        .filter_map(|&start| {
            let first = world.mesh.neighbors(start)[0] as usize;
            let mut path = vec![start, first];
            while path.len() < 7 {
                let last = path[path.len() - 1];
                let next = world
                    .mesh
                    .neighbors(last)
                    .iter()
                    .map(|&v| v as usize)
                    .filter(|&c| free(&path, c))
                    .max_by(|&a, &b| turn(&path, a).total_cmp(&turn(&path, b)))?;
                path.push(next);
            }
            Some(path)
        })
        .next()
        .expect("a lowland wide enough for a river");
    let hydro = world.hydro.as_mut().unwrap();
    for pair in path.windows(2) {
        hydro.flow_to[pair[0]] = pair[1] as u32;
        hydro.discharge[pair[0]] = discharge;
    }
    path
}

fn is_green(world: &World, position: Vec3) -> bool {
    greenness(color_at(world, position)) > -12.0
}

#[test]
fn river_banks_follow_the_course_of_the_drawn_river() {
    let mut world = dry_world();
    let path = winding_river(&mut world, 5000.0);
    let count = world.mesh.len();
    let hydro = world.hydro.as_ref().unwrap();
    let area_m2: Vec<f64> = hydro
        .discharge
        .iter()
        .map(|&q| f64::from(q) / Q_PER_KM2 * 1e6)
        .collect();
    let trunks = Trunks::new(&world, &area_m2, &vec![0.0; count], &vec![1.0; count]);
    let drawn: Vec<Vec3> = trunks
        .pieces
        .iter()
        .enumerate()
        .filter(|(_, piece)| path[2..5].contains(&(piece.cell as usize)))
        .flat_map(|(k, _)| trunks.polylines(k, 300.0).0)
        .collect();
    assert!(drawn.len() > 50, "{}", drawn.len());
    let green = drawn.iter().filter(|&&p| is_green(&world, p)).count();
    assert!(
        green as f64 > 0.97 * drawn.len() as f64,
        "{green} of {}",
        drawn.len()
    );
    let corners = path[2..5].iter().filter(|&&c| {
        let center = world.mesh.points[c];
        let distance = drawn
            .iter()
            .map(|&p| math::angle(p, center))
            .fold(f64::MAX, f64::min);
        distance * world.radius_km() > 15.0 && is_green(&world, center)
    });
    assert_eq!(corners.count(), 0);
}

/// Edges (km from the line between two cells) of the green belt along the river.
fn belt_edges(world: &World, path: &[usize]) -> Vec<(f64, f64)> {
    let radius_km = world.radius_km();
    let (a, b) = (world.mesh.points[path[2]], world.mesh.points[path[3]]);
    let across = math::normalize(math::cross(a, b));
    (0..40)
        .filter_map(|k| {
            let middle = between(world, path[2], path[3], 0.4 + 0.2 * f64::from(k) / 39.0);
            let mut green = (-200..=200)
                .map(|d| f64::from(d) * 0.25)
                .filter(|distance_km| {
                    let offset = math::scale(across, distance_km / radius_km);
                    is_green(world, math::normalize(math::add(middle, offset)))
                });
            let first = green.next()?;
            Some((first, green.last().unwrap_or(first)))
        })
        .collect()
}

fn spread(values: impl Iterator<Item = f64> + Clone) -> f64 {
    values.clone().fold(f64::MIN, f64::max) - values.fold(f64::MAX, f64::min)
}

/// Mean width (km) of the green belt across the river, and the spread of the widths.
fn belt_width(world: &World, path: &[usize]) -> (f64, f64) {
    let edges = belt_edges(world, path);
    if edges.is_empty() {
        return (0.0, 0.0);
    }
    let widths = edges.iter().map(|(left, right)| right - left);
    let mean = widths.clone().sum::<f64>() / widths.len() as f64;
    (mean, spread(widths))
}

#[test]
fn a_flood_plain_swings_from_bank_to_bank() {
    let mut world = dry_world();
    let path = winding_river(&mut world, 2500.0);
    let edges = belt_edges(&world, &path);
    let swing = spread(edges.iter().map(|(left, right)| 0.5 * (left + right)));
    assert!(swing > 1.5, "{swing}");
}

#[test]
fn river_banks_grow_with_the_river_and_narrow_in_valleys() {
    let width_of = |discharge: f32| {
        let mut world = dry_world();
        let path = winding_river(&mut world, discharge);
        belt_width(&world, &path)
    };
    let (small, large, huge) = (width_of(300.0), width_of(2500.0), width_of(20000.0));
    assert_eq!(small.0, 0.0);
    assert!((3.0..20.0).contains(&large.0), "{large:?}");
    assert!(huge.0 > 1.5 * large.0, "{large:?} {huge:?}");
    assert!(large.1 > 0.5, "the belt is a ribbon: {large:?}");

    let mut world = dry_world();
    let path = winding_river(&mut world, 2500.0);
    let count = world.mesh.len();
    let heights = (0..count).map(|c| {
        let on_land = world.elevation[c] >= 0.0;
        let high = on_land && !path.contains(&c);
        world.elevation[c] + if high { 900.0 } else { 0.0 }
    });
    world.elevation = heights.collect();
    world.elevation_changed();
    for &c in &path {
        life(&mut world).snowline_m[c] = 6000.0;
    }
    let gorge = belt_width(&world, &path);
    assert!(gorge.0 < 0.75 * large.0, "{large:?} {gorge:?}");
}

#[test]
fn the_inspector_names_the_class_under_the_click() {
    let mut world = draft_world();
    world.life = Some(classify(&world, &Ctx::silent()).unwrap());
    let mut sampler = Sampler::new(&world);
    let mut neighbors_class = 0;
    for k in 0..20_000 {
        let z = 1.0 - 2.0 * (f64::from(k) + 0.5) / 20_000.0;
        let lat = math::asin(z).to_degrees();
        let lon = (f64::from(k) * 137.507_764_05).rem_euclid(360.0) - 180.0;
        let position = math::from_lat_lon(lat, lon);
        let info = crate::inspect::inspect(&world, lat, lon);
        let shown = |sampler: &mut Sampler, layer: Layer| -> palette::Rgb {
            let [red, green, blue, _] = sampler.pixel(layer, position);
            [red, green, blue]
        };
        let biome = (0..id::COUNT as u8)
            .find(|&b| Some(biome_name(b)) == info.biome)
            .expect("a biome");
        assert_eq!(shown(&mut sampler, Layer::Biome), biome_color(biome));
        let koppen = (0..KOPPEN_COUNT as u8)
            .find(|&k| Some(koppen_code(k)) == info.koppen)
            .unwrap_or(KOPPEN_OCEAN);
        assert_eq!(shown(&mut sampler, Layer::Koppen), koppen_color(koppen));
        let of_cell = world.life.as_ref().unwrap().biome[info.cell as usize];
        neighbors_class += usize::from(of_cell != biome);
    }
    assert!(neighbors_class > 100, "{neighbors_class}");
}

#[test]
fn river_banks_reach_the_sea() {
    let mut world = dry_world();
    let sea = |c: usize| world.elevation[c] < 0.0;
    let (mouth, water) = (0..world.mesh.len())
        .filter(|&c| !sea(c))
        .find_map(|c| {
            let near = world.mesh.neighbors(c).iter().map(|&v| v as usize);
            near.into_iter().find(|&v| sea(v)).map(|v| (c, v))
        })
        .expect("a shore");
    let hydro = world.hydro.as_mut().unwrap();
    hydro.flow_to[mouth] = water as u32;
    hydro.discharge[mouth] = 5000.0;
    for share in [0.2, 0.45, 0.6, 0.8] {
        assert!(is_green(&world, between(&world, mouth, water, share)));
    }
}
