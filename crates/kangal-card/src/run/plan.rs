// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steps of one round of the iteration, with the matrices and vectors on
//! the card. Every round is the same row of steps, made once.
//! Design: `docs/design/card.md`.

use crate::card::{Card, End, Kernel, Params, RUN, STATE};
use crate::levels::{smoother, Levels, Sliced, LANES, SMOOTHED};
use kangal_linsolve::place::Declined;

/// Vectors of the finest level: the solution, the remainder, two of the
/// iteration, three of the smoother; with those of the levels below.
pub const VECTORS: usize = 8;
/// The numbers of a piece of a matrix: half of what a binding holds on every
/// card, and little enough for a short step.
const PIECE: usize = 16 << 20;
/// Work groups in one step.
const GROUPS: usize = 65535;
/// Bytes that may wait for the card on the way there.
const UNDERWAY: usize = 128 << 20;

/// Can the card take `rows` rows of `width` unknowns at all, however much
/// memory it has? The inverse of the diagonal is one buffer, and the smoother
/// goes over all rows in one step.
pub fn fits(card: &Card, rows: usize, width: usize) -> bool {
    rows <= 64 * GROUPS && card.holds(rows * width * width)
}

pub struct Step {
    pub pipeline: wgpu::ComputePipeline,
    pub bindings: wgpu::BindGroup,
    pub groups: u32,
    /// About the bytes it reads and writes.
    pub bytes: usize,
}

pub struct Plan {
    /// Where the right side goes; it becomes the remainder.
    pub right: wgpu::Buffer,
    pub solution: wgpu::Buffer,
    pub state: wgpu::Buffer,
    pub begin: Vec<Step>,
    pub round: Vec<Step>,
    /// The finest matrix with the inverse of its diagonal, for new numbers;
    /// none when the whole system is a full inverse.
    finest: Option<(Matrix, wgpu::Buffer)>,
}

/// Some slices of a matrix.
struct Piece {
    first: usize,
    rows: usize,
    buffers: [wgpu::Buffer; 3],
    blocks: usize,
    bytes: usize,
}

struct Matrix {
    high: usize,
    wide: usize,
    pieces: Vec<Piece>,
    /// Of the rows, where the entries act on differences.
    sums: Option<wgpu::Buffer>,
}

/// A level: what is still wrong, the way of the smoother, the solution.
struct Place {
    size: usize,
    /// The blocks of the smoother, with their width; none on the last level.
    blocks: Option<(wgpu::Buffer, usize)>,
    left: wgpu::Buffer,
    way: wgpu::Buffer,
    solution: wgpu::Buffer,
}

struct Maker<'a> {
    card: &'a Card,
    steps: Vec<Step>,
}

