// SPDX-License-Identifier: AGPL-3.0-or-later
//! A system of unknowns and equations: substitution, decomposition, solving and
//! diagnosis (docs/design/solver.md §5, §6).
//!
//! Solving runs in three stages:
//! 1. **Substitution.** Equations that only say two unknowns are equal
//!    (horizontal, vertical, coincident) merge those unknowns into one, and an
//!    unknown equal to a fixed one becomes fixed. Sketches are full of such
//!    equations, so this shrinks the problem a lot and makes it better
//!    conditioned.
//! 2. **Decomposition** of the remaining unknowns into connected components.
//! 3. **Damped Newton** with minimum-norm steps per component, then the
//!    rank-based diagnosis.

use crate::equation::{Equation, Kind};
use crate::linalg::Qrcp;
use crate::ParamId;

/// How far a group of unknowns is defined, with the colour of its elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    /// Every unknown is determined and no equation is redundant (green).
    Iso,
    /// Some unknowns are free (white).
    Under,
    /// Solved, but some equations are redundant (purple).
    Over,
    /// The equations cannot all hold (red). Nothing was moved.
    Inconsistent,
}

/// Solver settings.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Largest acceptable residual of a hard equation, in millimetres or
    /// radians (it grows only for coordinates far beyond 10 m).
    pub tolerance: f64,
    pub max_iterations: usize,
    /// Try removing constraints to name the culprits of a failure.
    pub find_conflicts: bool,
    /// Compute degrees of freedom, determined unknowns and redundant
    /// constraints. Off while dragging, where only the new positions matter.
    pub diagnose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            tolerance: 1e-9,
            max_iterations: 50,
            find_conflicts: true,
            diagnose: true,
        }
    }
}

/// A connected group of free unknowns and the equations that link them.
#[derive(Clone, Debug)]
pub struct Component {
    /// The unknowns of the group (all of them, including those merged by
    /// substitution), sorted.
    pub params: Vec<ParamId>,
    /// Indices into the system's equations (hard and soft, substituted ones too).
    pub equations: Vec<usize>,
    pub converged: bool,
    pub iterations: usize,
    /// Free unknowns minus the rank of the hard equations. This and the fields
    /// below are only meaningful when the solve ran with `Options::diagnose`.
    pub dof: usize,
    pub status: Status,
    /// For each unknown of `params`: does the solution leave it no freedom?
    pub determined: Vec<bool>,
    /// Tags of constraints that take part in a redundancy (any one of them could
    /// be removed without changing what is defined).
    pub redundant: Vec<u32>,
    /// Tags of constraints whose removal lets the rest be solved.
    pub conflicting: Vec<u32>,
}

/// The result of [`System::solve`].
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub components: Vec<Component>,
    /// Unknowns that equalities tied to fixed values; fully determined.
    pub pinned: Vec<ParamId>,
}

impl Report {
    /// The worst status of all components (`Iso` for an empty system).
    pub fn status(&self) -> Status {
        self.components
            .iter()
            .map(|c| c.status)
            .max()
            .unwrap_or(Status::Iso)
    }

    pub fn converged(&self) -> bool {
        self.components.iter().all(|c| c.converged)
    }

    pub fn dof(&self) -> usize {
        self.components.iter().map(|c| c.dof).sum()
    }

    /// Is the unknown determined by the equations (or tied to a fixed value)?
    /// Free unknowns that appear in no equation are not.
    pub fn determined(&self, p: ParamId) -> bool {
        self.pinned.contains(&p)
            || self
                .components
                .iter()
                .any(|c| c.params.binary_search(&p).is_ok_and(|i| c.determined[i]))
    }

    pub fn redundant(&self) -> Vec<u32> {
        let mut t: Vec<u32> = self
            .components
            .iter()
            .flat_map(|c| c.redundant.clone())
            .collect();
        t.sort();
        t.dedup();
        t
    }

