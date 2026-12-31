// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of which element goes on with which curve of its source.

use super::*;

fn line(x: f64) -> SketchEntity {
    SketchEntity::Line {
        a: DVec2::new(x, 0.0),
        b: DVec2::new(x, 10.0),
    }
}

#[test]
fn each_element_takes_the_curve_nearest_to_where_it_was() {
    let (left, right) = (line(-5.0), line(5.0));
    // The tube grew, and its lines come in the other order.
    let found = [line(7.0), line(-7.0)];
    let any = |_: usize, _: &SketchEntity| true;
    assert_eq!(assign(&[&left, &right], &found, &any), [Some(1), Some(0)]);
    // Both nearer to one of them: still one each.
    let found = [line(4.0), line(30.0)];
    assert_eq!(assign(&[&left, &right], &found, &any), [Some(1), Some(0)]);
}

#[test]
fn an_element_without_a_curve_is_left_over() {
    let any = |_: usize, _: &SketchEntity| true;
    let found = [line(4.0)];
    assert_eq!(
        assign(&[&line(-5.0), &line(5.0)], &found, &any),
        [None, Some(0)]
    );
}
