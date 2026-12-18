//! GeoJSON (RFC 7946) FeatureCollection writer. Input coordinates are `[lat, lon]`;
//! output positions are `[lon, lat]` rounded to 1e-6° (≈ 0.1 m) for compact, stable files.

use std::io::Write;

use serde_json::{Map, Value, json};
use worldcore::vector::{Polyline, Ring};

use crate::Result;
use crate::features::Label;

#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    Point([f64; 2]),
    LineString(Vec<[f64; 2]>),
    MultiLineString(Vec<Vec<[f64; 2]>>),
    /// `[exterior, holes…]`, rings without the repeated closing point.
    Polygon(Vec<Vec<[f64; 2]>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub geometry: Geometry,
    pub properties: Map<String, Value>,
}

fn r6(v: f64) -> f64 {
    let r = (v * 1e6).round() / 1e6;
    if r == 0.0 { 0.0 } else { r }
}

fn pos(p: [f64; 2]) -> Value {
    json!([r6(p[1]), r6(p[0])])
}

fn line(points: &[[f64; 2]], close: bool) -> Value {
    let mut v: Vec<Value> = points.iter().map(|&p| pos(p)).collect();
    if close && !points.is_empty() {
        v.push(pos(points[0]));
    }
    Value::Array(v)
}

impl Geometry {
    pub fn to_json(&self) -> Value {
        match self {
            Geometry::Point(p) => json!({"type": "Point", "coordinates": pos(*p)}),
            Geometry::LineString(l) => json!({"type": "LineString", "coordinates": line(l, false)}),
            Geometry::MultiLineString(ls) => json!({
                "type": "MultiLineString",
                "coordinates": ls.iter().map(|l| line(l, false)).collect::<Vec<_>>()
            }),
            Geometry::Polygon(rings) => json!({
                "type": "Polygon",
                "coordinates": rings.iter().map(|r| line(r, true)).collect::<Vec<_>>()
            }),
        }
    }
}

impl Feature {
    pub fn new(geometry: Geometry, properties: Value) -> Self {
        let properties = match properties {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        Self {
            geometry,
            properties,
        }
    }

    /// A polyline as a LineString (closed lines repeat their first point).
    pub fn from_polyline(l: &Polyline, properties: Value) -> Self {
        let mut pts = l.points.clone();
        if l.closed && !pts.is_empty() {
            pts.push(pts[0]);
        }
        Self::new(Geometry::LineString(pts), properties)
    }

    pub fn from_polygon(rings: &[Ring], properties: Value) -> Self {
        Self::new(
            Geometry::Polygon(rings.iter().map(|r| r.points.clone()).collect()),
            properties,
        )
    }

    pub fn from_label(l: &Label) -> Self {
        Self::new(
            Geometry::Point([l.lat, l.lon]),
            json!({"name": l.text, "kind": l.kind}),
        )
    }

    pub fn to_json(&self) -> Value {
        json!({
            "type": "Feature",
            "geometry": self.geometry.to_json(),
            "properties": Value::Object(self.properties.clone()),
        })
    }
}

/// Streams a FeatureCollection, one feature per line.
pub fn write_feature_collection<W: Write>(mut w: W, features: &[Feature]) -> Result<()> {
    w.write_all(b"{\"type\":\"FeatureCollection\",\"features\":[\n")?;
    for (i, f) in features.iter().enumerate() {
        if i > 0 {
            w.write_all(b",\n")?;
        }
        serde_json::to_writer(&mut w, &f.to_json())?;
    }
    w.write_all(b"\n]}\n")?;
    w.flush()?;
    Ok(())
}
