// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is written and drawn straight on the view is readable on every
//! background: the lines of a measure, the rows of the tree, chosen and not.

use super::super::assembly_tests;
use super::*;
use kangal_core::naming::SubRef;
use kangal_core::options::Background;
use kangal_core::DVec2;

/// A background and, for a single colour, which.
pub(super) struct Ground(Background, [u8; 3]);

impl From<Background> for Ground {
    fn from(background: Background) -> Ground {
        Ground(background, [0; 3])
    }
}

pub(super) const DARK_RED: Ground = Ground(Background::Single, [110, 16, 22]);
pub(super) const PALE_YELLOW: Ground = Ground(Background::Single, [250, 240, 160]);

/// Tools > Options > Background.
pub(super) fn on_background(h: &mut Harness<'static, App>, ground: impl Into<Ground>) {
    let Ground(background, colour) = ground.into();
    let s = &mut h.state_mut().session;
    let mut o = s.options().clone();
    o.background = background;
    o.background_color = colour;
    s.set_options(o);
    h.run_steps(3);
}

/// Two blocks 40 apart with the distance between them, and the row of the
/// first chosen in the tree.
#[test]
fn a_measure_and_a_chosen_row_on_every_background() {
    let _gpu = gpu();
    let v = DVec2::new;
    let pads = [
        (false, v(0.0, 0.0), v(30.0, 30.0), 20.0),
        (false, v(70.0, 0.0), v(100.0, 30.0), 20.0),
    ];
    let mut h = harness();
    let text = assembly_tests::part_text("Blocks", &pads);
    assert!(h.state_mut().session.opened(&text, None));
    h.run_steps(60);
    let s = &mut h.state_mut().session;
    assert!(s.run("measure_between"));
    let shape = &s.cx.build.shapes[0];
    let body = shape.feature;
    for at in [30.0, 70.0] {
        let shape = &h.state().session.cx.build.shapes[0];
        let lies = |f: &usize| {
            let plane = shape.solid.faces[*f].plane();
            plane.is_some_and(|p| p.normal().x.abs() > 0.999 && (p.origin.x - at).abs() < 1e-6)
        };
        let face = (0..shape.solid.faces.len()).find(lies).expect("a side");
        let s = &mut h.state_mut().session;
        s.click_sub(body, SubRef::Face(face), false);
    }
    let s = &mut h.state_mut().session;
    assert_eq!(s.overlay().lines.len(), 1);
    s.run("fit_all");
    for (name, ground) in [
        ("measure_on_light", Background::Light.into()),
        ("measure_on_dark_red", DARK_RED),
        ("measure_on_pale_yellow", PALE_YELLOW),
    ] {
        on_background(&mut h, ground);
        snap(&mut h, name);
    }

    let s = &mut h.state_mut().session;
    s.cancel();
    let pad = s.cx.doc.state.features.last().expect("a pad").id;
    s.click(pad, false);
    on_background(&mut h, Background::Light);
    snap(&mut h, "chosen_row_on_light");
}
