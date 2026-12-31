// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rolled sheets (docs/design/sheetmetal-rolled.md): a tube or a part of one
//! is one bend between two walls that may have no width ([`SheetPart::is_bare`]),
//! so openings over bends work on it; a cone is a ring sector laid flat.

use super::chain::LineBends;
use super::formed::formed_part;
use super::*;
use crate::prism::FaceTag;
use crate::revolve::revolve;
use std::f64::consts::TAU;

/// What a given radius is that of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RollSize {
    Inner,
    Middle,
    #[default]
    Outer,
}

/// A tube about the normal of a plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TubeSpec {
    pub centre: DVec2,
    pub radius: f64,
    pub size: RollSize,
    /// Where the sheet begins, or the middle of the slit, and how far it goes
    /// round to the left, radians; at most a whole turn.
    pub start: f64,
    pub sweep: f64,
    /// The width of the slit it leaves, on the neutral layer.
    pub slit: f64,
    /// The straight pieces before and after the round, along it.
    pub straight: [f64; 2],
    /// From and to, along the normal of the plane.
    pub from: f64,
    pub to: f64,
    pub k: KFactor,
}

/// A cone about the normal of a plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ConeSpec {
    pub centre: DVec2,
    /// On the plane and at `height`, which may be below 0.
    pub radii: [f64; 2],
    pub height: f64,
    pub size: RollSize,
    /// The ends are cut across the axis, not square to the sheet.
    pub level: bool,
    pub start: f64,
    pub sweep: f64,
    /// The width of the slit at the plane, on the neutral layer; it narrows
    /// with the cone.
    pub slit: f64,
    pub k: KFactor,
}

const fn refused(why: &'static str) -> SheetError {
    SheetError::Refused(why)
}

/// The angle the sheet goes round, less a slit of width `slit` at the radius
/// `neutral`.
fn round(sweep: f64, slit: f64, neutral: f64) -> Result<f64, SheetError> {
    if !(slit.is_finite() && slit >= 0.0) {
        return Err(SheetError::BadValue("the slit cannot be negative"));
    }
    let turn = sweep.min(TAU) - slit / neutral;
    if turn.is_nan() || turn <= 1e-3 {
        return Err(refused("the slit leaves nothing of the sheet"));
    }
    Ok(turn)
}

/// The inner radius of a tube of the given size in a sheet of `t`.
fn inner(radius: f64, size: RollSize, t: f64) -> f64 {
    match size {
        RollSize::Inner => radius,
        RollSize::Middle => radius - 0.5 * t,
        RollSize::Outer => radius - t,
    }
}

/// A round wall. Its first wall lies where the sheet begins.
pub fn tube(plane: &Plane, spec: &TubeSpec, params: &SheetParams) -> Result<Plate, SheetError> {
    params.validate()?;
    let t = params.thickness;
    let ri = inner(spec.radius, spec.size, t);
    if ri.is_nan() || ri <= LINEAR {
        return Err(refused("the tube is too narrow for its thickness"));
    }
    if spec.straight.iter().any(|s| !(s.is_finite() && *s >= 0.0)) {
        return Err(SheetError::BadValue("a straight piece cannot be negative"));
    }
    let neutral = ri + spec.k.value(ri, t) * t;
    let turn = round(spec.sweep, spec.slit, neutral)?;
    if turn > TAU - ANGULAR && spec.straight != [0.0; 2] {
        return Err(refused(
            "straight pieces beside a whole turn run into each other; leave a slit or a smaller angle",
        ));
    }
    let out = DVec2::from_angle(spec.start + 0.5 * spec.slit / neutral);
    let line = LineBends::round(
        spec.centre + out * (ri + t),
        out.perp(),
        ri,
        turn,
        spec.straight,
    );
    let ends = [spec.from, spec.to];
    Ok(bent_line(plane, &line, &[spec.k], ends, params, line.root(0))?.0)
}

