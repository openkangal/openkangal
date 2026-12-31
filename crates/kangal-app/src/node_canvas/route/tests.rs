// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wires over many arrangements: none crosses a box, those side by side keep
//! apart, trunks split in one place, and only what changed is looked for.

use super::*;
use eframe::egui::{pos2, vec2};

const SIZE: eframe::egui::Vec2 = vec2(170.0, 110.0);

/// Numbers that look like chance and are the same every time.
struct Chance(u64);

impl Chance {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn output(boxes: &Boxes, on: BoxId, row: u64) -> End {
    let at = boxes[&on].right_top() + vec2(0.0, 34.0 + 20.0 * row as f32);
    End { on, at }
}

fn input(boxes: &Boxes, on: BoxId, row: u64) -> End {
    let at = boxes[&on].left_top() + vec2(0.0, 34.0 + 20.0 * row as f32);
    End { on, at }
}

fn net(boxes: &Boxes, from: (BoxId, u64), to: &[(BoxId, u64)]) -> Net {
    Net {
        from: output(boxes, from.0, from.1),
        to: to.iter().map(|t| input(boxes, t.0, t.1)).collect(),
    }
}

fn at(places: &[[f32; 2]]) -> Boxes {
    let of = |(n, p): (usize, &[f32; 2])| (n as BoxId, Rect::from_min_size(pos2(p[0], p[1]), SIZE));
    places.iter().enumerate().map(of).collect()
}

/// Boxes that cover none of the others, `gap` apart at least, anywhere.
fn scattered(chance: &mut Chance, count: usize, gap: f32) -> Boxes {
    let mut out: Vec<Rect> = Vec::new();
    while out.len() < count {
        let side = 260 * (count as f32).sqrt() as u64;
        let min = pos2(chance.below(side) as f32, chance.below(side) as f32);
        let new = Rect::from_min_size(min, SIZE);
        if out.iter().all(|r| !r.expand(gap).intersects(new)) {
            out.push(new);
        }
    }
    (0..).zip(out).collect()
}

/// Nets between boxes by chance, over three inputs and outputs each.
fn wired(chance: &mut Chance, boxes: &Boxes, count: usize) -> Vec<(usize, Net)> {
    let all = boxes.len() as u64;
    let mut free: Vec<(BoxId, u64)> = (0..all).flat_map(|b| [(b, 0), (b, 1), (b, 2)]).collect();
    let mut out = Vec::new();
    for key in 0..count {
        let from = (chance.below(all), chance.below(3));
        let to: Vec<_> = (0..=chance.below(3))
            .filter_map(|_| {
                let n = chance.below(free.len().max(1) as u64) as usize;
                (n < free.len()).then(|| free.swap_remove(n))
            })
            .collect();
        out.push((key, net(boxes, from, &to)));
    }
    out
}

fn crosses(line: &[Pos2], boxes: &Boxes) -> Option<BoxId> {
    // The dots stand on the edges.
    let inner = |r: &Rect| r.shrink(0.5);
    let hits = |r: Rect| {
        let along = |p: &[Pos2]| (0..=20).any(|i| r.contains(p[0].lerp(p[1], i as f32 / 20.0)));
        line.windows(2).any(along)
    };
    let mut all = boxes.iter();
    all.find(|(_, r)| hits(inner(r))).map(|(id, _)| *id)
}

fn all_lines<'a>(
    wiring: &'a Wiring<usize>,
    nets: &'a [(usize, Net)],
) -> impl Iterator<Item = (usize, &'a [Pos2])> {
    nets.iter()
        .flat_map(move |(key, net)| (0..net.to.len()).map(move |to| (*key, wiring.line(key, to))))
}

#[test]
fn no_wire_crosses_a_box_however_the_boxes_stand() {
    for seed in 1..=60u64 {
        let mut chance = Chance(seed * 7919);
        let gap = [4.0, 20.0, 40.0][seed as usize % 3];
        let count = 4 + chance.below(14) as usize;
        let boxes = scattered(&mut chance, count, gap);
        let nets = wired(&mut chance, &boxes, count);
        let mut wiring = Wiring::default();
        wiring.update(boxes.clone(), nets.clone());
        for (key, line) in all_lines(&wiring, &nets) {
            assert!(line.len() > 1, "seed {seed}: net {key} has no way");
            assert_eq!(crosses(line, &boxes), None, "seed {seed}, net {key}");
        }
    }
}

