// SPDX-License-Identifier: AGPL-3.0-or-later
//! What reads what, as a picture: things in layers, each below all it reads,
//! with few crossing lines (docs/design/small-helps.md, "The net"). The way
//! of K. Sugiyama and others (1981): layers, helper points on long lines, order
//! by the mean of the neighbours.

/// Rounds of ordering, down and up.
const ROUNDS: usize = 8;
/// Rounds of moving to the mean of the neighbours.
const PLACINGS: usize = 4;

/// The picture of a net.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    /// The lines drawn: what is read, who reads it.
    pub arcs: Vec<[usize; 2]>,
    /// The points each line runs through, in the order of `arcs`.
    pub lines: Vec<Vec<[f64; 2]>>,
    /// The place of each thing: along its layer, and the layer.
    pub at: Vec<[f64; 2]>,
    /// Things that read each other in a ring; the net is not drawn then.
    pub ring: Vec<usize>,
}

/// The layer of each thing (0 reads nothing), or those in a ring.
fn layers(reads: &[Vec<usize>]) -> Result<Vec<usize>, Vec<usize>> {
    let mut layer: Vec<Option<usize>> = vec![None; reads.len()];
    let mut left: Vec<usize> = (0..reads.len()).collect();
    while !left.is_empty() {
        let before = left.len();
        left.retain(|&b| {
            let above = reads[b].iter().map(|&a| layer[a].map(|l| l + 1));
            let deepest = above.collect::<Option<Vec<usize>>>();
            let Some(all) = deepest else {
                return true;
            };
            layer[b] = Some(all.into_iter().max().unwrap_or(0));
            false
        });
        if left.len() == before {
            return Err(left);
        }
    }
    Ok(layer.into_iter().flatten().collect())
}

/// The lines without those another way leads along, unless `all`.
fn arcs(reads: &[Vec<usize>], layer: &[usize], all: bool) -> Vec<[usize; 2]> {
    let n = reads.len();
    // Everything each thing reads, directly or not.
    let mut under = vec![vec![false; n]; n];
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| layer[i]);
    for &b in &order {
        for &a in &reads[b] {
            let of_a = under[a].clone();
            under[b][a] = true;
            for (k, on) in of_a.into_iter().enumerate() {
                under[b][k] |= on;
            }
        }
    }
    let mut out: Vec<[usize; 2]> = Vec::new();
    for (b, of) in reads.iter().enumerate() {
        for &a in of {
            let round_about = of.iter().any(|&c| c != a && under[c][a]);
            if (all || !round_about) && !out.contains(&[a, b]) {
                out.push([a, b]);
            }
        }
    }
    out
}

/// How often lines between two layers cross; each line as its places above
/// and below.
fn crossings(lines: &[(usize, usize)]) -> usize {
    let cross = |(a, b): (usize, usize), (c, d): (usize, usize)| a < c && b > d || a > c && b < d;
    (0..lines.len())
        .map(|i| {
            (i + 1..lines.len())
                .filter(|&j| cross(lines[i], lines[j]))
                .count()
        })
        .sum()
}

/// The layers in work: rows of points, some of them helpers on long lines.
struct Rows {
    rows: Vec<Vec<usize>>,
    /// The neighbours above and below of each point.
    above: Vec<Vec<usize>>,
    below: Vec<Vec<usize>>,
}

impl Rows {
    fn places(&self) -> Vec<usize> {
        let mut at = vec![0; self.above.len()];
        for row in &self.rows {
            for (k, &p) in row.iter().enumerate() {
                at[p] = k;
            }
        }
        at
    }

    fn crossings(&self) -> usize {
        let at = self.places();
        let between = |row: &Vec<usize>| {
            let down = |&p: &usize| self.below[p].iter().map(move |&q| (p, q));
            let lines: Vec<_> = row
                .iter()
                .flat_map(down)
                .map(|(p, q)| (at[p], at[q]))
                .collect();
            crossings(&lines)
        };
        self.rows.iter().map(between).sum()
    }

    /// Orders `row` by the mean place of the neighbours on one side.
    fn order(&mut self, row: usize, from_above: bool) {
        let at = self.places();
        let side = if from_above { &self.above } else { &self.below };
        let mean = |p: &usize| {
            let of = &side[*p];
            match of.len() {
                0 => at[*p] as f64,
                n => of.iter().map(|&q| at[q] as f64).sum::<f64>() / n as f64,
            }
        };
        let mut sorted: Vec<(f64, usize)> = self.rows[row].iter().map(|p| (mean(p), *p)).collect();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.rows[row] = sorted.into_iter().map(|s| s.1).collect();
    }

    fn untangle(&mut self) {
        let mut best = (self.crossings(), self.rows.clone());
        for round in 0..ROUNDS {
            if best.0 == 0 {
                break;
            }
            let n = self.rows.len();
            if round % 2 == 0 {
                (1..n).for_each(|k| self.order(k, true));
            } else {
                (0..n.saturating_sub(1))
                    .rev()
                    .for_each(|k| self.order(k, false));
            }
            let now = self.crossings();
            if now < best.0 {
                best = (now, self.rows.clone());
            }
        }
        self.rows = best.1;
    }