/// A cone. The flat sheet lies on `plane`, its tip at the centre.
pub fn cone(plane: &Plane, spec: &ConeSpec, params: &SheetParams) -> Result<Plate, SheetError> {
    params.validate()?;
    let t = params.thickness;
    let h = spec.height;
    let [r0, r1] = spec.radii;
    if ![h, r0, r1].iter().all(|v| v.is_finite()) || h.abs() <= LINEAR {
        return Err(SheetError::BadValue("the height of the cone cannot be 0"));
    }
    if (r1 - r0).abs() <= LINEAR {
        return Err(refused("both ends are equally wide: that is a tube"));
    }
    // Along the wall from the plane on, and out of it, in (radius, height).
    let along = DVec2::new(r1 - r0, h).normalize();
    let out = match along.y > 0.0 {
        true => DVec2::new(along.y, -along.x),
        false => DVec2::new(-along.y, along.x),
    };
    // From the outer face to the inner one, at the ends.
    let through = match spec.level {
        true => DVec2::new(-t / out.x, 0.0),
        false => -out * t,
    };
    let given = match spec.size {
        RollSize::Outer => 0.0,
        RollSize::Middle => 0.5,
        RollSize::Inner => 1.0,
    };
    let ends = [DVec2::new(r0, 0.0), DVec2::new(r1, h)];
    let layer = |share: f64| ends.map(|p| p + through * (share - given));
    let [outer, inner] = [layer(0.0), layer(1.0)];
    if inner.iter().any(|p| p.x <= LINEAR) {
        return Err(refused(
            "the narrow end of the cone is too small for the thickness",
        ));
    }
    let tight = inner[0].x.min(inner[1].x);
    let neutral = layer(1.0 - spec.k.value(tight, t));
    let turn = round(spec.sweep, spec.slit, neutral[0].x)?;

    // The section, its first side the outer face.
    let mut points = vec![outer[0], outer[1], inner[1], inner[0]];
    let mut src = vec![0, 1, 2, 3];
    if crate::profile::area(&points) < 0.0 {
        // The sides are the other way round then, each still named by itself.
        points.reverse();
        src = vec![2, 1, 0, 3];
    }
    let begin = DVec2::from_angle(spec.start + 0.5 * spec.slit / neutral[0].x);
    let section = Plane {
        origin: plane.point(spec.centre, 0.0),
        x: plane.x * begin.x + plane.y * begin.y,
        y: plane.normal(),
    };
    let region = Region {
        outer: Loop::polygon(points, src),
        holes: Vec::new(),
    };
    // Seen along the axis the sheet goes round to the left.
    let made = revolve(&section, &[region], DVec2::ZERO, DVec2::Y, turn);
    let (solid, tags) = made.map_err(|_| refused("the cone cannot be made"))?;
    let faces = tags.iter().map(|tag| match tag {
        FaceTag::Side { curve } => curve + 1,
        FaceTag::StartCap { .. } => 5,
        FaceTag::EndCap { .. } => 6,
    });

    // The ring sector, symmetric about the first axis.
    let lean = (neutral[1].x - neutral[0].x) / neutral[0].distance(neutral[1]);
    let mut far = neutral.map(|p| p.x / lean.abs());
    far.sort_by(f64::total_cmp);
    let half = 0.5 * turn * lean.abs();
    let at = |r: f64, a: f64| spec.centre + DVec2::from_angle(a) * r;
    let arc = |radius: f64, ccw: bool| Seg::Arc {
        center: spec.centre,
        radius,
        ccw,
    };
    let flat = Loop {
        points: vec![
            at(far[1], -half),
            at(far[1], half),
            at(far[0], half),
            at(far[0], -half),
        ],
        kind: LoopKind::Chain,
        src: vec![0, 1, 2, 3],
        segs: vec![arc(far[1], true), Seg::Line, arc(far[0], false), Seg::Line],
    };
    let formed = Formed {
        solid,
        faces: faces.collect(),
        lines: Vec::new(),
        radius: 0.0,
    };
    formed_part(plane, flat, formed, params)
}