/// Two boxes that nearly touch, and one between their dots: the wire is
/// narrow between the two alone, and goes round the third at a distance.
#[test]
fn near_ends_do_not_bring_a_wire_near_other_boxes() {
    let boxes = at(&[[0.0, 600.0], [175.0, 0.0], [90.0, 300.0]]);
    let mut wiring = Wiring::default();
    let nets = vec![(0, net(&boxes, (0, 0), &[(1, 0)]))];
    wiring.update(boxes.clone(), nets);
    let line = wiring.line(&0, 0);
    assert_eq!(crosses(line, &boxes), None);
    let round = |r: &Rect| r.expand(6.5);
    let between = [(2, round(&boxes[&2]))].into();
    assert_eq!(crosses(line, &between), None, "{line:?}");
}

/// A bend beside the corner of a box is smaller, not over the corner.
#[test]
fn a_bend_leaves_the_corner_of_a_box_free() {
    let path = [pos2(-1.0, 60.0), pos2(-1.0, -1.0), pos2(90.0, -1.0)];
    let boxes = at(&[[0.0, 0.0]]);
    let line = shape::rounded(&path, &[], &boxes);
    let over = |p: &Pos2| p.x > 0.01 && p.y > 0.01;
    assert!(
        line.len() > path.len() && !line.iter().any(over),
        "{line:?}"
    );
}

#[test]
fn a_wire_goes_from_dot_to_dot_and_comes_in_from_the_left() {
    let mut chance = Chance(5);
    let boxes = scattered(&mut chance, 12, 30.0);
    let nets = wired(&mut chance, &boxes, 12);
    let mut wiring = Wiring::default();
    wiring.update(boxes, nets.clone());
    for (key, net) in &nets {
        for (n, end) in net.to.iter().enumerate() {
            let line = wiring.line(key, n);
            assert_eq!((line[0], line[line.len() - 1]), (net.from.at, end.at));
            let last = &line[line.len() - 2..];
            assert!(line[1].x > line[0].x && last[0].x < last[1].x);
            assert_eq!((line[0].y, last[0].y), (line[1].y, last[1].y));
        }
    }
}

/// What is right feeds what is left of it.
#[test]
fn wires_that_run_back_go_round_both_boxes_side_by_side() {
    let boxes = at(&[[0.0, 0.0], [260.0, 0.0]]);
    let nets: Vec<_> = (0..3)
        .map(|r| (r as usize, net(&boxes, (1, r), &[(0, r)])))
        .collect();
    let mut wiring = Wiring::default();
    wiring.update(boxes.clone(), nets.clone());
    let mut lanes = Vec::new();
    for (_, line) in all_lines(&wiring, &nets) {
        assert_eq!(crosses(line, &boxes), None);
        let back = line.windows(2).filter(|p| p[0].x - p[1].x > 100.0);
        let back: Vec<f32> = back.map(|p| p[0].y).collect();
        assert_eq!(back.len(), 1, "one lane back: {line:?}");
        let clear = |r: &Rect| back[0] <= r.top() - 6.9 || back[0] >= r.bottom() + 6.9;
        assert!(boxes.values().all(clear), "{back:?}");
        lanes.push(back[0]);
    }
    lanes.sort_by(f32::total_cmp);
    assert!(
        lanes.windows(2).all(|l| l[1] - l[0] > GAP - 0.1),
        "{lanes:?}"
    );
}