    pub fn conflicting(&self) -> Vec<u32> {
        let mut t: Vec<u32> = self
            .components
            .iter()
            .flat_map(|c| c.conflicting.clone())
            .collect();
        t.sort();
        t.dedup();
        t
    }
}

/// Unknowns (some fixed) and equations over them.
#[derive(Clone, Debug, Default)]
pub struct System {
    values: Vec<f64>,
    fixed: Vec<bool>,
    pub equations: Vec<Equation>,
}

/// The two unknowns an equation declares equal, if that is all it says.
fn equality(e: &Equation) -> Option<(ParamId, ParamId)> {
    if e.is_soft() {
        return None;
    }
    match &e.kind {
        Kind::Linear(a)
            if a.constant == 0.0
                && a.terms.len() == 2
                && a.terms[0].1 != 0.0
                && a.terms[0].1 == -a.terms[1].1 =>
        {
            Some((a.terms[0].0, a.terms[1].0))
        }
        _ => None,
    }
}

/// One group of the solve plan: unknowns linked by equations after substitution.
#[derive(Debug, Default)]
pub(crate) struct Group {
    /// Free representatives, sorted: the unknowns the Newton iteration moves.
    pub(crate) unknowns: Vec<ParamId>,
    /// Every free unknown whose representative is in `unknowns`, sorted.
    pub(crate) members: Vec<ParamId>,
    /// Equations still to solve (not substituted).
    pub(crate) equations: Vec<usize>,
    /// Substituted equalities that belong here.
    pub(crate) equalities: Vec<usize>,
    /// Equalities that closed a cycle (consistent, redundant).
    redundant: Vec<usize>,
    /// Equalities between two different fixed values.
    pub(crate) clashes: Vec<usize>,
}

/// The result of substitution and decomposition.
pub(crate) struct Plan {
    /// For each unknown, its representative.
    pub(crate) rep: Vec<usize>,
    pub(crate) groups: Vec<Group>,
    /// Free unknowns tied to fixed values.
    pinned: Vec<ParamId>,
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

impl System {
    pub fn new() -> System {
        System::default()
    }

    /// Adds an unknown with a starting value.
    pub fn param(&mut self, value: f64) -> ParamId {
        self.values.push(value);
        self.fixed.push(false);
        ParamId(self.values.len() - 1)
    }

    /// Adds a known value that equations may read but the solver never moves.
    pub fn fixed(&mut self, value: f64) -> ParamId {
        let p = self.param(value);
        self.fixed[p.0] = true;
        p
    }

    pub fn add(&mut self, equation: Equation) -> usize {
        self.equations.push(equation);
        self.equations.len() - 1
    }

    pub fn value(&self, p: ParamId) -> f64 {
        self.values[p.0]
    }

    pub fn set(&mut self, p: ParamId, value: f64) {
        self.values[p.0] = value;
    }

    pub fn values(&self) -> &[f64] {
        &self.values
    }

    pub fn is_fixed(&self, p: ParamId) -> bool {
        self.fixed[p.0]
    }

