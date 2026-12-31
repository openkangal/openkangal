// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values on ports, their types and the one conversion table
//! (docs/design/artisan-core.md §3).
//!
//! Lengths are millimetres and angles radians, as everywhere in OpenKangal.
//! The type list is open: curves, surfaces, bodies, fields and meshes are
//! [`Value::Geometry`] (artisan-core.md §12, §20).
//!
//! Geometry is opaque here: this crate knows nothing of the kernel. A host
//! (kangal-core) puts its own objects behind [`GeometryData`] and gets them
//! back with [`Geometry::downcast`]; the engine only needs their kind, a
//! content hash (cache keys), a summary and a box (previews).

use crate::hash::Fnv;
use glam::DVec3;
use serde::{Deserialize, Serialize, Serializer};
use std::any::Any;
use std::fmt;
use std::sync::Arc;

/// A plane: its origin and two perpendicular unit axes; the normal is
/// `x × y`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub origin: DVec3,
    pub x: DVec3,
    pub y: DVec3,
}

impl Plane {
    /// The XY plane through `origin`.
    pub fn xy(origin: DVec3) -> Plane {
        Plane {
            origin,
            x: DVec3::X,
            y: DVec3::Y,
        }
    }

    pub fn normal(&self) -> DVec3 {
        self.x.cross(self.y)
    }

    /// The plane through `origin` with unit normal along `normal`; its x
    /// axis is the world axis least along the normal, made perpendicular
    /// (the same plane for the same input, always). None for a zero normal.
    pub fn from_normal(origin: DVec3, normal: DVec3) -> Option<Plane> {
        let n = normal.try_normalize()?;
        let a = n.abs();
        let seed = if a.x <= a.y && a.x <= a.z {
            DVec3::X
        } else if a.y <= a.z {
            DVec3::Y
        } else {
            DVec3::Z
        };
        let x = (seed - n * n.dot(seed)).normalize();
        Some(Plane {
            origin,
            x,
            y: n.cross(x),
        })
    }

    /// The point at `(u, v)` in the plane's axes.
    pub fn at(&self, u: f64, v: f64) -> DVec3 {
        self.origin + self.x * u + self.y * v
    }
}

/// An interval of numbers, `start` to `end` (either way round).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Domain {
    pub start: f64,
    pub end: f64,
}

impl Domain {
    pub fn length(&self) -> f64 {
        self.end - self.start
    }
}

/// What a geometry value is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GeometryKind {
    /// A wire: one or more curves.
    Curve,
    /// A sheet: one or more faces without volume.
    Surface,
    /// A solid.
    Body,
    /// A number at every place: a texture or a size (artisan-core.md §20).
    Field,
    /// Triangles.
    Mesh,
}

impl GeometryKind {
    /// Is it exact geometry: a curve, a surface or a body?
    pub fn is_exact(self) -> bool {
        !matches!(self, GeometryKind::Field | GeometryKind::Mesh)
    }

    pub fn name(self) -> &'static str {
        match self {
            GeometryKind::Curve => "curve",
            GeometryKind::Surface => "surface",
            GeometryKind::Body => "body",
            GeometryKind::Field => "field",
            GeometryKind::Mesh => "mesh",
        }
    }

    pub fn ty(self) -> ValueType {
        match self {
            GeometryKind::Curve => ValueType::Curve,
            GeometryKind::Surface => ValueType::Surface,
            GeometryKind::Body => ValueType::Body,
            GeometryKind::Field => ValueType::Field,
            GeometryKind::Mesh => ValueType::Mesh,
        }
    }
}

/// A host's geometry object behind a [`Geometry`] value. It never changes
/// once made: nodes make new ones.
pub trait GeometryData: fmt::Debug + Send + Sync + 'static {
    fn kind(&self) -> GeometryKind;
    /// A hash of the exact content: equal content, equal hash. Cache keys
    /// are made of it (the Merkle key holds geometry identity).
    fn content_hash(&self) -> u64;
    /// One line for previews and agents ("body: 1 lump, 7 faces, 12000 mm3").
    fn summary(&self) -> String;
    /// A box around it (previews), when it has one.
    fn bounds(&self) -> Option<(DVec3, DVec3)>;
    /// Is every coordinate finite?
    fn is_finite(&self) -> bool;
    fn as_any(&self) -> &dyn Any;
}

