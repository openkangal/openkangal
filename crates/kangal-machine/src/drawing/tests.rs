// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::plane::{angle_of, length, polar};
use crate::P;
use std::f64::consts::{PI, TAU};

pub(crate) fn iron() -> Arc<BhCurve> {
    let points = [
        [0.05, 0.5e-6],
        [0.1, 1.0e-6],
        [0.4, 1.4e-6],
        [2.0, 1.6e-6],
        [10.0, 1.85e-6],
        [40.0, 2.1e-6],
    ];
    Arc::new(BhCurve::new(&points).unwrap())
}

fn body(name: &str, stuff: Stuff, outlines: Vec<Outline>) -> Body {
    Body {
        name: name.into(),
        stuff,
        outlines,
        turns: None,
        magnet: None,
    }
}

/// A stator with open slots as one outline: a ring whose inside follows the
/// teeth.
fn toothed(slots: usize, [bore, bottom, outside]: [f64; 3], open: f64, turn: f64) -> Outline {
    let step = TAU / slots as f64;
    let mut inside = Vec::new();
    for j in 0..slots {
        let middle = turn + step * j as f64;
        for i in 0..=8 {
            inside.push(polar(
                bottom,
                middle - 0.5 * open + open * f64::from(i) / 8.0,
            ));
        }
        let tooth = step - open;
        for i in 0..=8 {
            inside.push(polar(
                bore,
                middle + 0.5 * open + tooth * f64::from(i) / 8.0,
            ));
        }
    }
    Outline {
        loops: vec![Outline::ring(0.0, outside, 720).loops.remove(0), inside],
    }
}

/// Surface magnets within a slotted stator, all drawn.
pub(crate) fn machine(slots: usize, poles: usize) -> Vec<Body> {
    let step = TAU / slots as f64;
    let open = 0.5 * step;
    let pole = TAU / poles as f64;
    let magnets = (0..poles)
        .map(|k| Outline::arc([22.0, 25.0], pole * (k as f64 + 0.1), 0.8 * pole, 40))
        .collect();
    let copper = (0..slots)
        .map(|j| Outline::arc([27.5, 37.5], step * j as f64 - 0.45 * open, 0.9 * open, 12))
        .collect();
    vec![
        body(
            "Rotor",
            Stuff::Iron(iron()),
            vec![Outline::ring(8.0, 22.0, 720)],
        ),
        body(
            "Magnets",
            Stuff::Magnet {
                permeability: 1.05,
                remanence: 1.2e-6,
            },
            magnets,
        ),
        body(
            "Stator",
            Stuff::Iron(iron()),
            vec![toothed(slots, [26.0, 38.0, 45.0], open, 0.0)],
        ),
        body("Copper", Stuff::Conductor { permeability: 1.0 }, copper),
    ]
}

pub(crate) fn asked(pairs: usize) -> Asked {
    Asked {
        pairs,
        drawn: 1,
        magnetised: Magnetised::Round,
        span: None,
        two_layers: true,
        in_slot: 20.0,
        size: None,
        off: 2e-3,
        whole: false,
    }
}

#[test]
fn a_whole_machine_is_read_and_cut_to_what_repeats() {
    let m = Machine::new(&machine(12, 10), &asked(5)).unwrap();
    assert_eq!((m.slots, m.plan.sectors, m.plan.opposite), (12, 2, true));
    assert!(m.plan.inner_turns);
    assert!((m.plan.gap[0] - 25.0).abs() < 1e-6 && (m.plan.gap[1] - 26.0).abs() < 0.01);
    assert_eq!(m.winding.as_ref().unwrap().span, 1);
    // The magnets change from pole to pole and point outwards or inwards.
    let north = |r: &&Region| matches!(r.filling.magnet, Some(Magnet::Round(b)) if b > 0.0);
    assert_eq!(m.plan.inner.iter().filter(north).count(), 5);
    // Two poles in each of the four parts of a 24/8 machine: the same field.
    let m = Machine::new(&machine(24, 8), &asked(4)).unwrap();
    assert_eq!((m.plan.sectors, m.plan.opposite), (8, true));
    let m = Machine::new(&machine(9, 8), &asked(4)).unwrap();
    assert_eq!(m.plan.sectors, 1);
}

#[test]
fn a_drawn_part_is_the_same_as_the_whole() {
    // Half of a 12/10 machine, from tooth to tooth and between two magnets.
    let whole = machine(12, 10);
    let mut half = whole.clone();
    let upper = |o: &Outline| angle_of(o.area().1) > -0.01 - 0.0;
    half[1].outlines.retain(|o| angle_of(o.area().1) > 0.0);
    half[3].outlines.retain(upper);
    half[3].outlines.retain(|o| angle_of(o.area().1) < PI - 0.1);
    let from = -TAU / 24.0;
    let cut = |o: &Outline, start: f64| {
        // The half of the rings between two rays.
        let mut l: Vec<P> = Vec::new();
        for (k, r) in o.loops.iter().enumerate() {
            let way = |p: &P| crate::plane::wrapped(angle_of(*p) - start, TAU);
            let first = (0..r.len())
                .min_by(|a, b| way(&r[*a]).total_cmp(&way(&r[*b])))
                .unwrap();
            let round = (0..r.len()).map(|i| r[(first + i) % r.len()]);
            let mut own: Vec<P> = round.take_while(|p| way(p) <= PI).collect();
            let ends = [length(own[0]), length(own[own.len() - 1])];
            own.insert(0, polar(ends[0], start));
            own.push(polar(ends[1], start + PI));
            if k == 1 {
                own.reverse();
            }
            l.extend(own);
        }
        Outline { loops: vec![l] }
    };
    half[0].outlines = vec![cut(&Outline::ring(8.0, 22.0, 720), 0.0)];
    half[2].outlines = vec![cut(&half[2].outlines[0].clone(), from)];
    let of_half = Asked {
        drawn: 2,
        ..asked(5)
    };
    let m = Machine::new(&half, &of_half).unwrap();
    assert_eq!((m.slots, m.plan.sectors), (12, 2));
    assert!((m.plan.start[0]).abs() < 1e-3, "{:?}", m.plan.start);
    assert!(crate::plane::apart(m.plan.start[1], from).abs() < 2e-2);
    // A quarter does not hold a whole number of poles.
    let bad = Asked {
        drawn: 4,
        ..asked(5)
    };
    assert!(Machine::new(&half, &bad).is_err());
}

#[test]
fn what_does_not_fit_is_told() {
    let all = machine(12, 10);
    let why = |b: &[Body], a: &Asked| Machine::new(b, a).unwrap_err().to_string();
    assert!(why(&all, &asked(4)).contains("8 poles"));
    assert!(why(&all[..3], &asked(5)).contains("carries current"));
    assert!(why(&[all[0].clone(), all[2].clone(), all[3].clone()], &asked(5)).contains("magnet"));
    let mut touching = all.clone();
    touching[0].outlines = vec![Outline::ring(8.0, 27.0, 720)];
    assert!(why(&touching, &asked(5)).contains("free ring"));
}
