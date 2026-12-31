// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shaders, in WGSL. Every one runs over rows or over groups of four
//! numbers, 64 at a time; what differs between levels is written into the
//! source. WGSL may reorder sums and leaves out what is not a number
//! (sections 15.7.2 and 15.7.5), so nothing here relies on either: exactness
//! and the test for numbers are the work of the processor.
//! Design: `docs/design/card.md`, "Shaders".

use crate::levels::LANES;

/// The numbers a shader is told; what they mean is up to each.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Params {
    /// The first row of a piece.
    pub first: u32,
    /// The rows of a piece, or the groups of four numbers.
    pub count: u32,
    pub mode: u32,
    pub mode_2: u32,
    pub a: f32,
    pub b: f32,
    pub rest: [f32; 2],
}

/// What becomes of the product `s` of a matrix and a vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum End {
    /// `y = s`
    Set,
    /// `y -= s`
    Less,
    /// `y = w - s`
    From,
    /// `y = s; w += s`
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kernel {
    /// A matrix of blocks `high` x `wide` in slices, times a vector.
    /// With `differences` the entries act on differences between neighbours
    /// (levels/sliced.rs).
    Product {
        high: u8,
        wide: u8,
        end: End,
        differences: bool,
    },
    /// A full matrix times a vector.
    Full,
    /// `x = 0`
    Clear,
    /// `d = a d + b w r; z += d` with a block `w` of `wide` squared numbers
    /// for each row; `mode` 1: without the old `d`; `mode_2` 1:
    /// without the old `z`.
    Smooth { wide: u8 },
    /// Sums of `a b` over parts of the vectors.
    Parts,
    /// Adds the parts up and draws the conclusion: see [`total`].
    Total,
    /// `x += alpha p; r -= alpha q`
    Step,
    /// `p = z + beta p`; `mode` 1: `p = z`.
    Turn,
}

const PARAMS: &str = "struct Params { first: u32, count: u32, mode: u32, mode_2: u32, \
a: f32, b: f32, c: f32, d: f32 }\n@group(0) @binding(0) var<uniform> p: Params;\n";

/// Groups of four numbers that one lane of `Parts` adds up.
pub const RUN: usize = 32;

/// Numbers in the list of the iteration.
pub const STATE: usize = 8;
/// Its places: `r z` now, the two factors, `r z` at the start, 1 when it has
/// arrived or 2 when it broke, the rounds, the wanted `r z` over the first.
pub mod state {
    pub const RZ: usize = 0;
    pub const FIRST: usize = 3;
    pub const ENDED: usize = 4;
    pub const ROUNDS: usize = 5;
    pub const GOAL: usize = 6;
}

fn binding(at: usize, access: &str, name: &str, kind: &str) -> String {
    format!("@group(0) @binding({at}) var<storage, {access}> {name}: array<{kind}>;\n")
}

/// The head of a shader over the numbers of vectors in groups of four.
fn over_vectors(vectors: &[(&str, &str)], more: &str, body: &str) -> String {
    let mut out = PARAMS.to_owned();
    for (k, (access, name)) in vectors.iter().enumerate() {
        out += &binding(k + 1, access, name, "vec4<f32>");
    }
    out + more
        + "@compute @workgroup_size(64)\n\
           fn main(@builtin(global_invocation_id) id: vec3<u32>) {\n\
           let i = id.x;\nif (i >= p.count) { return; }\n"
        + body
        + "}\n"
}

impl Kernel {
    pub fn source(self) -> String {
        match self {
            Kernel::Product {
                high,
                wide,
                end,
                differences,
            } => sliced(high.into(), wide.into(), end, differences),
            Kernel::Full => full(),
            Kernel::Clear => over_vectors(&[("read_write", "x")], "", "x[i] = vec4<f32>(0.0);\n"),
            Kernel::Smooth { wide } => smooth(wide.into()),
            Kernel::Parts => parts(),
            Kernel::Total => total(),
            Kernel::Step => over_vectors(
                &[
                    ("read", "q"),
                    ("read", "t"),
                    ("read_write", "x"),
                    ("read_write", "r"),
                ],
                &binding(5, "read", "state", "f32"),
                "let alpha = state[1];\nx[i] += alpha * t[i];\nr[i] -= alpha * q[i];\n",
            ),
            Kernel::Turn => over_vectors(
                &[("read", "z"), ("read_write", "t")],
                &binding(3, "read", "state", "f32"),
                "if (p.mode == 1u) { t[i] = z[i]; } else { t[i] = z[i] + state[2] * t[i]; }\n",
            ),
        }
    }
}