    /// Substitution, then decomposition of what is left, over the equations
    /// `active` (all of them unless a conflict search leaves some out).
    pub(crate) fn plan(&self, active: &[usize], options: &Options) -> Plan {
        let n = self.values.len();
        let tol = options.tolerance;
        // 1. Substitution: merge unknowns declared equal. A fixed unknown is
        //    always the representative of its set.
        let mut rep: Vec<usize> = (0..n).collect();
        let mut substituted = vec![false; self.equations.len()];
        let (mut cycles, mut clashes) = (Vec::new(), Vec::new());
        for &i in active {
            let Some((a, b)) = equality(&self.equations[i]) else {
                continue;
            };
            substituted[i] = true;
            let (ra, rb) = (find(&mut rep, a.0), find(&mut rep, b.0));
            if ra == rb {
                cycles.push(i);
                continue;
            }
            // A value that is not a number (or infinite) never satisfies an
            // equality: comparisons are written so that NaN fails them, and
            // a free unknown is not tied to such a value (it would become
            // NaN and count as pinned) but the equality clashes.
            let usable = |r: usize| self.values[r].is_finite();
            match (self.fixed[ra], self.fixed[rb]) {
                (true, true) => {
                    if (self.values[ra] - self.values[rb]).abs() <= tol && usable(ra) && usable(rb)
                    {
                        cycles.push(i);
                    } else {
                        clashes.push(i);
                    }
                }
                (true, false) if !usable(ra) => clashes.push(i),
                (false, true) if !usable(rb) => clashes.push(i),
                (true, false) => rep[rb] = ra,
                (false, true) => rep[ra] = rb,
                (false, false) => {
                    let (keep, drop) = (ra.min(rb), ra.max(rb));
                    rep[drop] = keep;
                }
            }
        }
        for i in 0..n {
            rep[i] = find(&mut rep, i);
        }
        let free_reps = |e: &Equation| -> Vec<usize> {
            let mut r: Vec<usize> = e
                .params()
                .iter()
                .map(|p| rep[p.0])
                .filter(|&r| !self.fixed[r])
                .collect();
            r.sort();
            r.dedup();
            r
        };

        // 2. Decomposition of the free representatives by the other equations.
        let mut parent: Vec<usize> = (0..n).collect();
        for &i in active {
            if substituted[i] {
                continue;
            }
            let r = free_reps(&self.equations[i]);
            for w in r.windows(2) {
                let (a, b) = (find(&mut parent, w[0]), find(&mut parent, w[1]));
                if a != b {
                    parent[a.max(b)] = a.min(b);
                }
            }
        }
        let mut groups: Vec<Group> = Vec::new();
        let mut group_of = vec![usize::MAX; n];
        let mut group_for = |root: usize, groups: &mut Vec<Group>| {
            if group_of[root] == usize::MAX {
                group_of[root] = groups.len();
                groups.push(Group::default());
            }
            group_of[root]
        };
        for &i in active {
            if substituted[i] {
                continue;
            }
            match free_reps(&self.equations[i]).first() {
                Some(&r) => {
                    let root = find(&mut parent, r);
                    let g = group_for(root, &mut groups);
                    groups[g].equations.push(i);
                }
                None => groups.push(Group {
                    equations: vec![i],
                    ..Group::default()
                }),
            }
        }
        let mut pinned = Vec::new();
        for (p, &r) in rep.iter().enumerate() {
            if self.fixed[p] {
                continue;
            }
            if self.fixed[r] {
                pinned.push(ParamId(p));
                continue;
            }
            let root = find(&mut parent, r);
            let g = group_for(root, &mut groups);
            groups[g].members.push(ParamId(p));
            if r == p {
                groups[g].unknowns.push(ParamId(p));
            }
        }
        // Equalities go with the group of their unknowns; those between fixed
        // values form groups of their own when they matter.
        let mut fixed_only = Group::default();
        for &i in active.iter().filter(|&&i| substituted[i]) {
            let (a, _) = equality(&self.equations[i]).expect("substituted");
            let r = rep[a.0];
            let g = if self.fixed[r] {
                None
            } else {
                Some(group_for(find(&mut parent, r), &mut groups))
            };
            let target = match g {
                Some(g) => &mut groups[g],
                None => &mut fixed_only,
            };
            target.equalities.push(i);
            if cycles.contains(&i) {
                target.redundant.push(i);
            }
            if clashes.contains(&i) {
                target.clashes.push(i);
            }
        }
        if !fixed_only.redundant.is_empty() || !fixed_only.clashes.is_empty() {
            // Keep the equalities that tie unknowns to the fixed values involved
            // in a clash (any of them may be the culprit), and the cycles.
            let involved: Vec<usize> = fixed_only
                .clashes
                .iter()
                .flat_map(|&i| {
                    let (a, b) = equality(&self.equations[i]).expect("equality");
                    [rep[a.0], rep[b.0]]
                })
                .collect();
            fixed_only.equalities.retain(|&i| {
                let (a, b) = equality(&self.equations[i]).expect("equality");
                cycles.contains(&i)
                    || clashes.contains(&i)
                    || involved.contains(&rep[a.0])
                    || involved.contains(&rep[b.0])
            });
            groups.push(fixed_only);
        }
        Plan {
            rep,
            groups,
            pinned,
        }
    }

