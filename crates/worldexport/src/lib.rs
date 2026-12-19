//! Terraforge export encoders (SPEC §8).
//!
//! Every writer streams into an `impl std::io::Write` and works in fixed row chunks, so
//! very large rasters (e.g. 32768 × 16384) never need a full-image buffer unless the format
//! itself forces one. Output bytes are a pure function of the world and the options:
//! sampling is parallel but order-preserving, projections use `worldcore::math`, and
//! container metadata (PNG, TIFF, ZIP) carries no timestamps.
//!
//! The high-level entry point is [`run_export`] with an [`ExportRequest`]; the individual
//! encoders are public for direct use.

#![deny(clippy::disallowed_methods)]

pub mod book;
pub mod csv;
pub mod features;
pub mod geojson;
pub mod heightmap;
pub mod maps;
pub mod output;
pub mod pdf;
pub mod pngio;
pub mod raster;
pub mod request;
pub mod svg;
pub mod tiff;
pub mod tiles;

pub use output::{OutFile, Output, with_cancel};
pub use raster::{RasterSpec, Registration, render_projected};
pub use request::{ExportKind, ExportRequest, run_export, run_export_to};

use std::fmt;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Png(png::EncodingError),
    Zip(zip::result::ZipError),
    Json(serde_json::Error),
    Invalid(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::Png(e) => write!(f, "PNG encoding error: {e}"),
            Error::Zip(e) => write!(f, "ZIP error: {e}"),
            Error::Json(e) => write!(f, "JSON error: {e}"),
            Error::Invalid(s) => write!(f, "invalid export request: {s}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
impl From<png::EncodingError> for Error {
    fn from(e: png::EncodingError) -> Self {
        Error::Png(e)
    }
}
impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Zip(e)
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Progress callback, called with a fraction in `[0, 1]`.
pub type Progress<'a> = &'a dyn Fn(f64);

/// A progress callback that ignores updates.
pub fn no_progress(_: f64) {}
