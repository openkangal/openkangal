// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use glam::DVec2;
use kangal_kernel::profile::find_loops;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn svg(head: &str, body: &str) -> Drawn {
    let text = format!("<?xml version=\"1.0\"?>\n<!-- a > b --><svg {head}>{body}</svg>");
    read("a.svg", text.as_bytes()).unwrap()
}

fn dxf(header: &str, entities: &str) -> Drawn {
    let lines = |t: &str| -> String { t.split_whitespace().map(|s| format!("{s}\n")).collect() };
    let text = format!(
        "0\nSECTION\n2\nHEADER\n{}0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
        lines(header),
        lines(entities)
    );
    read("a.dxf", text.as_bytes()).unwrap()
}

/// The area enclosed by the only loop of the curves, once joined.
fn area(drawn: &Drawn) -> f64 {
    let mut lines = drawn.lines.clone();
    join(&mut lines, 1e-6);
    let curves: Vec<_> = lines.into_iter().map(|l| l.curve).collect();
    let loops = find_loops(&curves, 1e-6);
    assert_eq!(loops.len(), 1, "{curves:?}");
    loops[0].exact_area().abs()
}

#[test]
fn a_page_in_mm_says_what_its_units_are_and_stands_on_its_lower_edge() {
    let d = svg(
        "width='100mm' height='50mm' viewBox='0 0 200 100'",
        "<g transform='translate(10,20)'><circle cx='0' cy='0' r='5'/></g><text>x</text>",
    );
    assert_eq!(d.unit, Unit::Stated(0.5));
    assert_eq!(d.skipped, [("text".to_owned(), 1)]);
    let Curve2::Circle { center, radius } = d.lines[0].curve else {
        panic!("{d:?}");
    };
    assert!(center.distance(v(10.0, 80.0)) < 1e-9 && (radius - 5.0).abs() < 1e-9);
    // Pixels say nothing about the size of the thing.
    let d = svg("width='100' height='50'", "<path d='M0 0h10'/>");
    assert_eq!(d.unit, Unit::Guessed(PIXEL));
}

#[test]
fn the_commands_of_a_path_are_lines_arcs_and_splines() {
    // A stadium of two half circles, written tightly.
    let d = svg("", "<path d='M0,0h20a5 5 0 01 0 10H0A5,5,0,0,1,0,0z'/>");
    assert_eq!(d.lines.len(), 4, "{d:?}");
    let arcs = d
        .lines
        .iter()
        .filter(|l| matches!(l.curve, Curve2::Arc { .. }));
    assert_eq!(arcs.count(), 2);
    assert!((area(&d) - (200.0 + 25.0 * std::f64::consts::PI)).abs() < 1e-6);
    // A smooth cubic goes on with the pull of the one before.
    let d = svg("", "<path d='M0 0C0 10 10 10 10 0S20-10 20 0'/>");
    let Curve2::Spline { points, .. } = &d.lines[1].curve else {
        panic!("{d:?}");
    };
    assert!(points[1].distance(v(10.0, 10.0)) < 1e-12, "{points:?}");
}

#[test]
fn shapes_go_through_uneven_transforms_as_ellipses() {
    let d = svg("", "<circle r='2' transform='scale(3 1)'/>");
    let Curve2::Ellipse { major, minor, .. } = d.lines[0].curve else {
        panic!("{d:?}");
    };
    assert!((major.length() - 6.0).abs() < 1e-9 && (minor - 2.0).abs() < 1e-9);
    let d = svg("", "<rect x='1' y='2' width='20' height='10' rx='2'/>");
    assert_eq!(d.lines.len(), 8);
    let round = 4.0 * (4.0 - std::f64::consts::PI);
    assert!((area(&d) - (200.0 - round)).abs() < 1e-6);
}

