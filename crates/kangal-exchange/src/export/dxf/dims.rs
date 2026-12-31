// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dimensions that stay dimensions in a DXF file (docs/design/hand-over.md,
//! "Dimensions in DXF"): the entity with the points it measures, and its
//! picture, a block without a name of its own that holds the strokes we draw.
//! A program that draws dimensions itself takes the first, any other the
//! second (so does ours, [`super::super::dxf_import`]).
//!
//! The sheet lies at 1:1 on its paper, so a view at 1:2 measures half: the
//! style of the dimension has the factor back to the true length.

use super::{dxf_text, entity, Writer};
use glam::DVec2;
use kangal_kernel::draw2d::Stroke;

/// The layer of the dimensions.
pub const LAYER: &str = "DIMENSION";

/// The points of a dimension on the paper, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Points {
    /// A length measured in the direction `angle` (radians): a point of the
    /// dimension line and the two points measured.
    Turned {
        line: DVec2,
        from: DVec2,
        to: DVec2,
        angle: f64,
    },
    /// The distance of two points.
    Along {
        line: DVec2,
        from: DVec2,
        to: DVec2,
    },
    /// The two ends of a diameter.
    Diameter {
        from: DVec2,
        to: DVec2,
    },
    Radius {
        centre: DVec2,
        on: DVec2,
    },
}

impl Points {
    /// What is measured, as long as it is on the paper.
    pub fn measured(&self) -> f64 {
        match *self {
            Points::Turned {
                from, to, angle, ..
            } => (to - from).dot(DVec2::from_angle(angle)).abs(),
            Points::Along { from, to, .. } | Points::Diameter { from, to } => from.distance(to),
            Points::Radius { centre, on } => centre.distance(on),
        }
    }

    fn kind(&self) -> i32 {
        match self {
            Points::Turned { .. } => 0,
            Points::Along { .. } => 1,
            Points::Diameter { .. } => 3,
            Points::Radius { .. } => 4,
        }
    }
}

/// How the number of a dimension is written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The shown length over the one on the paper.
    pub factor: f64,
    pub decimals: u8,
    pub keep_zeros: bool,
    /// Upper and lower deviation.
    pub tolerance: Option<[f64; 2]>,
    /// Paper mm.
    pub text_height: f64,
    pub arrow: f64,
}

/// A dimension of a sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Dim {
    pub points: Points,
    pub look: Look,
    /// `<>` stands for the measured value, with the sign of its kind.
    pub text: String,
    /// The middle of the text, and whether a person put it there.
    pub text_at: DVec2,
    pub text_moved: bool,
    /// What we draw of it.
    pub strokes: Vec<Stroke>,
}

/// The styles of `dims`, each once.
pub(super) fn styles(dims: &[Dim]) -> Vec<Look> {
    let mut out: Vec<Look> = Vec::new();
    for d in dims {
        if !out.contains(&d.look) {
            out.push(d.look);
        }
    }
    out
}

fn style_name(k: usize) -> String {
    format!("SCALED_{}", k + 1)
}

/// The name of the picture of dimension `k`.
pub(super) fn block_name(k: usize) -> String {
    format!("*D{}", k + 1)
}

/// The table of styles. `text`: the text style they write in.
pub(super) fn write_styles(w: &mut Writer, styles: &[Look], text: &str) {
    let t = w.table("DIMSTYLE", styles.len());
    w.pair(100, "AcDbDimStyleTable");
    for (k, s) in styles.iter().enumerate() {
        let h = w.next();
        w.pair(0, "DIMSTYLE");
        // The one record whose handle has a code of its own.
        w.pair(105, h);
        w.pair(330, &t);
        w.pair(100, "AcDbSymbolTableRecord");
        w.pair(100, "AcDbDimStyleTableRecord");
        w.pair(2, style_name(k));
        w.pair(70, 0);
        w.real(41, s.arrow);
        if let Some([upper, lower]) = s.tolerance {
            w.fine(47, upper);
            w.fine(48, -lower);
        }
        w.real(140, s.text_height);
        w.fine(144, s.factor);
        w.pair(71, i32::from(s.tolerance.is_some()));
        w.pair(72, 0);
        // Text over the line and along it.
        w.pair(73, 0);
        w.pair(74, 0);
        w.pair(77, 1);
        // Zeros at the end are left out.
        w.pair(78, if s.keep_zeros { 0 } else { 8 });
        w.pair(271, s.decimals);
        w.pair(272, s.decimals);
        w.pair(278, 46);
        w.pair(340, text);
    }
    w.pair(0, "ENDTAB");
}

/// The pictures; `owners`: the records of their blocks.
pub(super) fn write_pictures(w: &mut Writer, dims: &[Dim], owners: &[String]) {
    for (k, (d, owner)) in dims.iter().zip(owners).enumerate() {
        let name = block_name(k);
        w.object("BLOCK", owner);
        w.pair(100, "AcDbEntity");
        w.pair(8, "0");
        w.pair(100, "AcDbBlockBegin");
        w.pair(2, &name);
        w.pair(70, 1);
        w.point(10, DVec2::ZERO);
        w.pair(3, &name);
        w.pair(1, "");
        for s in &d.strokes {
            entity(w, owner, &s.prim, &s.pen);
        }
        w.object("ENDBLK", owner);
        w.pair(100, "AcDbEntity");
        w.pair(8, "0");
        w.pair(100, "AcDbBlockEnd");
    }
}

