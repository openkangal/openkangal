// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Curve from a Table made for a sketch: placed by the sketch's own axes,
//! on the plane the sketch lies on (docs/design/table-curve.md, "In a
//! sketch"). The curve cannot read the sketch, which follows it.

use super::TableCurve;
use crate::body::Failure;
use crate::build::{self, Build};
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::SubName;
use crate::reference::FrameRef;
use crate::sketch::Support;
use crate::wireframe::{self as wf, BodyOf};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;

/// How far (mm) the sketch may lie off the plane it is on.
const OFF: f64 = 1.0e-6;

/// The plane of `support` as an element a curve can lie on.
fn plane_of(support: &Support) -> Result<Reference, &'static str> {
    Ok(match support {
        Support::Plane(id) => Reference::Plane(*id),
        Support::Face(face) => Reference::Sub(SubName::Face(*face)),
        Support::Frame { system, part } => Reference::Frame(FrameRef {
            system: Some(*system),
            part: *part,
        }),
        Support::TangentAt { .. } => return Err("err_tc_support"),
    })
}

/// `def`, whose place is given in the axes of sketch `sketch`, placed on
/// what the sketch lies on.
pub fn on_sketch(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    sketch: FeatureId,
    def: &TableCurve,
) -> Result<TableCurve, Failure> {
    let support = &doc.sketch(sketch).ok_or("err_no_sketch")?.support;
    let reference = plane_of(support)?;
    let there = wf::plane(doc, built, body_of, &reference)?;
    let here = build::sketch_plane(doc, built, sketch)?;
    if (here.origin - there.origin).dot(there.normal()).abs() > OFF {
        return Err("err_tc_support".into());
    }
    Ok(TableCurve {
        plane: Some(reference),
        sheet: None,
        ..moved(def, &here, &there)
    })
}

/// The same curve with its place given in the axes of `there` instead of
/// `here`, two frames of one plane.
fn moved(def: &TableCurve, here: &Plane, there: &Plane) -> TableCurve {
    let flat = |d: DVec3| DVec2::new(d.dot(there.x), d.dot(there.y));
    let turned = here.normal().dot(there.normal()) < 0.0;
    let along = flat(here.x);
    let at = flat(here.origin - there.origin) + along * def.at[0] + flat(here.y) * def.at[1];
    let side = if turned { -1.0 } else { 1.0 };
    TableCurve {
        at: [at.x, at.y, def.at[2] * side],
        angle: along.to_angle() + def.angle * side,
        mirrored: def.mirrored != turned,
        ..def.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table_curve::curve_of;

    #[test]
    fn a_curve_stays_where_it_is_in_the_other_axes() {
        let mut def = TableCurve {
            at: [3.0, -2.0, 0.0],
            angle: 0.4,
            scale: 2.0,
            mirrored: true,
            ..Default::default()
        };
        def.take_text("0,0\n4,1\n6,5\n3,8", None);
        let there = Plane {
            origin: DVec3::new(1.0, 2.0, 3.0),
            x: DVec3::Y,
            y: DVec3::Z,
        };
        let turned = |a: f64, side: f64| Plane {
            origin: there.origin + there.x * 7.0 - there.y * 4.0,
            x: there.x * a.cos() + there.y * a.sin(),
            y: (there.y * a.cos() - there.x * a.sin()) * side,
        };
        for here in [turned(0.7, 1.0), turned(-2.0, -1.0)] {
            let (a, _) = curve_of(&def, Some(&here), [None; 2]).unwrap();
            let (b, _) = curve_of(&moved(&def, &here, &there), Some(&there), [None; 2]).unwrap();
            assert_eq!(a.pieces.len(), b.pieces.len());
            for ((p, [t0, t1]), (q, _)) in a.pieces.iter().zip(&b.pieces) {
                for t in [*t0, 0.5 * (t0 + t1), *t1] {
                    assert!(p.eval(t).distance(q.eval(t)) < 1e-9);
                }
            }
        }
    }
}