/// A curve, surface or body on a wire: shared, never copied. Two values are
/// equal when their kinds and content hashes are.
#[derive(Clone)]
pub struct Geometry(Arc<dyn GeometryData>);

impl Geometry {
    pub fn new(data: impl GeometryData) -> Geometry {
        Geometry(Arc::new(data))
    }

    pub fn kind(&self) -> GeometryKind {
        self.0.kind()
    }

    pub fn content_hash(&self) -> u64 {
        self.0.content_hash()
    }

    pub fn summary(&self) -> String {
        self.0.summary()
    }

    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        self.0.bounds()
    }

    pub fn is_finite(&self) -> bool {
        self.0.is_finite()
    }

    /// The host's object, when it is a `T`.
    pub fn downcast<T: 'static>(&self) -> Option<&T> {
        self.0.as_any().downcast_ref::<T>()
    }
}

impl PartialEq for Geometry {
    fn eq(&self, other: &Self) -> bool {
        self.kind() == other.kind() && self.content_hash() == other.content_hash()
    }
}

impl fmt::Debug for Geometry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Geometry({})", self.summary())
    }
}

/// A geometry value is written as its summary (results for agents); it is
/// never read back: geometry is made by nodes, never typed in or stored.
fn write_geometry<S: Serializer>(g: &Geometry, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&g.summary())
}

/// A result the host keeps because it is too large for a wire, such as the
/// temperatures of a study at all its nodes: the wire says which one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Handle {
    /// What it came out of, in the words of the host.
    pub of: String,
    /// Which of its results.
    pub what: String,
    /// The same only for the same result.
    pub stamp: u64,
    /// Which one of the states the host computed under this stamp, from 0.
    #[serde(default, skip_serializing_if = "is_first")]
    pub state: u32,
}

fn is_first(state: &u32) -> bool {
    *state == 0
}

impl Handle {
    /// A number of its own for the result of state `state` under `stamp`;
    /// of the first one it is the stamp.
    pub fn key_of(stamp: u64, state: u32) -> u64 {
        if state == 0 {
            return stamp;
        }
        let mut h = Fnv::new();
        h.u64(stamp);
        h.u64(u64::from(state));
        h.finish()
    }

    pub fn key(&self) -> u64 {
        Handle::key_of(self.stamp, self.state)
    }
}

/// One value on a port.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Number(f64),
    Integer(i64),
    Bool(bool),
    Text(String),
    Point(DVec3),
    Vector(DVec3),
    Plane(Plane),
    Domain(Domain),
    /// A curve, surface or body (made by a node, or read from the part).
    #[serde(serialize_with = "write_geometry", skip_deserializing)]
    Geometry(Geometry),
    /// A result the host keeps. Stored with a graph, unlike geometry.
    Handle(Handle),
}

/// The type of a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueType {
    Number,
    Integer,
    Bool,
    Text,
    Point,
    Vector,
    Plane,
    Domain,
    /// Any value as it is (list and tree nodes).
    Any,
    /// A wire of curves (geometry).
    Curve,
    /// A sheet of faces (geometry).
    Surface,
    /// A solid (geometry).
    Body,
    /// A curve, a surface or a body.
    Geometry,
    /// A number at every place; a body stands for the distance from its
    /// surface.
    Field,
    /// Triangles.
    Mesh,
    /// A result the host keeps.
    Handle,
}

impl ValueType {
    pub const ALL: [ValueType; 16] = [
        ValueType::Number,
        ValueType::Integer,
        ValueType::Bool,
        ValueType::Text,
        ValueType::Point,
        ValueType::Vector,
        ValueType::Plane,
        ValueType::Domain,
        ValueType::Any,
        ValueType::Curve,
        ValueType::Surface,
        ValueType::Body,
        ValueType::Geometry,
        ValueType::Field,
        ValueType::Mesh,
        ValueType::Handle,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ValueType::Number => "number",
            ValueType::Integer => "integer",
            ValueType::Bool => "bool",
            ValueType::Text => "text",
            ValueType::Point => "point",
            ValueType::Vector => "vector",
            ValueType::Plane => "plane",
            ValueType::Domain => "domain",
            ValueType::Any => "any",
            ValueType::Curve => "curve",
            ValueType::Surface => "surface",
            ValueType::Body => "body",
            ValueType::Geometry => "geometry",
            ValueType::Field => "field",
            ValueType::Mesh => "mesh",
            ValueType::Handle => "result",
        }
    }
}

