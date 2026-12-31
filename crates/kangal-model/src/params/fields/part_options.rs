// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of the part options (docs/design/part-options.md): a pad's
//! thicknesses and draft, a pattern's unequal steps and its stagger.

use super::{d, FieldDesc, ParamKind, Slot};
use crate::doc::{
    AngularMode, CircPattern, DraftAngle, Places, RectPattern, SpacingMode, Stagger, Stretch,
    ThinProfile, UserPattern, DRAFT_POINT_ROWS,
};

/// A pad's Thickness1, Thickness2, DraftAngle and Begin, those it has.
pub(super) fn extrusion<'a>(
    thin: &'a mut Option<ThinProfile>,
    draft: &'a mut Option<f64>,
    begin: &'a mut Option<f64>,
) -> Vec<(FieldDesc, Slot<'a>)> {
    let mut rows = Vec::new();
    if let Some(t) = thin {
        rows.push((
            d("Thickness1", ParamKind::Length, "f_extrude_thickness1"),
            Slot::Real(&mut t.thickness1),
        ));
        rows.push((
            d("Thickness2", ParamKind::Length, "f_extrude_thickness2"),
            Slot::Real(&mut t.thickness2),
        ));
    }
    if let Some(a) = draft {
        rows.push((
            d("DraftAngle", ParamKind::Angle, "f_extrude_draft"),
            Slot::Real(a),
        ));
    }
    if let Some(b) = begin {
        rows.push((
            d("Begin", ParamKind::Length, "f_extrude_begin"),
            Slot::Real(b),
        ));
    }
    rows
}

type Row<'a> = (String, ParamKind, &'static str, Slot<'a>);

fn steps<'a>(list: &'a mut [f64], name: &str, kind: ParamKind, key: &'static str) -> Vec<Row<'a>> {
    list.iter_mut()
        .enumerate()
        .map(|(i, v)| (format!("{name}.{}", i + 1), kind, key, Slot::Real(v)))
        .collect()
}

/// `FirstDirection\Step.1` ...: the unequal steps that are written, and the
/// stagger's distance.
pub(super) fn rect_steps(p: &mut RectPattern) -> Vec<Row<'_>> {
    let mut out = Vec::new();
    for (dir, name, key, grow) in [
        (
            &mut p.first,
            "FirstDirection\\Step",
            "f_pat_steps1",
            "f_pat_stretch_by1",
        ),
        (
            &mut p.second,
            "SecondDirection\\Step",
            "f_pat_steps2",
            "f_pat_stretch_by2",
        ),
    ] {
        if let (SpacingMode::InstancesSpacing, Some(s)) = (dir.mode, &mut dir.stretch) {
            let (path, kind, v) = match s {
                Stretch::By(v) => ("Growth", ParamKind::Length, v),
                Stretch::Times(v) => ("Factor", ParamKind::Real, v),
            };
            out.push((name.replace("Step", path), kind, grow, Slot::Real(v)));
        }
        if dir.mode == SpacingMode::Unequal {
            out.extend(steps(&mut dir.steps, name, ParamKind::Length, key));
        }
    }
    if p.rotation != 0.0 {
        out.push((
            "RotationAngle".to_owned(),
            ParamKind::Angle,
            "f_pat_rotation",
            Slot::Real(&mut p.rotation),
        ));
    }
    if let Some(Stagger::Step(v)) = &mut p.stagger {
        out.push((
            "Stagger".to_owned(),
            ParamKind::Length,
            "f_pat_stagger_step",
            Slot::Real(v),
        ));
    }
    out
}

/// The step, the border and the angle of a filled face.
pub(super) fn fill(p: &mut UserPattern) -> Vec<Row<'_>> {
    let Some(Places::Fill(f)) = &mut p.places else {
        return Vec::new();
    };
    let row = |name: &str, kind, key, v| (name.to_owned(), kind, key, Slot::Real(v));
    vec![
        row("Fill\\Step", ParamKind::Length, "f_up_step", &mut f.step),
        row(
            "Fill\\Border",
            ParamKind::Length,
            "f_up_border",
            &mut f.border,
        ),
        row("Fill\\Angle", ParamKind::Angle, "f_up_angle", &mut f.angle),
    ]
}

/// `Step.1` ... of a circular pattern with unequal angles, and its rows
/// along the axis.
pub(super) fn circ_steps(p: &mut CircPattern) -> Vec<Row<'_>> {
    let mut out = match p.mode {
        AngularMode::Unequal => steps(&mut p.steps, "Step", ParamKind::Angle, "f_cp_steps"),
        _ => Vec::new(),
    };
    let x = &mut p.axial;
    if x.rows > 1 {
        let length = |name: &str, key, v| {
            let slot = Slot::Real(v);
            (name.to_owned(), ParamKind::Length, key, slot)
        };
        out.extend([
            (
                "Axial\\Rows".to_owned(),
                ParamKind::Integer,
                "f_cp_axial_rows",
                Slot::Count(&mut x.rows),
            ),
            length("Axial\\Spacing", "f_cp_axial_spacing", &mut x.spacing),
            length("Axial\\Outward", "f_cp_axial_outward", &mut x.outward),
        ]);
    }
    out
}

/// `PointAngle.1` ...: the angles of a draft at places of its neutral line.
pub(super) fn draft_points(x: &mut DraftAngle) -> Vec<Row<'_>> {
    let rows = x.points.iter_mut().zip(DRAFT_POINT_ROWS).enumerate();
    rows.map(|(i, (p, &key))| {
        let name = format!("PointAngle.{}", i + 1);
        (name, ParamKind::Angle, key, Slot::Real(&mut p.angle))
    })
    .collect()
}