fn sliced(high: usize, wide: usize, end: End, differences: bool) -> String {
    let mut out = PARAMS.to_owned();
    out += &binding(1, "read", "start", "u32");
    out += &binding(2, "read", "column", "u32");
    out += &binding(3, "read", "value", "f32");
    out += &binding(4, "read", "x", "f32");
    out += &binding(5, "read_write", "y", "f32");
    let mut next = 6;
    if differences {
        out += &binding(next, "read", "sum", "f32");
        next += 1;
    }
    match end {
        End::Set | End::Less => {}
        End::From => out += &binding(next, "read", "w", "f32"),
        End::Both => out += &binding(next, "read_write", "w", "f32"),
    }
    out += &format!(
        "@compute @workgroup_size({LANES})\n\
         fn main(@builtin(workgroup_id) group: vec3<u32>, \
         @builtin(local_invocation_index) lane: u32) {{\n\
         let own = group.x * {LANES}u + lane;\n\
         if (own >= p.count) {{ return; }}\n\
         let row = (p.first + own) * {high}u;\n\
         let last = start[group.x + 1u];\n"
    );
    if differences {
        for c in 0..wide {
            out += &format!("let o{c} = x[row + {c}u];\n");
        }
        out += &format!("let at = (p.first + own) * {}u;\n", high * wide);
    }
    for r in 0..high {
        let terms = (0..wide).map(|c| format!("sum[at + {}u] * o{c}", r * wide + c));
        let start = match differences {
            true => terms.collect::<Vec<_>>().join(" + "),
            false => "0.0".to_owned(),
        };
        out += &format!("var s{r} = {start};\n");
    }
    out += &format!(
        "for (var base = start[group.x]; base < last; base += {LANES}u) {{\n\
         let c = column[base + lane] * {wide}u;\n\
         let v = base * {}u + lane;\n",
        high * wide
    );
    for c in 0..wide {
        let less = if differences {
            format!(" - o{c}")
        } else {
            String::new()
        };
        out += &format!("let x{c} = x[c + {c}u]{less};\n");
    }
    for r in 0..high {
        let terms = (0..wide).map(|c| format!("value[v + {}u] * x{c}", (r * wide + c) * LANES));
        out += &format!("s{r} += {};\n", terms.collect::<Vec<_>>().join(" + "));
    }
    out += "}\n";
    for r in 0..high {
        out += &match end {
            End::Set => format!("y[row + {r}u] = s{r};\n"),
            End::Less => format!("y[row + {r}u] -= s{r};\n"),
            End::From => format!("y[row + {r}u] = w[row + {r}u] - s{r};\n"),
            End::Both => format!("y[row + {r}u] = s{r};\nw[row + {r}u] += s{r};\n"),
        };
    }
    out + "}\n"
}

fn smooth(wide: usize) -> String {
    let mut out = PARAMS.to_owned()
        + &binding(1, "read", "block", "f32")
        + &binding(2, "read", "r", "f32")
        + &binding(3, "read_write", "d", "f32")
        + &binding(4, "read_write", "z", "f32");
    out += &format!(
        "@compute @workgroup_size(64)\n\
         fn main(@builtin(global_invocation_id) id: vec3<u32>) {{\n\
         if (id.x >= p.count) {{ return; }}\n\
         let row = id.x * {wide}u;\nlet at = id.x * {}u;\n",
        wide * wide
    );
    for c in 0..wide {
        out += &format!("let r{c} = r[row + {c}u];\n");
    }
    for k in 0..wide {
        let terms = (0..wide).map(|c| format!("block[at + {}u] * r{c}", k * wide + c));
        out += &format!(
            "var n{k} = p.b * ({});\n\
             if (p.mode == 0u) {{ n{k} += p.a * d[row + {k}u]; }}\n\
             d[row + {k}u] = n{k};\n\
             if (p.mode_2 == 0u) {{ z[row + {k}u] += n{k}; }} else {{ z[row + {k}u] = n{k}; }}\n",
            terms.collect::<Vec<_>>().join(" + ")
        );
    }
    out + "}\n"
}

