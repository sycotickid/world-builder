//! Minimal streaming float32 (Geo)TIFF writer.
//!
//! The layout is fixed up front (uncompressed strips directly after the 8-byte header,
//! IFD and tag arrays after the pixel data), so the file is written strictly
//! sequentially through `impl Write` with no seeking and no full-image buffer.
//! Classic TIFF limits the file to 4 GiB (enough for 32768 × 16384 float32).

use std::io::Write;

use crate::{Error, Result};

/// Geographic referencing for an equirectangular (lat/lon) raster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeoRef {
    /// Longitude / latitude of the raster's tie point: the upper-left corner of the first
    /// pixel for [`GeoRef::pixel_is_point`] = false, its centre otherwise.
    pub lon0: f64,
    pub lat0: f64,
    /// Degrees per pixel (positive).
    pub dlon: f64,
    pub dlat: f64,
    pub pixel_is_point: bool,
    /// Sphere radius in metres (written as a user-defined spherical ellipsoid).
    pub radius_m: f64,
}

impl GeoRef {
    /// ESRI world-file (`.tfw`) contents: always references pixel centres.
    pub fn world_file(&self) -> String {
        let (cx, cy) = if self.pixel_is_point {
            (self.lon0, self.lat0)
        } else {
            (self.lon0 + self.dlon * 0.5, self.lat0 - self.dlat * 0.5)
        };
        format!(
            "{:.12}\n0.0\n0.0\n{:.12}\n{:.12}\n{:.12}\n",
            self.dlon, -self.dlat, cx, cy
        )
    }
}

const SHORT: u16 = 3;
const LONG: u16 = 4;
const DOUBLE: u16 = 12;

enum Val {
    Short(Vec<u16>),
    Long(Vec<u32>),
    Double(Vec<f64>),
}

impl Val {
    fn ty(&self) -> u16 {
        match self {
            Val::Short(_) => SHORT,
            Val::Long(_) => LONG,
            Val::Double(_) => DOUBLE,
        }
    }
    fn count(&self) -> u32 {
        (match self {
            Val::Short(v) => v.len(),
            Val::Long(v) => v.len(),
            Val::Double(v) => v.len(),
        }) as u32
    }
    fn bytes(&self) -> Vec<u8> {
        let mut b = Vec::new();
        match self {
            Val::Short(v) => v.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes())),
            Val::Long(v) => v.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes())),
            Val::Double(v) => v.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes())),
        }
        b
    }
}

/// A float32 TIFF being streamed row by row.
pub struct TiffStream<W: Write> {
    w: W,
    width: u32,
    height: u32,
    rows_written: u32,
    trailer: Vec<u8>,
}

