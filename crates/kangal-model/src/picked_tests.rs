// SPDX-License-Identifier: AGPL-3.0-or-later
//! Picks on boxes whose faces nothing but a number tells apart, as those of
//! a graph are.

use super::*;
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role, SubName};
use crate::sketch::ElementId;
use kangal_kernel::geom::Frame;

/// The element of a face that node 7 of a graph gave.
const OF_GRAPH: u32 = 0x4000_0007;

/// A cube of 10 with its low corner at `at`, its faces numbered from `first`
/// round.
fn cube(at: DVec3, element: u32, first: usize) -> (Solid, Vec<FaceName>) {
    let frame = Frame {
        origin: at,
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    };
    let solid = kangal_kernel::primitive::make_box(&frame, 10.0, 10.0, 10.0).unwrap();
    let names = (0..6).map(|i| {
        let piece = ((i + first) % 6) as u32;
        FaceName::new(FeatureId(3), Role::Side, ElementId(element), piece)
    });
    (solid, names.collect())
}

fn named((solid, faces): &(Solid, Vec<FaceName>)) -> Named<'_> {
    Named {
        solid,
        faces,
        merged: &[],
        lone: &[],
        moved: None,
    }
}

fn found(on: &(Solid, Vec<FaceName>), name: &SubName) -> Result<SubRef, &'static str> {
    crate::body::resolve_named(&named(on), name, None)
}

#[test]
fn a_face_numbered_anew_is_followed() {
    let before = cube(DVec3::ZERO, OF_GRAPH, 0);
    let after = cube(DVec3::ZERO, OF_GRAPH, 2);
    for f in 0..6 {
        let name = named(&before).name_of(SubRef::Face(f));
        assert_eq!(found(&before, &name), Ok(SubRef::Face(f)));
        assert_eq!(found(&after, &name), Ok(SubRef::Face(f)));
        // The number alone, says another one.
        let mut old = name.clone();
        old.set_seen(None);
        assert_ne!(found(&after, &old), Ok(SubRef::Face(f)));
    }
    // So are edges and corners.
    for e in 0..12 {
        let name = named(&before).name_of(SubRef::Edge(e));
        assert_eq!(found(&after, &name), Ok(SubRef::Edge(e)));
    }
    for v in 0..8 {
        let name = named(&before).name_of(SubRef::Vertex(v));
        assert_eq!(found(&after, &name), Ok(SubRef::Vertex(v)));
    }
}

#[test]
fn one_of_two_as_near_is_lost() {
    // Its edge from the origin along X lies in the middle of the other cube.
    let before = cube(DVec3::ZERO, OF_GRAPH, 0);
    let along = (0..12).find(|&e| {
        let edge = &before.0.edges[e];
        edge.eval(0.5 * (edge.t0 + edge.t1))
            .distance(DVec3::X * 5.0)
            < 1e-9
    });
    let name = named(&before).name_of(SubRef::Edge(along.unwrap()));
    let around = cube(DVec3::new(0.0, -5.0, -5.0), OF_GRAPH, 1);
    assert_eq!(found(&around, &name), Err("err_ref_ambiguous"));
    // Moved a little it is still the nearest by far.
    let beside = cube(DVec3::new(0.0, -0.5, 0.5), OF_GRAPH, 1);
    assert_eq!(found(&beside, &name), Ok(SubRef::Edge(along.unwrap())));
}

/// A cube whose first `sides` faces are numbered as the sides of a list, from
/// `first` round; the others have another role.
fn listed(sides: usize, first: usize) -> (Solid, Vec<FaceName>) {
    let mut out = cube(DVec3::ZERO, 1, 0);
    for (i, name) in out.1.iter_mut().enumerate() {
        let number = (i + first) % sides + 1;
        name.piece = 0;
        name.element = ElementId(number as u32);
        if i >= sides {
            (name.role, name.element) = (Role::EndCap, ElementId(i as u32));
        }
    }
    out
}

#[test]
fn a_name_that_stands_alone_says_that_it_was_whole() {
    let whole = listed(6, 0);
    for f in 0..6 {
        let name = named(&whole).name_of(SubRef::Face(f));
        assert_eq!(name.seen().map(|s| (s.of, s.made)), Some((1, 6)));
        assert!(!name.rests_on_number());
    }
    // An edge says where it lay, and is found by its faces all the same.
    let edge = named(&whole).name_of(SubRef::Edge(0));
    assert_eq!(edge.seen().map(|s| s.of), Some(1));
    assert!(!edge.rests_on_number());
}

