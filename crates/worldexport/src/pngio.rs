//! Streaming PNG output (no timestamps or other varying metadata).

use std::io::Write;

use crate::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngKind {
    Rgba8,
    Rgb8,
    Gray8,
    /// 16-bit grayscale; samples are given as `u16` and written big-endian.
    Gray16,
}

/// Row sink handed to the closure of [`png_stream`].
pub struct PngSink<'a, W: Write> {
    stream: png::StreamWriter<'a, W>,
}

impl<W: Write> PngSink<'_, W> {
    /// Writes raw row bytes (any whole number of rows).
    pub fn write_rows(&mut self, bytes: &[u8]) -> Result<()> {
        self.stream.write_all(bytes)?;
        Ok(())
    }

    /// Writes 16-bit samples (converted to PNG big-endian order).
    pub fn write_rows_u16(&mut self, vals: &[u16]) -> Result<()> {
        let mut buf = Vec::with_capacity(vals.len() * 2);
        for v in vals {
            buf.extend_from_slice(&v.to_be_bytes());
        }
        self.write_rows(&buf)
    }
}

/// Writes a PNG whose rows are produced incrementally by `f`.
pub fn png_stream<W: Write, R>(
    mut w: W,
    width: u32,
    height: u32,
    kind: PngKind,
    f: impl FnOnce(&mut PngSink<'_, &mut W>) -> Result<R>,
) -> Result<R> {
    // The encoder writes through `&mut w` so the underlying writer can be flushed (and
    // its errors reported) once the image is complete (HOST-11).
    let mut enc = png::Encoder::new(&mut w, width, height);
    let (ct, bd) = match kind {
        PngKind::Rgba8 => (png::ColorType::Rgba, png::BitDepth::Eight),
        PngKind::Rgb8 => (png::ColorType::Rgb, png::BitDepth::Eight),
        PngKind::Gray8 => (png::ColorType::Grayscale, png::BitDepth::Eight),
        PngKind::Gray16 => (png::ColorType::Grayscale, png::BitDepth::Sixteen),
    };
    enc.set_color(ct);
    enc.set_depth(bd);
    enc.set_compression(png::Compression::Fast);
    let mut writer = enc.write_header()?;
    let r = {
        let mut sink = PngSink {
            stream: writer.stream_writer_with_size(1 << 18)?,
        };
        let r = f(&mut sink)?;
        sink.stream.finish()?;
        r
    };
    writer.finish()?;
    w.flush()?;
    Ok(r)
}

/// Encodes a whole image held in memory.
pub fn encode(width: u32, height: u32, kind: PngKind, data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    png_stream(&mut out, width, height, kind, |s| s.write_rows(data))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Accepts writes but fails when flushed, like a buffered file on a full disk.
    struct FailOnFlush(Vec<u8>);

    impl Write for FailOnFlush {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::other("disk full"))
        }
    }

    /// The final flush of a streamed PNG is part of the export: its error is returned
    /// instead of being swallowed when the writer is dropped (HOST-11).
    #[test]
    fn png_stream_propagates_flush_errors() {
        let rows = vec![0u8; 4 * 4 * 4];
        let r = png_stream(FailOnFlush(Vec::new()), 4, 4, PngKind::Rgba8, |s| {
            s.write_rows(&rows)
        });
        assert!(r.is_err(), "flush error was swallowed");
        assert!(encode(4, 4, PngKind::Rgba8, &rows).is_ok());
    }
}