    /// Solves every component, writing back the values of those that converge.
    pub fn solve(&mut self, options: &Options) -> Report {
        let all: Vec<usize> = (0..self.equations.len()).collect();
        let plan = self.plan(&all, options);
        let mut report = Report {
            components: Vec::new(),
            pinned: plan.pinned.clone(),
        };
        // Start from values that already satisfy the substitutions.
        let mut start = self.values.clone();
        sync(&plan.rep, &mut start);
        // Unknowns tied to fixed values take them, whatever else happens.
        for p in &plan.pinned {
            self.values[p.0] = start[p.0];
        }
        for group in &plan.groups {
            let component = self.solve_group(group, &plan.rep, &start, options);
            report.components.push(component);
        }
        report
    }

    /// The acceptable residual for a group whose unknowns have values `x`.
    fn tolerance(&self, unknowns: &[ParamId], x: &[f64], options: &Options) -> f64 {
        let size = max_abs(unknowns.iter().map(|p| x[p.0]));
        options.tolerance * (size * 1e-4).max(1.0)
    }

    pub(crate) fn hard_residual(&self, equations: &[usize], x: &[f64]) -> f64 {
        max_abs(
            equations
                .iter()
                .filter(|&&i| !self.equations[i].is_soft())
                .map(|&i| self.equations[i].eval(x).0),
        )
    }

    fn all_residual(&self, equations: &[usize], x: &[f64]) -> f64 {
        equations
            .iter()
            .map(|&i| self.equations[i].eval(x).0.powi(2))
            .sum::<f64>()
    }

    /// Columns of `Jᵀ` over the representatives `unknowns` (gradients of merged
    /// unknowns add up on their representative) and the residuals.
    pub(crate) fn jacobian(
        &self,
        unknowns: &[ParamId],
        rep: &[usize],
        equations: &[usize],
        x: &[f64],
    ) -> (Vec<Vec<f64>>, Vec<f64>) {
        let mut cols = Vec::with_capacity(equations.len());
        let mut f = Vec::with_capacity(equations.len());
        for &i in equations {
            let (r, g) = self.equations[i].eval(x);
            let mut col = vec![0.0; unknowns.len()];
            for (p, v) in g {
                if let Ok(k) = unknowns.binary_search(&ParamId(rep[p.0])) {
                    col[k] += v;
                }
            }
            cols.push(col);
            f.push(r);
        }
        (cols, f)
    }

    /// Damped Newton with minimum-norm steps. Returns the values reached,
    /// whether the hard equations hold, and the iterations used.
    pub(crate) fn iterate(
        &self,
        unknowns: &[ParamId],
        rep: &[usize],
        equations: &[usize],
        start: &[f64],
        options: &Options,
    ) -> (Vec<f64>, bool, usize) {
        let mut x = start.to_vec();
        let tol = self.tolerance(unknowns, &x, options);
        if unknowns.is_empty() {
            let ok = self.hard_residual(equations, &x) <= tol;
            return (x, ok, 0);
        }
        for iteration in 0..options.max_iterations {
            let (cols, f) = self.jacobian(unknowns, rep, equations, &x);
            let hard_ok = self.hard_residual(equations, &x) <= tol;
            let qr = Qrcp::new(unknowns.len(), &cols);
            let rhs: Vec<f64> = f.iter().map(|v| -v).collect();
            let step = qr.min_norm_solve(&rhs);
            let step_size = max_abs(step.iter().copied());
            // Newton converges quadratically: go on until the step is far below
            // the tolerance, so solutions are exact to rounding.
            if hard_ok && step_size <= tol * 1e-3 {
                return (x, true, iteration);
            }
            let before = self.all_residual(equations, &x);
            let mut t = 1.0;
            let mut accepted = false;
            for _ in 0..30 {
                let mut trial = x.clone();
                for (k, p) in unknowns.iter().enumerate() {
                    trial[p.0] += t * step[k];
                }
                sync(rep, &mut trial);
                let after = self.all_residual(equations, &trial);
                if after.is_finite() && (after < before || after <= tol * tol) {
                    x = trial;
                    accepted = true;
                    // A full, small Newton step: the next one would be about its
                    // square, so stop without another factorisation.
                    if t == 1.0
                        && step_size <= tol * 1e3
                        && self.hard_residual(equations, &x) <= tol * 1e-3
                    {
                        return (x, true, iteration + 1);
                    }
                    break;
                }
                t *= 0.5;
            }
            if !accepted {
                // Stalled: a local minimum that is not a solution, or done.
                let ok = self.hard_residual(equations, &x) <= tol;
                return (x, ok, iteration + 1);
            }
        }
        let ok = self.hard_residual(equations, &x) <= tol;
        (x, ok, options.max_iterations)
    }

