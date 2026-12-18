//! Vector kinds produced by the climate and population stages.

use worldcore::world::World;

pub fn vectors(_world: &World, _name: &str, _arg: Option<&str>) -> Result<Option<String>, String> {
    Ok(None)
}

/// Sub-solar point (lat, lon) for a day of year and UTC hour.
pub fn subsolar(world: &World, day_of_year: f64, hour_utc: f64) -> (f64, f64) {
    let tilt = world.config.planet.axial_tilt_deg;
    let decl =
        tilt * worldcore::math::sin(2.0 * worldcore::math::PI * (day_of_year - 81.0) / 365.25);
    let lon = (12.0 - hour_utc) * 15.0;
    (decl, (lon + 540.0).rem_euclid(360.0) - 180.0)
}

/// Solar azimuth (clockwise from north) and elevation, degrees, seen from (lat, lon).
pub fn sun_az_el(slat: f64, slon: f64, lat: f64, lon: f64) -> (f64, f64) {
    use worldcore::math;
    let s = math::from_lat_lon(slat, slon);
    let p = math::from_lat_lon(lat, lon);
    let (east, north) = math::tangent_basis(p);
    let el = math::asin(math::dot(s, p).clamp(-1.0, 1.0)).to_degrees();
    let az = math::atan2(math::dot(s, east), math::dot(s, north))
        .to_degrees()
        .rem_euclid(360.0);
    (az, el)
}

pub fn chronicle(_world: &World) -> Option<String> {
    None
}
