// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar brought down to its two ends, against the same bar whole
//! (docs/design/condensed-parts.md).

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{AnalysisError, Hold, Meshed};
use kangal_condensed::{BendRequest, Motions, Way};
use kangal_geom::brep::Solid;

const SIZE: [f64; 3] = [120.0, 12.0, 6.0];
const DENSITY: f64 = 7.85e-9;

fn bar(solid: &Solid) -> Structure<'_> {
    Structure {
        bodies: vec![body("Bar", solid, STEEL, 4.0)],
        ..Structure::default()
    }
}

fn ends(s: &Structure, stiff: bool) -> Vec<KeptPlace> {
    let [l, b, h] = SIZE;
    let end = |name: &str, x: f64, n: f64| KeptPlace {
        name: name.into(),
        faces: vec![flat(s, 0, [x, 0.5 * b, 0.5 * h], [n, 0.0, 0.0])],
        at: None,
        stiff,
    };
    vec![end("Root", 0.0, -1.0), end("Tip", l, 1.0)]
}

fn plan<'a>(places: &'a [KeptPlace], way: Way, count: usize) -> CondensePlan<'a> {
    CondensePlan {
        places,
        loads: &[],
        way,
        motions: Motions::Count(count),
        bends: None,
        shown: 4,
    }
}

fn condensed(s: &Structure, on: &Meshed, p: &CondensePlan) -> CondensedPart {
    watched(|w| condense_on(s, on, p, w)).unwrap()
}

/// Soft places do not change the part: it swings as the whole one, a little
/// too fast by what was left out.
#[test]
fn a_condensed_bar_swings_as_the_whole_one() {
    let solid = cuboid([0.0; 3], SIZE);
    let s = bar(&solid);
    let on = watched(|w| mesh_structure(&s, w)).unwrap().remove(0);
    let whole = watched(|w| compute_structure_modes_on(&s, &[&on], 4, w)).unwrap();
    let places = ends(&s, false);
    // The fourth tone is the twist. Held at its ends the bar twists in sines, and that
    // of the free ends needs the second of them, the ninth or tenth motion: with 8 the
    // even twist alone is left for it, `√12 / π` = 10 % too high, as was found.
    for (way, count) in [(Way::Held, 12), (Way::Free, 4)] {
        let own = condensed(&s, &on, &plan(&places, way, count));
        assert_eq!(own.motions.len(), 4);
        assert!(own.left_out.unwrap() > *own.kept.last().unwrap());
        for (m, want) in own.motions.iter().zip(&whole.field.modes) {
            let off = m.frequency / want.frequency - 1.0;
            println!("{way:?}: {} Hz, {off:e} too high", m.frequency);
            assert!((-1e-7..0.01).contains(&off), "{off}");
            assert!((m.too_high - off).abs() < 0.2 * off.abs() + 1e-5);
        }
        let middle = DVec3::new(0.0, 6.0, 3.0);
        assert!((own.places[0] - middle).length() < 1e-9);
        let volume: f64 = SIZE.iter().product();
        assert!((own.total / (DENSITY * volume) - 1.0).abs() < 1e-9);
    }
}

/// As a body that bends it has the mass, the centre and the inertia of the
/// solid, and moves its ends as a bar under a force at each.
#[test]
fn a_bending_bar_has_the_mass_of_its_solid() {
    let solid = cuboid([0.0; 3], SIZE);
    let s = bar(&solid);
    let on = watched(|w| mesh_structure(&s, w)).unwrap().remove(0);
    let places = ends(&s, true);
    let mut asked = plan(&places, Way::Held, 4);
    asked.bends = Some(BendRequest {
        most: 40,
        quickest: 1e5,
        stiffens: true,
    });
    let own = condensed(&s, &on, &asked);
    let b = own.bending.unwrap();
    let [l, w, h] = SIZE;
    let mass = DENSITY * l * w * h;
    assert!((b.mass / mass - 1.0).abs() < 1e-9);
    assert!((DVec3::from(b.centre) - 0.5 * DVec3::from(SIZE)).length() < 1e-9);
    let about = [w * w + h * h, l * l + h * h, l * l + w * w].map(|v| mass * v / 12.0);
    for k in 0..3 {
        assert!((b.inertia[k][k] / about[k] - 1.0).abs() < 1e-9);
    }
    // Two places and four motions, less the six as a whole.
    assert_eq!(b.squares.len(), 10);
    assert_eq!((b.pulls.len(), b.places.len()), (6, 2));
    // A pull along the bar, held by its mass: longer by F L / (2 E A).
    let pull = |k: usize| b.places[k].ways.iter().map(|w| w[0]);
    let longer: f64 = (pull(0).zip(pull(1)).zip(&b.squares))
        .map(|((a, c), square)| (c - a) * c / square)
        .sum();
    let want = l / (2.0 * STEEL.young * w * h);
    assert!((longer / want - 1.0).abs() < 0.05, "{longer} for {want}");
}

#[test]
fn what_cannot_be_condensed_says_why() {
    let solid = cuboid([0.0; 3], SIZE);
    let mut s = bar(&solid);
    let on = watched(|w| mesh_structure(&s, w)).unwrap().remove(0);
    let why = |s: &Structure, p: &CondensePlan| match watched(|w| condense_on(s, &on, p, w)) {
        Err(AnalysisError::Condition(why)) => why,
        other => panic!("{other:?}"),
    };
    assert!(why(&s, &plan(&[], Way::Held, 4)).contains("keeps no place"));
    let places = ends(&s, true);
    let twice = [places[0].clone(), places[0].clone()];
    let refused = watched(|w| condense_on(&s, &on, &plan(&twice, Way::Held, 4), w));
    assert!(refused.is_err());
    // Held somewhere it can no longer bend as a free body.
    s.restraints = vec![hold(Hold::Clamp, places[0].faces.clone())];
    let mut asked = plan(&places[1..], Way::Held, 4);
    assert!(watched(|w| condense_on(&s, &on, &asked, w)).is_ok());
    asked.bends = Some(BendRequest {
        most: 40,
        quickest: 1e5,
        stiffens: false,
    });
    assert!(why(&s, &asked).contains("free"));
}