    fn solve_group(
        &mut self,
        group: &Group,
        rep: &[usize],
        start: &[f64],
        options: &Options,
    ) -> Component {
        let (x, solved, iterations) =
            self.iterate(&group.unknowns, rep, &group.equations, start, options);
        let converged = solved && group.clashes.is_empty();
        let mut equations: Vec<usize> = group
            .equations
            .iter()
            .chain(&group.equalities)
            .copied()
            .collect();
        equations.sort();
        let tag_of = |i: &usize| self.equations[*i].tag;
        let mut component = Component {
            params: group.members.clone(),
            equations,
            converged,
            iterations,
            dof: 0,
            status: if converged {
                Status::Iso
            } else {
                Status::Inconsistent
            },
            determined: vec![false; group.members.len()],
            redundant: Vec::new(),
            conflicting: Vec::new(),
        };
        if options.diagnose {
            let hard: Vec<usize> = group
                .equations
                .iter()
                .copied()
                .filter(|&i| !self.equations[i].is_soft())
                .collect();
            let at = if converged { &x } else { start };
            let (cols, _) = self.jacobian(&group.unknowns, rep, &hard, at);
            let qr = Qrcp::new(group.unknowns.len(), &cols);
            let cover = qr.row_coverage();
            component.dof = group.unknowns.len() - qr.rank;
            component.determined = group
                .members
                .iter()
                .map(|m| {
                    let r = ParamId(rep[m.0]);
                    let k = group.unknowns.binary_search(&r).expect("member of group");
                    cover[k] > 1.0 - 1e-8
                })
                .collect();
            let mut redundant: Vec<u32> = group.redundant.iter().map(tag_of).collect();
            if converged && hard.len() > qr.rank {
                // The constraints that add nothing to the ones made before
                // them: the newest of each linear dependency, not all of it
                // (the extra dimension is marked, not the radii and tangencies
                // it repeats).
                let order: Vec<usize> = {
                    let mut o: Vec<usize> = (0..hard.len()).collect();
                    o.sort_by_key(|&k| (tag_of(&hard[k]), k));
                    o
                };
                let later = later_dependent(&cols, &order);
                if later.is_empty() {
                    // At the edge of the rank tolerance: every constraint
                    // of the dependencies the factorisation found.
                    for dependency in qr.dependencies() {
                        redundant.extend(dependency.iter().map(|&k| tag_of(&hard[k])));
                    }
                }
                redundant.extend(later.into_iter().map(|k| tag_of(&hard[k])));
            }
            redundant.sort();
            redundant.dedup();
            component.redundant = redundant;
            if converged {
                component.status = if !component.redundant.is_empty() {
                    Status::Over
                } else if component.dof > 0 {
                    Status::Under
                } else {
                    Status::Iso
                };
            }
        }
        if !converged && options.find_conflicts {
            component.conflicting = self.conflicts(&component.equations, options);
        }
        if converged {
            for m in &group.members {
                self.values[m.0] = x[rep[m.0]];
            }
        }
        component
    }