#[test]
fn what_is_used_is_drawn_where_it_is_used_and_not_where_it_is_defined() {
    let d = svg(
        "xmlns:xlink='x'",
        "<defs><line id='l' x2='4'/></defs><use xlink:href='#l' x='3' y='-1'/>\
         <g style='display:none'><circle r='1'/></g>",
    );
    assert_eq!(d.lines.len(), 1);
    let Curve2::Line { a, b } = d.lines[0].curve else {
        panic!("{d:?}");
    };
    assert!(a.distance(v(3.0, 1.0)) < 1e-12 && b.distance(v(7.0, 1.0)) < 1e-12);
    // One that uses itself ends.
    let text = "<svg><g id='a'><use href='#a'/><use href='#a'/></g></svg>";
    assert_eq!(
        read("a.svg", text.as_bytes()).unwrap_err().key,
        "err_di_many"
    );
}

#[test]
fn a_dxf_keeps_its_curves_and_says_its_unit() {
    let d = dxf(
        "9 $INSUNITS 70 1",
        "0 ELLIPSE 10 1 20 2 11 10 21 0 40 0.5 41 0 42 6.283185307179586 \
         0 SPLINE 70 0 71 3 40 0 40 0 40 0 40 0 40 1 40 1 40 1 40 1 \
         10 0 20 0 10 0 20 5 10 5 20 5 10 5 20 0",
    );
    assert_eq!(d.unit, Unit::Stated(25.4));
    assert!(d
        .lines
        .iter()
        .any(|l| matches!(l.curve, Curve2::Ellipse { arc: None, .. })));
    let spline = d.lines.iter().find_map(|l| match &l.curve {
        Curve2::Spline { points, .. } => Some(points.len()),
        _ => None,
    });
    assert_eq!(spline, Some(4));
    let silent = dxf("", "0 LINE 10 0 20 0 11 5 21 0");
    assert_eq!(silent.unit, Unit::Guessed(1.0));
}

#[test]
fn a_spline_with_uneven_knots_is_followed_closely() {
    let d = dxf(
        "",
        "0 SPLINE 70 0 71 3 40 0 40 0 40 0 40 0 40 0.2 40 1 40 1 40 1 40 1 \
         10 0 20 0 10 0 20 10 10 10 20 10 10 20 20 0 10 30 20 5",
    );
    let made = d.lines[0].curve.spline_curve().unwrap();
    let knots = vec![0.0, 0.0, 0.0, 0.0, 0.2, 1.0, 1.0, 1.0, 1.0];
    let poles = vec![
        v(0.0, 0.0),
        v(0.0, 10.0),
        v(10.0, 10.0),
        v(20.0, 0.0),
        v(30.0, 5.0),
    ];
    let own = kangal_kernel::bspline::BsplineCurve2::new(3, knots, poles, None).unwrap();
    for k in 0..=50 {
        let p = own.eval(k as f64 / 50.0);
        assert!(made.closest(p).1.distance(p) < 1e-3, "{k}");
    }
}

#[test]
fn ends_that_meet_become_one_and_doubles_go() {
    let line = |a: DVec2, b: DVec2| Line2 {
        curve: Curve2::Line { a, b },
        help: false,
    };
    let mut lines = vec![
        line(v(0.0, 0.0), v(10.0, 0.0)),
        line(v(10.0, 0.004), v(10.0, 8.0)),
        line(v(10.0, 8.0), v(0.0, 0.003)),
        line(v(10.0, 0.0), v(0.0, 0.0)),
        line(v(3.0, 3.0), v(3.0, 3.0)),
    ];
    tidy(&mut lines);
    assert_eq!(lines.len(), 3);
    let joints = join(&mut lines, 0.01);
    assert_eq!(joints.len(), 3);
    let curves: Vec<_> = lines.iter().map(|l| l.curve.clone()).collect();
    assert_eq!(find_loops(&curves, 1e-9).len(), 1);
}

#[test]
fn what_is_no_drawing_is_said() {
    let key = |name: &str, text: &str| read(name, text.as_bytes()).unwrap_err().key;
    assert_eq!(key("a.svg", "<html></html>"), "err_di_not_svg");
    assert_eq!(key("a.svg", "<svg><g></svg>"), "err_di_not_svg");
    assert_eq!(key("a.svg", "<svg><text>x</text></svg>"), "err_di_empty");
    assert_eq!(key("a.dxf", "hello"), "err_drw_dxf_read");
}