impl<W: Write> TiffStream<W> {
    pub fn new(mut w: W, width: u32, height: u32, geo: Option<GeoRef>) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::Invalid("TIFF size must be non-zero".into()));
        }
        let row_bytes = u64::from(width) * 4;
        let rows_per_strip = ((1u64 << 20) / row_bytes.max(1)).clamp(1, u64::from(height)) as u32;
        let strips = height.div_ceil(rows_per_strip);
        let data_len = row_bytes * u64::from(height);
        let ifd_off = 8 + data_len;
        // Word-align the IFD.
        let pad = (ifd_off % 2) as usize;
        let ifd_off = ifd_off + pad as u64;

        let mut offsets = Vec::with_capacity(strips as usize);
        let mut counts = Vec::with_capacity(strips as usize);
        for s in 0..strips {
            let r0 = s * rows_per_strip;
            let r1 = (r0 + rows_per_strip).min(height);
            offsets.push(8 + u64::from(r0) * row_bytes);
            counts.push(u64::from(r1 - r0) * row_bytes);
        }
        let mut tags: Vec<(u16, Val)> = vec![
            (256, Val::Long(vec![width])),
            (257, Val::Long(vec![height])),
            (258, Val::Short(vec![32])),
            (259, Val::Short(vec![1])),
            (262, Val::Short(vec![1])),
            (273, Val::Long(vec![0; strips as usize])), // patched below
            (277, Val::Short(vec![1])),
            (278, Val::Long(vec![rows_per_strip])),
            (279, Val::Long(vec![0; strips as usize])),
            (284, Val::Short(vec![1])),
            (339, Val::Short(vec![3])),
        ];
        if let Some(g) = geo {
            tags.push((33550, Val::Double(vec![g.dlon, g.dlat, 0.0])));
            tags.push((33922, Val::Double(vec![0.0, 0.0, 0.0, g.lon0, g.lat0, 0.0])));
            let user = 32767;
            #[rustfmt::skip]
            let keys: Vec<u16> = vec![
                1, 1, 0, 9,
                1024, 0, 1, 2,                                   // GTModelType = Geographic
                1025, 0, 1, if g.pixel_is_point { 2 } else { 1 }, // GTRasterType
                2048, 0, 1, user,                                // GeographicType
                2050, 0, 1, user,                                // GeogGeodeticDatum
                2051, 0, 1, 8901,                                // GeogPrimeMeridian = Greenwich
                2054, 0, 1, 9102,                                // GeogAngularUnits = degree
                2056, 0, 1, user,                                // GeogEllipsoid
                2057, 34736, 1, 0,                               // GeogSemiMajorAxis
                2058, 34736, 1, 1,                               // GeogSemiMinorAxis
            ];
            tags.push((34735, Val::Short(keys)));
            tags.push((34736, Val::Double(vec![g.radius_m, g.radius_m])));
        }
        tags.sort_by_key(|t| t.0);

        // Lay out out-of-line values after the IFD.
        let n = tags.len() as u64;
        let ifd_len = 2 + n * 12 + 4;
        let extra_start = ifd_off + ifd_len;
        let end = |tags: &[(u16, Val)]| -> u64 {
            let mut e = extra_start;
            for (_, v) in tags {
                let len = v.bytes().len() as u64;
                if len > 4 {
                    e += len + (len % 2);
                }
            }
            e
        };
        if end(&tags) > u64::from(u32::MAX) {
            return Err(Error::Invalid(
                "GeoTIFF larger than 4 GiB; use the RAW R32 format instead".into(),
            ));
        }
        for (tag, v) in tags.iter_mut() {
            match tag {
                273 => *v = Val::Long(offsets.iter().map(|&o| o as u32).collect()),
                279 => *v = Val::Long(counts.iter().map(|&c| c as u32).collect()),
                _ => {}
            }
        }

        let mut ifd = Vec::new();
        let mut extra = Vec::new();
        ifd.extend_from_slice(&(n as u16).to_le_bytes());
        for (tag, v) in &tags {
            let b = v.bytes();
            ifd.extend_from_slice(&tag.to_le_bytes());
            ifd.extend_from_slice(&v.ty().to_le_bytes());
            ifd.extend_from_slice(&v.count().to_le_bytes());
            if b.len() <= 4 {
                let mut inl = [0u8; 4];
                inl[..b.len()].copy_from_slice(&b);
                ifd.extend_from_slice(&inl);
            } else {
                let off = extra_start + extra.len() as u64;
                ifd.extend_from_slice(&(off as u32).to_le_bytes());
                extra.extend_from_slice(&b);
                if b.len() % 2 == 1 {
                    extra.push(0);
                }
            }
        }
        ifd.extend_from_slice(&0u32.to_le_bytes());

        let mut trailer = vec![0u8; pad];
        trailer.extend_from_slice(&ifd);
        trailer.extend_from_slice(&extra);

        w.write_all(b"II")?;
        w.write_all(&42u16.to_le_bytes())?;
        w.write_all(&(ifd_off as u32).to_le_bytes())?;
        Ok(Self {
            w,
            width,
            height,
            rows_written: 0,
            trailer,
        })
    }

    /// Writes whole rows of float32 samples.
    pub fn write_rows(&mut self, vals: &[f32]) -> Result<()> {
        let rows = vals.len() / self.width.max(1) as usize;
        if rows * self.width as usize != vals.len()
            || self.rows_written as usize + rows > self.height as usize
        {
            return Err(Error::Invalid(
                "TIFF row data does not match the image size".into(),
            ));
        }
        let mut buf = Vec::with_capacity(vals.len() * 4);
        for v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        self.w.write_all(&buf)?;
        self.rows_written += rows as u32;
        Ok(())
    }

    pub fn finish(mut self) -> Result<W> {
        if self.rows_written != self.height {
            return Err(Error::Invalid(
                "TIFF finished before all rows were written".into(),
            ));
        }
        self.w.write_all(&self.trailer)?;
        self.w.flush()?;
        Ok(self.w)
    }
}
