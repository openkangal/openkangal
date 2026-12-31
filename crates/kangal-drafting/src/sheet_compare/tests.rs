// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two plates over each other: 100 x 60 and 110 x 60.

use super::*;
use kangal_kernel::draw2d::{Anchor, LineType};

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> Prim {
    Prim::Line { a, b }
}

fn words(text: &str) -> Prim {
    Prim::Text {
        at: v(50.0, 70.0),
        height: 3.5,
        angle: 0.0,
        anchor: Anchor::Center,
        text: text.into(),
    }
}

fn sheet(prims: Vec<Prim>) -> Sheet {
    let pen = Pen::default();
    Sheet {
        size: v(210.0, 148.0),
        strokes: prims.into_iter().map(|prim| Stroke { prim, pen }).collect(),
    }
}

fn plate(w: f64, circle: DVec2, text: &str) -> Sheet {
    let corners = [v(0.0, 0.0), v(w, 0.0), v(w, 60.0), v(0.0, 60.0)];
    let mut all: Vec<Prim> = (0..4)
        .map(|i| line(corners[i], corners[(i + 1) % 4]))
        .collect();
    all.push(Prim::Circle {
        center: circle,
        radius: 4.0,
    });
    all.push(words(text));
    sheet(all)
}

fn of(o: &Overlay, fate: Fate) -> Vec<Prim> {
    let all = o.pieces.iter().filter(|p| p.fate == fate);
    all.map(|p| p.stroke.prim.clone()).collect()
}

fn has_line(all: &[Prim], from: DVec2, to: DVec2) -> bool {
    all.iter().any(|p| match p {
        Prim::Line { a, b } => {
            let near = |p: DVec2, q: DVec2| p.distance(q) < 0.02;
            (near(*a, from) && near(*b, to)) || (near(*a, to) && near(*b, from))
        }
        _ => false,
    })
}

#[test]
fn a_longer_plate_differs_where_it_is_longer_and_nowhere_else() {
    let old = plate(100.0, v(25.0, 30.0), "40");
    let mut new = plate(110.0, v(30.0, 30.0), "45");
    // The lower line in two pieces, one of them backwards.
    new.strokes[0].prim = line(v(0.0, 0.0), v(60.0, 0.0));
    let pen = Pen::default();
    let prim = line(v(110.0, 0.0), v(60.0, 0.0));
    new.strokes.push(Stroke { prim, pen });
    let o = overlay(&old, &new);
    let gone = of(&o, Fate::OnlyOld);
    assert_eq!(gone.len(), 3, "{gone:?}");
    assert!(has_line(&gone, v(100.0, 0.0), v(100.0, 60.0)));
    assert!(gone.contains(&words("40")));
    let came = of(&o, Fate::OnlyNew);
    assert_eq!(came.len(), 5, "{came:?}");
    assert!(has_line(&came, v(110.0, 0.0), v(110.0, 60.0)));
    for y in [0.0, 60.0] {
        assert!(has_line(&came, v(100.0, y), v(110.0, y)), "{y}");
    }
    assert!(came.contains(&words("45")));
    let words: Vec<_> = o.places.iter().map(|p| p.words.clone()).collect();
    assert!(words.contains(&[vec!["40".into()], vec!["45".into()]]));
}

#[test]
fn a_sheet_against_itself_is_empty_and_common() {
    let mut s = plate(100.0, v(25.0, 30.0), "40");
    let ring = |r: f64| (0..12).map(move |i| v(150.0, 50.0) + DVec2::from_angle(i as f64) * r);
    let pen = Pen::default();
    s.strokes.push(Stroke {
        prim: Prim::Area {
            loops: vec![ring(20.0).collect(), ring(5.0).collect()],
            pattern: Some((0.7, 3.0)),
        },
        pen,
    });
    let o = overlay(&s, &s);
    assert!(o.places.is_empty(), "{:?}", o.places);
    assert_eq!(of(&o, Fate::Common).len(), s.strokes.len());
}

#[test]
fn a_circle_in_two_halves_is_the_circle_and_a_dashed_line_is_restyled() {
    let circle = Prim::Circle {
        center: v(0.0, 0.0),
        radius: 10.0,
    };
    let half = |start: f64| Prim::Arc {
        center: v(0.0, 0.0),
        radius: 10.0,
        start,
        end: start + TAU / 2.0,
    };
    let edge = line(v(20.0, 0.0), v(60.0, 0.0));
    let old = sheet(vec![circle, edge.clone()]);
    let mut new = sheet(vec![half(1.0), half(1.0 + TAU / 2.0), edge]);
    new.strokes[2].pen.line = LineType::Dashed;
    let o = overlay(&old, &new);
    assert!(of(&o, Fate::OnlyOld).is_empty());
    assert!(of(&o, Fate::OnlyNew).is_empty());
    assert_eq!(of(&o, Fate::Restyled).len(), 1);
    assert_eq!(o.places[0].restyled, 1);
}

#[test]
fn a_line_near_the_seam_of_directions_is_found_backwards() {
    let (a, b) = (v(10.0, 20.0), v(90.0, 20.0 - 1e-6));
    let o = overlay(
        &sheet(vec![line(a, b)]),
        &sheet(vec![line(v(90.0, 20.0), v(10.0, 20.0))]),
    );
    assert!(o.places.is_empty(), "{:?}", o.pieces);
}