fn full() -> String {
    PARAMS.to_owned()
        + &binding(1, "read", "value", "f32")
        + &binding(2, "read", "x", "f32")
        + &binding(3, "read_write", "y", "f32")
        + "@compute @workgroup_size(64)\n\
           fn main(@builtin(global_invocation_id) id: vec3<u32>) {\n\
           let i = id.x;\nif (i >= p.count) { return; }\n\
           var s = 0.0;\n\
           // The matrix is symmetric, so its columns are its rows: the lanes\n\
           // read numbers that lie side by side.\n\
           for (var k = 0u; k < p.count; k++) { s += value[k * p.count + i] * x[k]; }\n\
           y[i] = s;\n}\n"
}

/// One sum for each work group. Lanes add up runs of their own first, so that
/// few numbers of very different size meet.
fn parts() -> String {
    PARAMS.to_owned()
        + &binding(1, "read", "a", "vec4<f32>")
        + &binding(2, "read", "b", "vec4<f32>")
        + &binding(3, "read_write", "part", "f32")
        + &format!(
            "var<workgroup> own: array<f32, 64>;\n\
             @compute @workgroup_size(64)\n\
             fn main(@builtin(workgroup_id) group: vec3<u32>, \
             @builtin(local_invocation_index) lane: u32) {{\n\
             let first = (group.x * 64u + lane) * {RUN}u;\n\
             var s = 0.0;\n\
             for (var i = first; i < min(first + {RUN}u, p.count); i++) {{ \
             s += dot(a[i], b[i]); }}\n\
             own[lane] = s;\n"
        )
        + &gathered()
        + "if (lane == 0u) { part[group.x] = own[0]; }\n}\n"
}

/// Adds the sums of the lanes in pairs.
fn gathered() -> String {
    let mut out = String::new();
    for width in [32, 16, 8, 4, 2, 1] {
        out += &format!(
            "workgroupBarrier();\nif (lane < {width}u) {{ own[lane] += own[lane + {width}u]; }}\n"
        );
    }
    out
}

/// `mode` 0: the start, the sum is `r z`. 1: it is `p A p`, which gives
/// `alpha`. 2: it is the new `r z`, which gives `beta`. Once it has ended
/// both factors are zero and nothing moves any more, so rounds that were
/// sent ahead do no harm.
fn total() -> String {
    PARAMS.to_owned()
        + &binding(1, "read", "part", "f32")
        + &binding(2, "read_write", "state", "f32")
        + "var<workgroup> own: array<f32, 64>;\n\
           @compute @workgroup_size(64)\n\
           fn main(@builtin(local_invocation_index) lane: u32) {\n\
           var s = 0.0;\n\
           for (var i = lane; i < p.count; i += 64u) { s += part[i]; }\n\
           own[lane] = s;\n"
        + &gathered()
        + "if (lane != 0u) { return; }\n\
           let sum = own[0];\n\
           if (p.mode == 0u) {\n\
             state[0] = sum; state[1] = 0.0; state[2] = 0.0; state[3] = sum;\n\
             state[4] = 0.0; state[5] = 0.0;\n\
             if (!(sum > 0.0)) { state[4] = 2.0; }\n\
           } else if (p.mode == 1u) {\n\
             state[1] = 0.0;\n\
             if (state[4] == 0.0) {\n\
               if (sum > 0.0) { state[1] = state[0] / sum; } else { state[4] = 2.0; }\n\
             }\n\
           } else {\n\
             state[2] = 0.0;\n\
             if (state[4] == 0.0) {\n\
               state[5] += 1.0;\n\
               if (sum > 0.0) {\n\
                 state[2] = sum / state[0];\n\
                 state[0] = sum;\n\
                 if (sum <= state[6] * state[3]) { state[4] = 1.0; }\n\
               } else { state[4] = 2.0; }\n\
             }\n\
           }\n}\n"
}
