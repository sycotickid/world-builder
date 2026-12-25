//! Minimal Mapbox Vector Tile (MVT 2.1) encoder: line features with scalar properties, one
//! layer per tile. Enough for the detail river tiles (`crate::detail`), no dependencies.

use worldcore::tile::TileGrid;

pub const EXTENT: u32 = 4096;

/// A property value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
}

pub struct LineFeature {
    /// `[lon, lat]` degrees.
    pub lonlat: Vec<[f64; 2]>,
    pub props: Vec<(&'static str, Value)>,
}

fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn key(out: &mut Vec<u8>, field: u32, wire: u32) {
    varint(out, u64::from((field << 3) | wire));
}

fn bytes_field(out: &mut Vec<u8>, field: u32, b: &[u8]) {
    key(out, field, 2);
    varint(out, b.len() as u64);
    out.extend_from_slice(b);
}

fn zigzag(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

/// Tile-local integer coordinates of `[lon, lat]` for tile `(z, x, y)` of `grid`.
fn project(grid: TileGrid, z: u8, x: u32, y: u32, ll: [f64; 2]) -> (i64, i64) {
    let n = f64::from(1u32 << z);
    let fx = (ll[0] + 180.0) / 360.0 * n - f64::from(x);
    let fy = grid.lat_row(ll[1], z) - f64::from(y);
    let e = f64::from(EXTENT);
    ((fx * e).round() as i64, (fy * e).round() as i64)
}

/// Encodes one layer of line features as an MVT tile.
pub fn encode_lines(
    layer: &str,
    grid: TileGrid,
    z: u8,
    x: u32,
    y: u32,
    feats: &[LineFeature],
) -> Vec<u8> {
    let mut keys: Vec<&str> = Vec::new();
    let mut values: Vec<Value> = Vec::new();
    // Value interning by (tag, bits): a linear search was O(F²) on low-zoom river tiles
    // with mostly-unique discharges (HOST-39). Insertion order (and so the bytes) is kept.
    let mut value_index: std::collections::HashMap<(u8, u64), usize> =
        std::collections::HashMap::new();
    let mut lay = Vec::new();
    key(&mut lay, 15, 0);
    varint(&mut lay, 2);
    bytes_field(&mut lay, 1, layer.as_bytes());
    for f in feats {
        // Geometry: MoveTo(1) + LineTo(n), deltas zig-zag encoded; drop repeated points.
        let mut pts: Vec<(i64, i64)> = Vec::with_capacity(f.lonlat.len());
        for &ll in &f.lonlat {
            let p = project(grid, z, x, y, ll);
            if pts.last() != Some(&p) {
                pts.push(p);
            }
        }
        if pts.len() < 2 {
            continue;
        }
        let mut geom: Vec<u32> = Vec::with_capacity(pts.len() * 2 + 2);
        let (mut cx, mut cy) = (0i64, 0i64);
        for (k, &(px, py)) in pts.iter().enumerate() {
            if k == 0 {
                geom.push(1 | (1 << 3));
            } else if k == 1 {
                geom.push(2 | (((pts.len() - 1) as u32) << 3));
            }
            geom.push(zigzag(px - cx) as u32);
            geom.push(zigzag(py - cy) as u32);
            (cx, cy) = (px, py);
        }
        let mut tags: Vec<u32> = Vec::new();
        for (k, v) in &f.props {
            let ki = keys.iter().position(|x| x == k).unwrap_or_else(|| {
                keys.push(k);
                keys.len() - 1
            });
            let vk = match v {
                Value::Int(i) => (0u8, *i as u64),
                // -0.0 == 0.0 as before (PartialEq semantics).
                Value::Float(f) => (1, if *f == 0.0 { 0 } else { f.to_bits() }),
                Value::Bool(b) => (2, u64::from(*b)),
            };
            let vi = *value_index.entry(vk).or_insert_with(|| {
                values.push(v.clone());
                values.len() - 1
            });
            tags.push(ki as u32);
            tags.push(vi as u32);
        }
        let mut feat = Vec::new();
        let mut packed = Vec::new();
        for t in tags {
            varint(&mut packed, u64::from(t));
        }
        bytes_field(&mut feat, 2, &packed);
        key(&mut feat, 3, 0);
        varint(&mut feat, 2); // LINESTRING
        packed.clear();
        for g in geom {
            varint(&mut packed, u64::from(g));
        }
        bytes_field(&mut feat, 4, &packed);
        bytes_field(&mut lay, 2, &feat);
    }
    for k in &keys {
        bytes_field(&mut lay, 3, k.as_bytes());
    }
    for v in &values {
        let mut vb = Vec::new();
        match *v {
            Value::Int(i) => {
                key(&mut vb, 6, 0);
                varint(&mut vb, zigzag(i));
            }
            Value::Float(d) => {
                key(&mut vb, 3, 1);
                vb.extend_from_slice(&d.to_le_bytes());
            }
            Value::Bool(b) => {
                key(&mut vb, 7, 0);
                varint(&mut vb, u64::from(b));
            }
        }
        bytes_field(&mut lay, 4, &vb);
    }
    key(&mut lay, 5, 0);
    varint(&mut lay, u64::from(EXTENT));
    let mut tile = Vec::new();
    bytes_field(&mut tile, 3, &lay);
    tile
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_a_line() {
        let f = LineFeature {
            lonlat: vec![[-170.0, 80.0], [-100.0, 10.0]],
            props: vec![("order", Value::Int(3)), ("detail", Value::Bool(true))],
        };
        let t = encode_lines("rivers", TileGrid::Mercator, 0, 0, 0, &[f]);
        // Tile.layers (field 3, length-delimited), then the layer's version 2.
        assert_eq!(t[0], 0x1a);
        assert!(t.windows(6).any(|w| w == b"rivers"));
        assert!(t.windows(5).any(|w| w == b"order"));
        assert_eq!(zigzag(-1), 1);
        assert_eq!(zigzag(1), 2);
        assert_eq!(project(TileGrid::Mercator, 1, 1, 1, [0.0, 0.0]), (0, 0));
        let e = i64::from(EXTENT);
        let equirect = |ll| project(TileGrid::Equirectangular, 2, 1, 1, ll);
        assert_eq!(equirect([-90.0, 90.0]), (0, 0), "the pole is the row's top");
        assert_eq!(equirect([0.0, 0.0]), (e, e));
    }
}