    /// The place along its row of every point, at least 1 apart.
    fn spread(&self) -> Vec<f64> {
        let mut x = vec![0.0; self.above.len()];
        for row in &self.rows {
            let middle = (row.len() as f64 - 1.0) / 2.0;
            for (k, &p) in row.iter().enumerate() {
                x[p] = k as f64 - middle;
            }
        }
        for _ in 0..PLACINGS {
            for row in &self.rows {
                let wanted: Vec<f64> = (row.iter())
                    .map(|&p| {
                        let near = || self.above[p].iter().chain(&self.below[p]);
                        match near().count() {
                            0 => x[p],
                            n => near().map(|&q| x[q]).sum::<f64>() / n as f64,
                        }
                    })
                    .collect();
                // From the middle outwards.
                let middle = row.len() / 2;
                for k in middle..row.len() {
                    let least = (k > middle).then(|| x[row[k - 1]] + 1.0);
                    x[row[k]] = least.map_or(wanted[k], |l| wanted[k].max(l));
                }
                for k in (0..middle).rev() {
                    x[row[k]] = wanted[k].min(x[row[k + 1]] - 1.0);
                }
            }
        }
        x
    }
}

impl Net {
    /// The net of things that read others: `reads[b]` are those `b` reads.
    /// `all` draws also the lines that another way makes needless.
    pub fn of(reads: &[Vec<usize>], all: bool) -> Net {
        let layer = match layers(reads) {
            Ok(layer) => layer,
            Err(ring) => {
                return Net {
                    ring,
                    ..Net::default()
                }
            }
        };
        let arcs = arcs(reads, &layer, all);
        let depth = layer.iter().max().map_or(0, |l| l + 1);
        let mut rows = Rows {
            rows: vec![Vec::new(); depth],
            above: vec![Vec::new(); reads.len()],
            below: vec![Vec::new(); reads.len()],
        };
        let mut level = layer.clone();
        for (i, l) in layer.iter().enumerate() {
            rows.rows[*l].push(i);
        }
        let mut chains = Vec::with_capacity(arcs.len());
        for &[a, b] in &arcs {
            let mut chain = vec![a];
            for l in layer[a] + 1..layer[b] {
                let helper = rows.above.len();
                rows.above.push(Vec::new());
                rows.below.push(Vec::new());
                rows.rows[l].push(helper);
                level.push(l);
                chain.push(helper);
            }
            chain.push(b);
            for pair in chain.windows(2) {
                rows.below[pair[0]].push(pair[1]);
                rows.above[pair[1]].push(pair[0]);
            }
            chains.push(chain);
        }
        rows.untangle();
        let x = rows.spread();
        let place = |p: &usize| [x[*p], level[*p] as f64];
        Net {
            lines: (chains.iter())
                .map(|c| c.iter().map(place).collect())
                .collect(),
            at: (0..reads.len()).map(|i| place(&i)).collect(),
            arcs,
            ring: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sketch1, Pad, Plane, Sketch2, Pocket, Fillet, Axis, Pattern.
    fn part() -> Vec<Vec<usize>> {
        vec![
            vec![],
            vec![0],
            vec![1],
            vec![2],
            vec![1, 3],
            vec![1, 4],
            vec![1],
            vec![4, 6, 5],
        ]
    }

    #[test]
    fn needless_lines_are_left_out_and_layers_follow() {
        let net = Net::of(&part(), false);
        assert_eq!(net.arcs.len(), 8);
        for gone in [[1, 4], [1, 5], [4, 7]] {
            assert!(!net.arcs.contains(&gone), "{gone:?}");
        }
        let layers: Vec<f64> = net.at.iter().map(|p| p[1]).collect();
        assert_eq!(layers, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 2.0, 6.0]);
        assert_eq!(Net::of(&part(), true).arcs.len(), 11);
        // The line from Axis to Pattern runs through three helper points.
        let long = net.arcs.iter().position(|a| *a == [6, 7]).unwrap();
        assert_eq!(net.lines[long].len(), 5);
    }

    #[test]
    fn one_ordering_takes_all_crossings_away() {
        // a b c d over p q r.
        let mut rows = Rows {
            rows: vec![vec![0, 1, 2, 3], vec![4, 5, 6]],
            above: vec![vec![]; 7],
            below: vec![vec![]; 7],
        };
        for (a, b) in [(0, 6), (1, 5), (2, 4), (3, 4), (1, 6)] {
            rows.below[a].push(b);
            rows.above[b].push(a);
        }
        assert_eq!(rows.crossings(), 7);
        rows.untangle();
        assert_eq!(rows.rows[1], [6, 5, 4]);
        assert_eq!(rows.crossings(), 0);
    }

    #[test]
    fn a_ring_is_named_and_nothing_overlaps() {
        assert_eq!(Net::of(&[vec![1], vec![0], vec![]], false).ring, [0, 1]);
        let net = Net::of(&part(), true);
        for (i, a) in net.at.iter().enumerate() {
            for b in &net.at[i + 1..] {
                assert!(a[1] != b[1] || (a[0] - b[0]).abs() > 1.0 - 1e-9);
            }
        }
    }
}