#[test]
fn an_output_with_several_inputs_is_a_trunk_that_splits() {
    // One left, three in a column at the right, one behind them.
    let places = [
        [0.0, 150.0],
        [300.0, 0.0],
        [300.0, 150.0],
        [300.0, 300.0],
        [600.0, 150.0],
    ];
    let boxes = at(&places);
    let to = [(1, 0), (2, 0), (3, 0), (4, 1)];
    let mut wiring = Wiring::default();
    wiring.update(boxes.clone(), vec![(0, net(&boxes, (0, 0), &to))]);
    let splits: Vec<Pos2> = wiring.splits().map(|s| s.1).collect();
    assert!((1..=3).contains(&splits.len()), "{splits:?}");
    // All leave together: they part after the first dot at the earliest.
    let first = splits.iter().map(|p| p.x).fold(f32::MAX, f32::min);
    assert!(first >= boxes[&0].right() + 7.0, "{splits:?}");
    for split in splits {
        let on = (0..to.len()).filter(|n| wiring.line(&0, *n).contains(&split));
        assert!(on.count() >= 1, "{split:?} is on a way");
    }
    for n in 0..to.len() {
        assert_eq!(crosses(wiring.line(&0, n), &boxes), None);
    }
    // One branch less: the others stay.
    let stay: Vec<Path> = [0, 2].map(|n| wiring.line(&0, n).to_vec()).into();
    wiring.update(
        boxes.clone(),
        vec![(0, net(&boxes, (0, 0), &[(1, 0), (3, 0)]))],
    );
    let ends = |l: &[Pos2]| (l[0], l[l.len() - 1]);
    for (n, old) in stay.iter().enumerate() {
        assert_eq!(ends(wiring.line(&0, n)), ends(old));
    }
    wiring.update(boxes.clone(), vec![(0, net(&boxes, (0, 0), &[(1, 0)]))]);
    assert_eq!(wiring.splits().count(), 0);
}

/// Ends of different nets at one height do not run into each other.
#[test]
fn wires_of_different_outputs_do_not_seem_joined() {
    // Two rows of two, wired crosswise: at each height one wire leaves and
    // the other one comes in.
    let boxes = at(&[[0.0, 0.0], [300.0, 0.0], [0.0, 200.0], [300.0, 200.0]]);
    let down = net(&boxes, (0, 0), &[(3, 0)]);
    let up = net(&boxes, (2, 0), &[(1, 0)]);
    let mut wiring = Wiring::default();
    wiring.update(boxes, vec![(0, down), (1, up)]);
    let upright = |key: usize| {
        let line = wiring.line(&key, 0);
        let longest = line.windows(2).max_by(|a, b| {
            let of = |p: &[Pos2]| (p[1].y - p[0].y).abs();
            of(a).total_cmp(&of(b))
        });
        longest.unwrap()[0].x
    };
    assert!((upright(0) - upright(1)).abs() >= GAP - 0.1);
}

#[test]
fn only_wires_near_a_moved_box_are_looked_for_again() {
    // Rows of pairs, far from each other.
    let places: Vec<[f32; 2]> = (0..200)
        .flat_map(|n| [[0.0, 300.0 * n as f32], [400.0, 300.0 * n as f32]])
        .collect();
    let mut boxes = at(&places);
    let nets = |boxes: &Boxes| -> Vec<(usize, Net)> {
        let one = |n: usize| net(boxes, (2 * n as BoxId, 0), &[(2 * n as BoxId + 1, 1)]);
        (0..200).map(|n| (n, one(n))).collect()
    };
    let mut wiring = Wiring::default();
    wiring.update(boxes.clone(), nets(&boxes));
    // A way that is kept is the same piece of memory.
    let found = |w: &Wiring<usize>| -> Vec<*const Path> {
        w.nets.values().map(|l| l.found.as_ptr()).collect()
    };
    let before = found(&wiring);
    let moved = boxes[&21].translate(vec2(30.0, 40.0));
    boxes.insert(21, moved);
    wiring.update(boxes.clone(), nets(&boxes));
    let after = found(&wiring);
    let same = before.iter().zip(&after).filter(|p| p.0 == p.1).count();
    assert!(same >= 199, "{same} of 200 kept");
    assert_eq!(wiring.line(&10, 0).last(), Some(&input(&boxes, 21, 1).at));
}

#[test]
fn boxes_over_each_other_and_places_off_the_canvas_do_no_harm() {
    let mut boxes = at(&[[0.0, 0.0], [20.0, 10.0], [400.0, 0.0], [390.0, 20.0]]);
    let nan = f32::NAN;
    boxes.insert(9, Rect::from_min_size(pos2(nan, 1.0e30), SIZE));
    let mut nets = vec![(0, net(&boxes, (0, 0), &[(2, 0), (1, 0), (9, 0)]))];
    nets.push((1, net(&boxes, (9, 0), &[(0, 0)])));
    let mut wiring = Wiring::default();
    wiring.update(boxes.clone(), nets);
    assert!(wiring.line(&0, 0).len() > 1, "drawn all the same");
    assert!(wiring.line(&0, 2).is_empty() && wiring.line(&1, 0).is_empty());
    assert!(wiring.line(&7, 0).is_empty());
}