impl Plan {
    /// Takes the matrices out of `levels`.
    pub fn new(
        card: &Card,
        levels: &mut Levels,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Plan, Declined> {
        if !card.holds(levels.largest()) {
            return Err(Declined::Matrix);
        }
        let bytes = levels.bytes() + VECTORS * 4 * levels.unknowns();
        card.with_memory(bytes, || Plan::made(card, levels, stopped))?
    }

    fn made(
        card: &Card,
        levels: &mut Levels,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Plan, Declined> {
        let mut sender = Sender {
            card,
            underway: 0,
            stopped,
        };
        let place = |size: usize, blocks| Place {
            size,
            blocks,
            left: card.empty(size),
            way: card.empty(size),
            solution: card.empty(size),
        };
        let mut matrices = Vec::new();
        let mut places = Vec::new();
        let mut factors = Vec::new();
        for level in &mut levels.steps {
            let (rows, wide) = (level.matrix.rows, level.matrix.high);
            let blocks = card.filled(&std::mem::take(&mut level.inverse));
            places.push(place(rows * wide, Some((blocks, wide))));
            factors.push(smoother(level.reach));
            // Each is gone here as soon as it is there.
            matrices.push([
                sender.matrix(std::mem::take(&mut level.matrix))?,
                sender.matrix(std::mem::take(&mut level.down))?,
                sender.matrix(std::mem::take(&mut level.up))?,
            ]);
        }
        places.push(place(levels.last_size, None));
        let last = card.filled(&std::mem::take(&mut levels.last));
        let n = levels.unknowns();
        let [right, solution, along, turned] = [(); 4].map(|()| card.empty(n));
        let state = card.empty(STATE);
        let parts = card.empty(n.div_ceil(4 * 64 * RUN));

        let mut maker = Maker {
            card,
            steps: Vec::new(),
        };
        let whole = Whole {
            matrices: &matrices,
            places: &places,
            factors: &factors,
            last: &last,
        };
        let better = &places[0].solution;
        let total = |maker: &mut Maker, a, b, mode| {
            maker.dot(n, [a, b], &parts, &state, mode);
        };
        maker.over(Kernel::Clear, n, Params::default(), &[&solution]);
        maker.down(&whole, 0, Some(&right));
        total(&mut maker, &right, better, 0);
        let first = Params {
            mode: 1,
            ..Params::default()
        };
        maker.over(Kernel::Turn, n, first, &[better, &along, &state]);
        let begin = std::mem::take(&mut maker.steps);

        match matrices.first() {
            Some([a, ..]) => maker.product(a, End::Set, &along, &turned, None),
            // The full inverse is the solution: `A p` is then `r` itself.
            None => maker.over(Kernel::Turn, n, first, &[&right, &turned, &state]),
        }
        total(&mut maker, &along, &turned, 1);
        let step = [&turned, &along, &solution, &right, &state];
        maker.over(Kernel::Step, n, Params::default(), &step);
        maker.down(&whole, 0, Some(&right));
        total(&mut maker, &right, better, 2);
        maker.over(
            Kernel::Turn,
            n,
            Params::default(),
            &[better, &along, &state],
        );
        let round = maker.steps;
        let blocks = places.swap_remove(0).blocks;
        let finest = match (matrices.is_empty(), blocks) {
            (false, Some((blocks, _))) => {
                let [finest, ..] = matrices.swap_remove(0);
                Some((finest, blocks))
            }
            _ => None,
        };
        card.settle(None)?;
        Ok(Plan {
            right,
            solution,
            state,
            begin,
            round,
            finest,
        })
    }

    /// Writes new numbers over those of the finest matrix; `false` when they
    /// do not have the same places.
    pub fn renew(&self, card: &Card, (new, inverse): &(Sliced, Vec<f32>)) -> bool {
        let Some((old, blocks)) = &self.finest else {
            return false;
        };
        let size = new.high * new.wide;
        let count: usize = old.pieces.iter().map(|p| p.blocks).sum();
        if count * size != new.values.len() || old.sums.is_some() == new.sums.is_empty() {
            return false;
        }
        let write = |to: &wgpu::Buffer, values: &[f32]| {
            card.queue.write_buffer(to, 0, bytemuck::cast_slice(values));
        };
        let mut from = 0;
        for piece in &old.pieces {
            let to = from + piece.blocks * size;
            write(&piece.buffers[2], &new.values[from..to]);
            from = to;
        }
        if let Some(sums) = &old.sums {
            write(sums, &new.sums);
        }
        write(blocks, inverse);
        true
    }
}

/// Writes matrices to the card without filling the memory between.
struct Sender<'a> {
    card: &'a Card,
    underway: usize,
    stopped: &'a dyn Fn() -> bool,
}

impl Sender<'_> {
    fn matrix(&mut self, m: Sliced) -> Result<Matrix, Declined> {
        let size = m.high * m.wide;
        let slices = m.start.len() - 1;
        let mut pieces = Vec::new();
        let mut from = 0;
        while from < slices {
            let fits =
                |to: &usize| (m.start[*to] - m.start[from]) * size <= PIECE && to - from <= GROUPS;
            // One slice at least.
            let to = (from + 2..=slices).take_while(fits).last();
            let to = to.unwrap_or(from + 1);
            let blocks = m.start[from]..m.start[to];
            let start: Vec<u32> = (m.start[from..=to].iter())
                .map(|s| (s - blocks.start) as u32)
                .collect();
            let bytes = 4 * blocks.len() * (size + 1);
            let first = from * LANES;
            pieces.push(Piece {
                first,
                rows: (to * LANES).min(m.rows) - first,
                buffers: [
                    self.card.filled(&start),
                    self.card.filled(&m.index[blocks.clone()]),
                    (self.card).filled(&m.values[blocks.start * size..blocks.end * size]),
                ],
                blocks: blocks.len(),
                bytes,
            });
            self.underway += bytes;
            if self.underway > UNDERWAY {
                self.underway = 0;
                self.card.queue.submit([]);
                self.card.settle(None)?;
                if (self.stopped)() {
                    return Err(Declined::Stopped);
                }
            }
            from = to;
        }
        Ok(Matrix {
            high: m.high,
            wide: m.wide,
            pieces,
            sums: (!m.sums.is_empty()).then(|| self.card.filled(&m.sums)),
        })
    }
}

struct Whole<'a> {
    matrices: &'a [[Matrix; 3]],
    places: &'a [Place],
    factors: &'a [[[f32; 2]; SMOOTHED]],
    last: &'a wgpu::Buffer,
}

