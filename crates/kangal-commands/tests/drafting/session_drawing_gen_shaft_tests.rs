// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generate Dimensions of a shaft whose sketches measure from an origin that
//! lies off the part (docs/design/drafting.md section 12): two bearing seats
//! hidden behind shoulders, a journal of a sketch of its own, every length
//! from the axis the sketch has at height 0.

use crate::common::products::id_of;
use crate::drawing_dim::Dimension;
use crate::reference::AbsoluteRef;
use crate::session::Session;
use crate::sketch::{ConstraintKind, ElementId, Geom, Part, Ref, SketchEntity};
use crate::workspace::Workspace;
use glam::DVec2;

/// The plane of the sketches: radius and height along its axes, or the other
/// way round.
#[derive(Clone, Copy, PartialEq)]
enum On {
    Yz,
    Zx,
}

/// A shaft of the profile `outline` (radius, height), closed along the axis,
/// with a distance to the axis from corner `i` for each of `radii` and to the
/// sketch's zero height for each of `heights`.
fn turned(s: &mut Session, on: On, outline: &[(f64, f64)], radii: &[usize], heights: &[usize]) {
    s.click_empty();
    assert!(s.run("sketch"));
    let plane = if on == On::Yz { "yz plane" } else { "zx plane" };
    s.click(id_of(s, plane), false);
    let id = s.cx.active_sketch.expect("a sketch");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    let at = |i: usize| {
        let (r, z) = outline[i % outline.len()];
        match on {
            On::Yz => DVec2::new(r, z),
            On::Zx => DVec2::new(z, r),
        }
    };
    let lines: Vec<ElementId> = (0..outline.len())
        .map(|i| {
            sk.add(SketchEntity::Line {
                a: at(i),
                b: at(i + 1),
            })
        })
        .collect();
    let axis = |geom| Ref {
        geom,
        part: Part::Curve,
    };
    let (turning, zero, side) = match on {
        On::Yz => (Geom::VAxis, Geom::HAxis, -1),
        On::Zx => (Geom::HAxis, Geom::VAxis, 1),
    };
    let measured = radii
        .iter()
        .map(|i| (*i, turning, outline[*i].0))
        .chain(heights.iter().map(|i| (*i, zero, outline[*i].1.abs())));
    for (corner, to, value) in measured {
        sk.constrain(ConstraintKind::Distance {
            a: Ref::start(lines[corner]),
            b: axis(to),
            value,
            side,
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("shaft"));
    assert!(s.activate_slot("f_revolve_axis"));
    s.fill_slot("f_revolve_axis", AbsoluteRef::ZAxis);
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
}

/// Ø34, a seat Ø25, Ø40, a seat Ø25 and Ø34 from -14 down, and a journal Ø16
/// up to -3.
fn shaft(s: &mut Session, on: On) {
    let body = [
        (0.0, -14.0),
        (17.0, -14.0),
        (17.0, -18.0),
        (12.5, -18.0),
        (12.5, -33.0),
        (20.0, -33.0),
        (20.0, -168.0),
        (12.5, -168.0),
        (12.5, -183.0),
        (17.0, -183.0),
        (17.0, -201.0),
        (0.0, -201.0),
    ];
    turned(s, on, &body, &[3, 7, 1, 9, 5], &[0, 2, 4, 6, 8, 10]);
    let journal = [(0.0, -14.0), (8.0, -14.0), (8.0, -3.0), (0.0, -3.0)];
    turned(s, on, &journal, &[1], &[2, 0]);
}

/// The dimensions of the front view.
fn front(ws: &Workspace) -> Vec<Dimension> {
    let d = ws.cx.doc.drawing().unwrap();
    let view = d.views().next().expect("the front view");
    view.dimensions.clone()
}

fn labels(dims: &[Dimension], round: bool) -> Vec<String> {
    let of = dims.iter().map(Dimension::label);
    of.filter(|t| t.contains('Ø') == round).collect()
}

#[test]
fn a_shaft_off_its_zero_gets_every_step_and_length() {
    for on in [On::Yz, On::Zx] {
        let mut ws = Workspace::empty();
        assert!(ws.run("new"));
        shaft(&mut ws, on);
        assert!(ws.run("new_drawing"));
        ws.ok();
        assert!(ws.run("drw_front_view"));
        ws.ok();
        assert!(ws.run("drw_generate_dimensions"));
        ws.ok();
        assert!(ws.error.is_none(), "{:?}", ws.error);
        let dims = front(&ws);
        // Every diameter once, those of two steps with their number.
        let mut rounds = labels(&dims, true);
        rounds.sort_unstable();
        assert_eq!(rounds, ["2x Ø25", "2x Ø34", "Ø16", "Ø40"]);
        // The journal's face at -3 is the nearest to the zero that is drawn.
        let lengths = labels(&dims, false);
        assert_eq!(lengths, ["11", "15", "30", "165", "180", "198"]);
        // No line lies on another: each has a level of its own, the longer
        // the further out.
        let mut levels: Vec<(f64, f64)> = dims
            .iter()
            .filter(|d| !d.label().contains('Ø'))
            .map(|d| (d.measured().unwrap(), d.at().x.abs()))
            .collect();
        levels.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(
            levels.windows(2).all(|w| w[1].1 > w[0].1 + 1.0),
            "{levels:?}"
        );
        // What is not there is named, with the reason.
        let said = ws.status_text.clone().expect("a note");
        assert!(said.contains("10 of 14"), "{said}");
        let given = said.split("; ").find(|t| t.starts_with("given already"));
        assert_eq!(given.expect("a reason").matches("Sketch.").count(), 3);
        let start = said.split("; ").find(|t| t.contains("zero"));
        assert_eq!(start.expect("a reason").matches("Sketch.2\\").count(), 1);
        // A second run adds nothing.
        assert!(ws.run("drw_generate_dimensions"));
        ws.ok();
        assert_eq!(front(&ws), dims);
    }
}