/// Two dots in one place, as far out as a number goes: every way ends, in a
/// build that looks for overflow as in one that does not.
#[test]
fn dots_far_out_and_on_each_other_come_to_an_end() {
    for far in [1.0e6, 2.0e7, 1.0e15, 1.0e30, f32::MAX, f32::INFINITY] {
        for sign in [1.0, -1.0] {
            let there = pos2(sign * far, sign * far);
            let mut boxes = at(&[[0.0, 0.0]]);
            boxes.insert(1, Rect::from_min_size(there, SIZE));
            boxes.insert(2, Rect::from_min_size(there, SIZE));
            let dot = |on| End { on, at: there };
            let nets = vec![
                (0, net(&boxes, (0, 0), &[(1, 0), (2, 1)])),
                (1, net(&boxes, (1, 0), &[(0, 0), (2, 0)])),
                (
                    2,
                    Net {
                        from: dot(1),
                        to: vec![dot(1), dot(2)],
                    },
                ),
            ];
            let mut wiring = Wiring::default();
            wiring.update(boxes.clone(), nets.clone());
            for (key, line) in all_lines(&wiring, &nets) {
                assert!(line.iter().all(|p| p.is_finite()), "{far}: net {key}");
            }
        }
    }
}

#[test]
fn a_search_over_any_distance_has_a_way() {
    // Between them a wall that only the slow search goes round.
    for far in [1.0e3f32, 2.0e7, 1.0e18, 1.0e30] {
        let wall = Rect::from_min_max(pos2(0.4 * far, -far), pos2(0.6 * far, far));
        let (start, end) = (pos2(0.0, 0.0), pos2(far, 0.0));
        let found = detour::corners(&[wall], start, end, &mut Effort::default());
        let path = found.unwrap_or_else(|| panic!("{far}: no way"));
        assert_eq!((path[0], path[path.len() - 1]), (start, end));
        let inside = [(0, wall.shrink(0.05 * far))].into();
        assert_eq!(crosses(&path, &inside), None, "{far}: {path:?}");
    }
}

/// The effort runs out: the search ends without a way, and says so.
#[test]
fn a_search_ends_when_the_effort_does() {
    let wall = Rect::from_min_max(pos2(40.0, -100.0), pos2(60.0, 100.0));
    let mut effort = Effort::of(3);
    let found = detour::corners(&[wall], pos2(0.0, 0.0), pos2(100.0, 0.0), &mut effort);
    assert!(found.is_none() && effort.ran_out());
    // The next frame allows more, and never less than one can do with.
    assert!(!effort.more().ran_out() && effort.more().step());
    let mut most = Effort::default();
    assert!(!most.is_the_most());
    (0..10).for_each(|_| most = most.more());
    assert!(most.is_the_most());
    most.step();
    assert!(!most.is_the_most());
}

/// Nothing moves: whatever was not done in one frame is after some more, and
/// then all stays.
#[test]
fn wires_come_to_rest() {
    let mut chance = Chance(77);
    let boxes = scattered(&mut chance, 60, 4.0);
    let nets = wired(&mut chance, &boxes, 60);
    let mut wiring = Wiring::default();
    wiring.update(boxes.clone(), nets.clone());
    let mut frames = 0;
    while wiring.is_rough() {
        frames += 1;
        assert!(frames < 80, "no end");
        wiring.update(boxes.clone(), nets.clone());
    }
    let lines: Vec<Path> = all_lines(&wiring, &nets).map(|l| l.1.to_vec()).collect();
    wiring.update(boxes.clone(), nets.clone());
    let mut same = all_lines(&wiring, &nets).zip(&lines);
    assert!(same.all(|(now, before)| now.1 == before));
    for (key, line) in all_lines(&wiring, &nets) {
        assert_eq!(crosses(line, &boxes), None, "net {key}");
    }
}