impl Value {
    pub fn ty(&self) -> ValueType {
        match self {
            Value::Number(_) => ValueType::Number,
            Value::Integer(_) => ValueType::Integer,
            Value::Bool(_) => ValueType::Bool,
            Value::Text(_) => ValueType::Text,
            Value::Point(_) => ValueType::Point,
            Value::Vector(_) => ValueType::Vector,
            Value::Plane(_) => ValueType::Plane,
            Value::Domain(_) => ValueType::Domain,
            Value::Geometry(g) => g.kind().ty(),
            Value::Handle(_) => ValueType::Handle,
        }
    }

    /// Feeds the value, bit for bit, into a cache key.
    pub fn hash(&self, h: &mut Fnv) {
        let v3 = |h: &mut Fnv, v: &DVec3| {
            h.f64(v.x);
            h.f64(v.y);
            h.f64(v.z);
        };
        match self {
            Value::Number(v) => {
                h.u64(1);
                h.f64(*v);
            }
            Value::Integer(v) => {
                h.u64(2);
                h.u64(*v as u64);
            }
            Value::Bool(v) => {
                h.u64(3);
                h.u64(u64::from(*v));
            }
            Value::Text(t) => {
                h.u64(4);
                h.str(t);
            }
            Value::Point(p) => {
                h.u64(5);
                v3(h, p);
            }
            Value::Vector(p) => {
                h.u64(6);
                v3(h, p);
            }
            Value::Plane(p) => {
                h.u64(7);
                v3(h, &p.origin);
                v3(h, &p.x);
                v3(h, &p.y);
            }
            Value::Domain(d) => {
                h.u64(8);
                h.f64(d.start);
                h.f64(d.end);
            }
            Value::Geometry(g) => {
                h.u64(9);
                h.u64(g.kind() as u64);
                h.u64(g.content_hash());
            }
            Value::Handle(r) => {
                h.u64(10);
                h.str(&r.of);
                h.str(&r.what);
                h.u64(r.key());
            }
        }
    }

    /// The geometry it holds, if it is one.
    pub fn geometry(&self) -> Option<&Geometry> {
        match self {
            Value::Geometry(g) => Some(g),
            _ => None,
        }
    }