    /// Tags whose removal lets the rest of a failing component be solved,
    /// trying the constraints with the largest residuals first. Where no
    /// single one does (two separate clashes), the members of every smallest
    /// clashing set (clash.rs); where those are not found either, whatever
    /// does not hold now. So a failed component always blames something.
    fn conflicts(&self, equations: &[usize], options: &Options) -> Vec<u32> {
        let mut candidates: Vec<(u32, f64)> = Vec::new();
        for &i in equations {
            let e = &self.equations[i];
            if e.is_soft() {
                continue;
            }
            let r = e.eval(&self.values).0.abs();
            match candidates.iter_mut().find(|c| c.0 == e.tag) {
                Some(c) => c.1 = c.1.max(r),
                None => candidates.push((e.tag, r)),
            }
        }
        candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        let missed: Vec<u32> = candidates
            .iter()
            .filter(|c| c.1.is_nan() || c.1 > options.tolerance)
            .map(|c| c.0)
            .collect();
        let quick = Options {
            find_conflicts: false,
            diagnose: false,
            ..*options
        };
        let mut out = Vec::new();
        for (tag, _) in candidates.into_iter().take(64) {
            let rest: Vec<usize> = equations
                .iter()
                .copied()
                .filter(|&i| self.equations[i].tag != tag)
                .collect();
            let plan = self.plan(&rest, &quick);
            let mut start = self.values.clone();
            sync(&plan.rep, &mut start);
            let solvable = plan.groups.iter().all(|g| {
                g.clashes.is_empty()
                    && self
                        .iterate(&g.unknowns, &plan.rep, &g.equations, &start, &quick)
                        .1
            });
            if solvable {
                out.push(tag);
            }
        }
        if out.is_empty() && options.diagnose {
            out = self.clashes_among(equations, options).concat();
        }
        if out.is_empty() {
            out = missed;
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// The largest absolute value, or NaN when any value is NaN. (`f64::max`
/// drops a NaN, and a NaN residual or step would then count as converged.)
pub(crate) fn max_abs(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut largest = 0.0f64;
    for v in values {
        if v.is_nan() {
            return f64::NAN;
        }
        largest = largest.max(v.abs());
    }
    largest
}

/// Gives every unknown the value of its representative.
pub(crate) fn sync(rep: &[usize], x: &mut [f64]) {
    for i in 0..x.len() {
        x[i] = x[rep[i]];
    }
}

/// The columns (equations, as Jacobian rows) that lie in the span of the
/// ones before them, taken in `order`: a Gram-Schmidt pass that keeps every
/// column bringing something new. The first of a dependency is kept and
/// the later ones are returned, by index into `cols`.
fn later_dependent(cols: &[Vec<f64>], order: &[usize]) -> Vec<usize> {
    let scale = cols
        .iter()
        .map(|c| c.iter().map(|v| v * v).sum::<f64>().sqrt())
        .filter(|v| v.is_finite())
        .fold(0.0f64, f64::max)
        .max(f64::MIN_POSITIVE);
    let mut basis: Vec<Vec<f64>> = Vec::new();
    let mut out = Vec::new();
    for &k in order {
        let mut v = cols[k].clone();
        // Twice, for the orthogonality of nearly dependent columns.
        for _ in 0..2 {
            for q in &basis {
                let d: f64 = q.iter().zip(&v).map(|(a, b)| a * b).sum();
                for (x, qi) in v.iter_mut().zip(q) {
                    *x -= d * qi;
                }
            }
        }
        let norm = v.iter().map(|x| x * x).sum::<f64>().sqrt();
        // A NaN or infinite norm (a gradient that is not a number) counts
        // as dependent instead of entering the basis and spoiling every
        // column after it.
        if !norm.is_finite() || norm <= 1e-8 * scale {
            out.push(k);
        } else {
            basis.push(v.into_iter().map(|x| x / norm).collect());
        }
    }
    out
}