/// The entities in the space `model`.
pub(super) fn write_entities(w: &mut Writer, dims: &[Dim], styles: &[Look], model: &str) {
    for (k, d) in dims.iter().enumerate() {
        let style = styles.iter().position(|s| *s == d.look).unwrap_or(0);
        w.object("DIMENSION", model);
        w.pair(100, "AcDbEntity");
        w.pair(8, LAYER);
        w.pair(100, "AcDbDimension");
        w.pair(2, block_name(k));
        let first = match d.points {
            Points::Turned { line, .. } | Points::Along { line, .. } => line,
            Points::Diameter { from, .. } => from,
            Points::Radius { centre, .. } => centre,
        };
        w.point(10, first);
        w.point(11, d.text_at);
        // 32: the picture belongs to this one alone.
        let moved = if d.text_moved { 128 } else { 0 };
        w.pair(70, d.points.kind() + 32 + moved);
        w.pair(71, 5);
        w.fine(42, d.points.measured());
        w.pair(1, dxf_text(&d.text));
        w.pair(3, style_name(style));
        match d.points {
            Points::Turned {
                from, to, angle, ..
            } => {
                w.pair(100, "AcDbAlignedDimension");
                w.point(13, from);
                w.point(14, to);
                w.fine(50, angle.to_degrees());
                w.pair(100, "AcDbRotatedDimension");
            }
            Points::Along { from, to, .. } => {
                w.pair(100, "AcDbAlignedDimension");
                w.point(13, from);
                w.point(14, to);
            }
            Points::Diameter { to, .. } => {
                w.pair(100, "AcDbDiametricDimension");
                w.point(15, to);
                w.real(40, 0.0);
            }
            Points::Radius { on, .. } => {
                w.pair(100, "AcDbRadialDimension");
                w.point(15, on);
                w.real(40, 0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::write_with;
    use super::*;
    use crate::export::dxf_import::read;
    use kangal_kernel::draw2d::{Pen, Prim, Sheet};

    fn half_scale() -> Dim {
        let (from, to) = (DVec2::new(20.0, 30.0), DVec2::new(70.0, 30.0));
        let line = Prim::Line {
            a: DVec2::new(20.0, 45.0),
            b: DVec2::new(70.0, 45.0),
        };
        Dim {
            points: Points::Turned {
                line: DVec2::new(70.0, 45.0),
                from,
                to,
                angle: 0.0,
            },
            look: Look {
                factor: 2.0,
                decimals: 2,
                keep_zeros: false,
                tolerance: Some([0.1, -0.2]),
                text_height: 3.5,
                arrow: 2.0,
            },
            text: "<>".into(),
            text_at: DVec2::new(45.0, 48.0),
            text_moved: false,
            strokes: vec![Stroke {
                prim: line,
                pen: Pen::default(),
            }],
        }
    }

    /// The pairs of each record, by the records' order.
    fn records(text: &str) -> Vec<Vec<(i32, String)>> {
        let lines: Vec<&str> = text.split("\r\n").collect();
        let mut out: Vec<Vec<(i32, String)>> = Vec::new();
        for c in lines.chunks_exact(2) {
            let code = c[0].trim().parse().unwrap();
            if code == 0 || out.is_empty() {
                out.push(Vec::new());
            }
            out.last_mut().unwrap().push((code, c[1].to_owned()));
        }
        out
    }

    #[test]
    fn a_length_in_a_view_at_half_size_shows_its_true_value() {
        let sheet = Sheet {
            size: DVec2::new(297.0, 210.0),
            strokes: Vec::new(),
        };
        let text = write_with(&sheet, &[half_scale(), half_scale()]);
        let all = records(&text);
        let named = |kind: &str| -> Vec<&Vec<(i32, String)>> {
            all.iter()
                .filter(|r| r[0] == (0, kind.to_owned()))
                .collect()
        };
        let get = |r: &[(i32, String)], code: i32| -> String {
            r.iter().find(|p| p.0 == code).unwrap().1.clone()
        };
        let (dims, styles) = (named("DIMENSION"), named("DIMSTYLE"));
        assert_eq!((dims.len(), styles.len()), (2, 1));
        let number = |t: String| t.parse::<f64>().unwrap();
        let (paper, factor) = (number(get(dims[0], 42)), number(get(styles[0], 144)));
        assert_eq!((paper, factor, paper * factor), (50.0, 2.0, 100.0));
        assert_eq!(get(dims[0], 70), "32");
        assert_eq!(get(dims[0], 3), get(styles[0], 2));
        assert_eq!(
            (get(styles[0], 47), get(styles[0], 48)),
            ("0.1".into(), "0.2".into())
        );
        // Each has a picture of its own, and the table counts them.
        assert_eq!(
            (get(dims[0], 2), get(dims[1], 2)),
            ("*D1".into(), "*D2".into())
        );
        for name in ["*D1", "*D2"] {
            for kind in ["BLOCK", "BLOCK_RECORD"] {
                assert!(
                    named(kind).iter().any(|r| get(r, 2) == name),
                    "{kind} {name}"
                );
            }
        }
        // Ours reads the picture: nothing is left out.
        let back = read(text.as_bytes()).unwrap();
        assert!(back.skipped.is_empty(), "{:?}", back.skipped);
        assert_eq!(back.strokes.len(), 2);
    }

    #[test]
    fn a_slanted_length_a_diameter_and_a_radius_measure_what_they_are() {
        let o = DVec2::ZERO;
        let along = Points::Along {
            line: o,
            from: o,
            to: DVec2::new(3.0, 4.0),
        };
        let on = DVec2::new(0.0, 7.0);
        assert_eq!(along.measured(), 5.0);
        assert_eq!(Points::Radius { centre: o, on }.measured(), 7.0);
        assert_eq!(Points::Diameter { from: -on, to: on }.measured(), 14.0);
        let kinds = [along, Points::Diameter { from: o, to: on }].map(|p| p.kind());
        assert_eq!(kinds, [1, 3]);
    }
}