/// Surfaces number their faces by their place in a list.
#[test]
fn a_face_of_a_list_is_followed_when_the_list_grew() {
    let (before, grew) = (listed(4, 0), listed(6, 2));
    for f in 0..4 {
        let name = named(&before).name_of(SubRef::Face(f));
        assert_eq!(found(&grew, &name), Ok(SubRef::Face(f)));
    }
    // As many as before: the number is the name.
    let turned = listed(4, 1);
    let name = named(&before).name_of(SubRef::Face(1));
    assert_eq!(found(&turned, &name), Ok(SubRef::Face(0)));
}

/// What a product shows is described and found in the part's own place.
#[test]
fn a_moved_part_is_the_same_part() {
    let part = cube(DVec3::ZERO, OF_GRAPH, 0);
    let away = kangal_kernel::transform::Transform::translation(DVec3::new(30.0, 4.0, 0.0));
    let shown = (part.0.transformed(&away), part.1.clone());
    let there = Named {
        moved: Some(&away),
        ..named(&shown)
    };
    for f in 0..6 {
        let name = there.name_of(SubRef::Face(f));
        assert_eq!(found(&part, &name), Ok(SubRef::Face(f)));
    }
}

/// Where a face lies is told to the person, and compared.
#[test]
fn the_place_of_a_face_is_the_middle_of_its_outline() {
    let on = cube(DVec3::new(3.0, 0.0, 0.0), OF_GRAPH, 0);
    let on = named(&on);
    for f in 0..6 {
        let seen = *on.name_of(SubRef::Face(f)).seen().unwrap();
        let middle = kangal_kernel::measure::face_properties(on.solid, f)
            .unwrap()
            .centroid;
        let off = DVec3::from_array(seen.at).distance(middle);
        assert!(off < 1e-6, "face {f}: {:?}, not {middle}", seen.at);
        assert_eq!(seen.size, 40.0);
    }
}

/// Two faces in one place, as a body with a double wall has them.
fn double() -> (Solid, Vec<FaceName>) {
    let mut on = cube(DVec3::ZERO, OF_GRAPH, 0);
    let twin = on.0.faces[2].clone();
    on.0.faces.push(twin);
    on.1.push(FaceName {
        piece: 6,
        ..on.1[2]
    });
    on
}

#[test]
fn of_two_in_one_place_none_is_taken() {
    let single = cube(DVec3::ZERO, OF_GRAPH, 0);
    let double = double();
    let on = named(&double);
    let all: Vec<SubRef> = (0..7).map(SubRef::Face).collect();
    let mut seen = *named(&single).name_of(SubRef::Face(2)).seen().unwrap();
    for size in [seen.size, seen.size * 1.2] {
        seen.size = size;
        let found = follow(&on, &seen, &all, None, true);
        assert_eq!(found, Err("err_ref_ambiguous"), "{size}");
    }
    // Nor does a number say it, whichever of the two has it.
    seen.of = 7;
    for f in [2, 6] {
        let found = follow(&on, &seen, &all, Some(SubRef::Face(f)), false);
        assert_eq!(found, Err("err_ref_ambiguous"), "face {f}");
    }
    // Another one is found as ever.
    let other = *on.name_of(SubRef::Face(4)).seen().unwrap();
    let found = follow(&on, &other, &all, None, true);
    assert_eq!(found, Ok(SubRef::Face(4)));
}

#[test]
fn among_none_nothing_is_found() {
    let on = cube(DVec3::ZERO, OF_GRAPH, 0);
    let on = named(&on);
    let mut seen = *on.name_of(SubRef::Face(0)).seen().unwrap();
    for of in [1, 6] {
        seen.of = of;
        for only_number in [true, false] {
            let found = follow(&on, &seen, &[], None, only_number);
            assert_eq!(found, Err("err_ref_missing"));
        }
    }
    assert!(!are_pieces(&on, &[], &[]));
}

/// What has no place is not described, for no file can hold it, and is not
/// taken for another.
#[test]
fn what_is_no_number_is_no_place() {
    let on = cube(DVec3::ZERO, OF_GRAPH, 0);
    let seen = *named(&on).name_of(SubRef::Vertex(0)).seen().unwrap();
    let mut broken = on.clone();
    broken.0.vertices[0] = DVec3::NAN;
    let name = named(&broken).name_of(SubRef::Vertex(0));
    assert!(name.seen().is_none());
    let all: Vec<SubRef> = (0..8).map(SubRef::Vertex).collect();
    let found = follow(&named(&broken), &seen, &all, Some(all[0]), true);
    assert!(found.is_err(), "{found:?}");
    let look = Look::of(&named(&on), SubRef::Face(0));
    let lost = Look {
        size: f64::NAN,
        ..look
    };
    assert!(!look.is_comparable(&lost) && !lost.is_comparable(&look));
}