    pub fn as_number(&self) -> Option<f64> {
        match convert(self, ValueType::Number) {
            Ok(Value::Number(v)) => Some(v),
            _ => None,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v3 = |p: &DVec3| format!("{{{}, {}, {}}}", p.x, p.y, p.z);
        match self {
            Value::Number(v) => write!(f, "{v}"),
            Value::Integer(v) => write!(f, "{v}"),
            Value::Bool(v) => write!(f, "{v}"),
            Value::Text(t) => write!(f, "{t}"),
            Value::Point(p) | Value::Vector(p) => write!(f, "{}", v3(p)),
            Value::Plane(p) => write!(f, "O{} Z{}", v3(&p.origin), v3(&p.normal())),
            Value::Domain(d) => write!(f, "{} to {}", d.start, d.end),
            Value::Geometry(g) => f.write_str(&g.summary()),
            Value::Handle(r) => write!(f, "{} of {}", r.what, r.of),
        }
    }
}

/// Can a value of type `from` become one of type `to`? (Whether a given
/// text does is only known when it is read.) A wire is refused between
/// ports for which this is false.
pub fn can_convert(from: ValueType, to: ValueType) -> bool {
    use ValueType::*;
    if to == Handle && from == Text {
        // It cannot be typed in.
        return false;
    }
    if from == to || from == Any || to == Any || from == Text || to == Text {
        return true;
    }
    matches!(
        (from, to),
        (Integer, Number)
            | (Number, Integer)
            | (Bool, Number)
            | (Bool, Integer)
            | (Number, Bool)
            | (Integer, Bool)
            | (Point, Vector)
            | (Vector, Point)
            | (Point, Plane)
            | (Plane, Point)
            | (Number, Domain)
            | (Integer, Domain)
            | (Curve, Geometry)
            | (Surface, Geometry)
            | (Body, Geometry)
            | (Geometry, Curve)
            | (Geometry, Surface)
            | (Geometry, Body)
            | (Body, Field)
            | (Geometry, Field)
    )
}

/// The conversion table (artisan-core.md §3). `Err` says why; a node
/// reports it as a warning, never a panic.
///
/// | from | to | rule |
/// |---|---|---|
/// | Integer | Number | exact |
/// | Number | Integer | rounded to the nearest; not finite or too large fails |
/// | Bool | Number, Integer | 1 or 0 |
/// | Number, Integer | Bool | not zero |
/// | Point | Vector, and back | the same coordinates |
/// | Point | Plane | the XY plane through it |
/// | Plane | Point | its origin |
/// | Number, Integer | Domain | 0 to the number |
/// | any | Text | as shown |
/// | Text | each type | read: `1.5`, `3`, `true`/`false`, `{x, y, z}` or `x,y,z`, `a to b` |
/// | Curve, Surface, Body | Geometry | as it is |
/// | Geometry | Curve, Surface, Body | as it is, when it is of that kind |
/// | Body | Field | as it is: the block reads it as the distance from its surface |
/// | Text | Curve, Surface, Body, Geometry, Field, Mesh | never (geometry is not typed in) |
/// | Text | Handle | never (a result comes from the host) |
pub fn convert(v: &Value, to: ValueType) -> Result<Value, String> {
    use ValueType as T;
    if to == T::Any || v.ty() == to {
        return Ok(v.clone());
    }
    let fail = || {
        Err(format!(
            "cannot convert {} '{}' to {}",
            v.ty().name(),
            v,
            to.name()
        ))
    };
    Ok(match (v, to) {
        (_, T::Text) => Value::Text(v.to_string()),
        (Value::Geometry(g), T::Geometry) if g.kind().is_exact() => v.clone(),
        (Value::Geometry(g), T::Field) if g.kind() == GeometryKind::Body => v.clone(),
        (Value::Integer(i), T::Number) => Value::Number(*i as f64),
        (Value::Number(x), T::Integer) => {
            let r = x.round();
            if !r.is_finite() || r.abs() > 9.0e15 {
                return fail();
            }
            Value::Integer(r as i64)
        }
        (Value::Bool(b), T::Number) => Value::Number(if *b { 1.0 } else { 0.0 }),
        (Value::Bool(b), T::Integer) => Value::Integer(i64::from(*b)),
        (Value::Number(x), T::Bool) => Value::Bool(*x != 0.0),
        (Value::Integer(i), T::Bool) => Value::Bool(*i != 0),
        (Value::Point(p), T::Vector) => Value::Vector(*p),
        (Value::Vector(p), T::Point) => Value::Point(*p),
        (Value::Point(p), T::Plane) => Value::Plane(Plane::xy(*p)),
        (Value::Plane(p), T::Point) => Value::Point(p.origin),
        (Value::Number(x), T::Domain) => Value::Domain(Domain {
            start: 0.0,
            end: *x,
        }),
        (Value::Integer(i), T::Domain) => Value::Domain(Domain {
            start: 0.0,
            end: *i as f64,
        }),
        (Value::Text(t), _) => return read_text(t, to).ok_or(()).or_else(|_| fail()),
        _ => return fail(),
    })
}

fn read_text(t: &str, to: ValueType) -> Option<Value> {
    let t = t.trim();
    let num = |s: &str| s.trim().parse::<f64>().ok().filter(|x| x.is_finite());
    let v3 = |s: &str| -> Option<DVec3> {
        let s = s.trim();
        let s = s
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .unwrap_or(s);
        let parts: Vec<f64> = s.split(',').map(num).collect::<Option<_>>()?;
        match parts[..] {
            [x, y, z] => Some(DVec3::new(x, y, z)),
            _ => None,
        }
    };
    Some(match to {
        ValueType::Number => Value::Number(num(t)?),
        ValueType::Integer => match t.parse::<i64>() {
            Ok(i) => Value::Integer(i),
            Err(_) => return convert(&Value::Number(num(t)?), ValueType::Integer).ok(),
        },
        ValueType::Bool => match t.to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" => Value::Bool(true),
            "false" | "no" | "0" => Value::Bool(false),
            _ => return None,
        },
        ValueType::Point => Value::Point(v3(t)?),
        ValueType::Vector => Value::Vector(v3(t)?),
        ValueType::Domain => {
            let (a, b) = t.split_once(" to ").or_else(|| t.split_once(".."))?;
            Value::Domain(Domain {
                start: num(a)?,
                end: num(b)?,
            })
        }
        ValueType::Text | ValueType::Any => Value::Text(t.to_owned()),
        ValueType::Plane
        | ValueType::Curve
        | ValueType::Surface
        | ValueType::Body
        | ValueType::Geometry
        | ValueType::Field
        | ValueType::Mesh
        | ValueType::Handle => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_conversion_table_holds_and_failures_are_errors() {
        use ValueType as T;
        let ok = |v: Value, t: T| convert(&v, t).unwrap();
        assert_eq!(ok(Value::Integer(3), T::Number), Value::Number(3.0));
        assert_eq!(ok(Value::Number(2.5), T::Integer), Value::Integer(3));
        assert_eq!(ok(Value::Bool(true), T::Number), Value::Number(1.0));
        assert_eq!(ok(Value::Number(0.0), T::Bool), Value::Bool(false));
        assert_eq!(
            ok(Value::Point(DVec3::X), T::Vector),
            Value::Vector(DVec3::X)
        );
        assert_eq!(
            ok(Value::Point(DVec3::Z), T::Plane),
            Value::Plane(Plane::xy(DVec3::Z))
        );
        assert_eq!(
            ok(Value::Text("{1, 2, 3}".into()), T::Point),
            Value::Point(DVec3::new(1.0, 2.0, 3.0))
        );
        assert_eq!(
            ok(Value::Text("1,2,3".into()), T::Vector),
            Value::Vector(DVec3::new(1.0, 2.0, 3.0))
        );
        assert_eq!(
            ok(Value::Text("2 to 5".into()), T::Domain),
            Value::Domain(Domain {
                start: 2.0,
                end: 5.0
            })
        );
        assert_eq!(ok(Value::Text("7".into()), T::Integer), Value::Integer(7));
        assert_eq!(ok(Value::Text("yes".into()), T::Bool), Value::Bool(true));
        assert_eq!(ok(Value::Number(1.5), T::Text), Value::Text("1.5".into()));
        for (v, t) in [
            (Value::Text("abc".into()), T::Number),
            (Value::Number(f64::NAN), T::Integer),
            (Value::Point(DVec3::X), T::Number),
            (Value::Text("1,2".into()), T::Point),
            (
                Value::Domain(Domain {
                    start: 0.0,
                    end: 1.0,
                }),
                T::Bool,
            ),
        ] {
            assert!(convert(&v, t).is_err(), "{v:?} to {t:?}");
            assert!(convert(&v, t).unwrap_err().contains(t.name()));
        }
        assert!(can_convert(T::Integer, T::Number));
        assert!(!can_convert(T::Point, T::Number));
        assert!(can_convert(T::Text, T::Plane));
        assert!(can_convert(T::Handle, T::Text));
        assert!(!can_convert(T::Text, T::Handle));
        assert!(!can_convert(T::Number, T::Handle));
    }

    #[test]
    fn a_plane_from_a_normal_is_the_same_every_time() {
        let p = Plane::from_normal(DVec3::ZERO, DVec3::new(0.0, 0.0, 2.0)).unwrap();
        assert!((p.normal() - DVec3::Z).length() < 1e-12);
        assert!(p.x.dot(p.y).abs() < 1e-12);
        assert_eq!(
            p,
            Plane::from_normal(DVec3::ZERO, DVec3::new(0.0, 0.0, 2.0)).unwrap()
        );
        assert!(Plane::from_normal(DVec3::ZERO, DVec3::ZERO).is_none());
    }
}