impl Maker<'_> {
    fn step(
        &mut self,
        kernel: Kernel,
        params: Params,
        buffers: &[&wgpu::Buffer],
        groups: usize,
        bytes: usize,
    ) {
        let pipeline = self.card.pipeline(kernel);
        let uniform = self.card.uniform(&params);
        let all = std::iter::once(&uniform).chain(buffers.iter().copied());
        let entries: Vec<_> = (all.enumerate())
            .map(|(k, b)| wgpu::BindGroupEntry {
                binding: k as u32,
                resource: b.as_entire_binding(),
            })
            .collect();
        let bindings = (self.card.device).create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("solver"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        self.steps.push(Step {
            pipeline,
            bindings,
            groups: groups as u32,
            bytes,
        });
    }

    /// A kernel over `n` numbers in groups of four.
    fn over(&mut self, kernel: Kernel, n: usize, params: Params, buffers: &[&wgpu::Buffer]) {
        let count = n.div_ceil(4);
        let params = Params {
            count: count as u32,
            ..params
        };
        // 65,535 groups of 64 are 16 million numbers.
        self.step(kernel, params, buffers, count.div_ceil(64), 16 * n);
    }

    fn dot(
        &mut self,
        n: usize,
        [a, b]: [&wgpu::Buffer; 2],
        parts: &wgpu::Buffer,
        state: &wgpu::Buffer,
        mode: u32,
    ) {
        let count = n.div_ceil(4);
        let groups = count.div_ceil(64 * RUN);
        let params = |count: usize| Params {
            count: count as u32,
            mode,
            ..Params::default()
        };
        self.step(Kernel::Parts, params(count), &[a, b, parts], groups, 8 * n);
        self.step(
            Kernel::Total,
            params(groups),
            &[parts, state],
            1,
            4 * groups,
        );
    }

    fn product(
        &mut self,
        m: &Matrix,
        end: End,
        x: &wgpu::Buffer,
        y: &wgpu::Buffer,
        w: Option<&wgpu::Buffer>,
    ) {
        let kernel = Kernel::Product {
            high: m.high as u8,
            wide: m.wide as u8,
            end,
            differences: m.sums.is_some(),
        };
        for piece in &m.pieces {
            let params = Params {
                first: piece.first as u32,
                count: piece.rows as u32,
                ..Params::default()
            };
            let [start, index, values] = &piece.buffers;
            let mut buffers = vec![start, index, values, x, y];
            buffers.extend(&m.sums);
            buffers.extend(w);
            let groups = piece.rows.div_ceil(LANES);
            self.step(kernel, params, &buffers, groups, piece.bytes);
        }
    }

    /// The same as [`crate::levels::Cycle`]: from what is wrong on level `at`
    /// to its solution. On the finest level that is `from` and stays as it is.
    fn down(&mut self, whole: &Whole, at: usize, from: Option<&wgpu::Buffer>) {
        let own = &whole.places[at];
        let wrong = from.unwrap_or(&own.left);
        let Some([matrix, down, up]) = whole.matrices.get(at) else {
            let n = own.size;
            let params = Params {
                count: n as u32,
                ..Params::default()
            };
            let buffers = [whole.last, wrong, &own.solution];
            return self.step(Kernel::Full, params, &buffers, n.div_ceil(64), 4 * n * n);
        };
        let Some((blocks, wide)) = &own.blocks else {
            return;
        };
        let smooth = |maker: &mut Self, k: usize, right: &wgpu::Buffer, fresh: bool| {
            let [a, b] = whole.factors[at][k];
            let rows = own.size / wide;
            let params = Params {
                count: rows as u32,
                mode: u32::from(k == 0),
                mode_2: u32::from(fresh),
                a,
                b,
                ..Params::default()
            };
            let kernel = Kernel::Smooth { wide: *wide as u8 };
            let buffers = [blocks, right, &own.way, &own.solution];
            let bytes = 4 * own.size * (wide + 5);
            maker.step(kernel, params, &buffers, rows.div_ceil(64), bytes);
        };
        smooth(self, 0, wrong, true);
        match from {
            Some(from) => self.product(matrix, End::From, &own.way, &own.left, Some(from)),
            None => self.product(matrix, End::Less, &own.way, &own.left, None),
        }
        for k in 1..SMOOTHED {
            smooth(self, k, &own.left, false);
            self.product(matrix, End::Less, &own.way, &own.left, None);
        }
        let next = &whole.places[at + 1];
        self.product(down, End::Set, &own.left, &next.left, None);
        self.down(whole, at + 1, None);
        self.product(up, End::Both, &next.solution, &own.way, Some(&own.solution));
        for k in 0..SMOOTHED {
            self.product(matrix, End::Less, &own.way, &own.left, None);
            smooth(self, k, &own.left, false);
        }
    }
}
