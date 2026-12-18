//! Per-cell data-field CSV export.

use std::io::Write;

use worldcore::math;
use worldcore::mesh::SphereMesh;

use crate::{Error, Progress, Result};

/// Writes `cell,lat,lon,<field…>` rows for every mesh cell. Field values use Rust's
/// shortest round-trip float formatting (deterministic); non-finite values are empty.
pub fn write_csv<W: Write>(
    mut w: W,
    mesh: &SphereMesh,
    fields: &[(&str, &[f32])],
    progress: Progress,
) -> Result<()> {
    for (name, f) in fields {
        if f.len() != mesh.len() {
            return Err(Error::Invalid(format!(
                "field `{name}` has {} values for {} cells",
                f.len(),
                mesh.len()
            )));
        }
        if name.contains([',', '"', '\n']) {
            return Err(Error::Invalid(format!("field name `{name}` needs quoting")));
        }
    }
    let mut line = String::from("cell,lat,lon");
    for (name, _) in fields {
        line.push(',');
        line.push_str(name);
    }
    line.push('\n');
    w.write_all(line.as_bytes())?;
    let n = mesh.len();
    let mut buf = String::with_capacity(1 << 16);
    for c in 0..n {
        let (lat, lon) = math::to_lat_lon(mesh.points[c]);
        use std::fmt::Write as _;
        let _ = write!(buf, "{c},{lat:.6},{lon:.6}");
        for (_, f) in fields {
            let v = f[c];
            if v.is_finite() {
                let _ = write!(buf, ",{v}");
            } else {
                buf.push(',');
            }
        }
        buf.push('\n');
        if buf.len() > (1 << 16) - 256 {
            w.write_all(buf.as_bytes())?;
            buf.clear();
            progress(c as f64 / n as f64);
        }
    }
    w.write_all(buf.as_bytes())?;
    w.flush()?;
    progress(1.0);
    Ok(())
}
