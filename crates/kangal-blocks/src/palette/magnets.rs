// SPDX-License-Identifier: AGPL-3.0-or-later
//! A coil that pulls, and iron that remembers.

use super::{boxed, Joints, Setting, Sort, Takes, Usual};
use crate::signals::{pull_of_gap, IronMemory, PullMagnet};
use kangal_artisan::node::Group;
use Usual::{Number, Text};

pub(super) const SORTS: &[Sort] = &[
    Sort {
        id: "time.pull_magnet@1",
        title: "Pull Magnet",
        summary: "A coil on a voltage that pulls an armature over two gaps against a spring, until it lands. Without what goes around the gaps, currents in the iron and iron that is full: the study Moving Field takes the true shape.",
        group: Group::Machines,
        takes: &[Takes("voltage", None, "At the coil, V")],
        gives: &[
            ("way", "How far the gap has closed, m"),
            ("speed", "m/s"),
            ("current", "A"),
            ("pull", "N"),
        ],
        joints: Joints::None,
        options: &[
            Setting("turns", Number(1000.0), "Of the coil"),
            Setting("area", Number(100.0), "Of one gap, mm2"),
            Setting("open", Number(1.0), "Gap at the start, mm"),
            Setting("closed", Number(0.1), "Gap where it lands, mm"),
            Setting("iron", Number(0.05), "Air that would resist as the iron does, mm"),
            Setting("resistance", Number(60.0), "Ohm"),
            Setting("mass", Number(0.01), "kg"),
            Setting("spring", Number(2.0), "What holds it open at the start, N"),
            Setting("stiffness", Number(2.0), "Of the spring, N/mm"),
            Setting("back", Number(0.2), "Part of its speed it comes back from an end with"),
        ],
        make: |g| {
            let [open, closed] = ["open", "closed"].map(|id| g.number(id));
            let (open, closed) = (1e-3 * open?, 1e-3 * closed?);
            let iron = 1e-3 * g.above_0("iron")?;
            let area = 1e-6 * g.above_0("area")?;
            if !(closed >= 0.0 && closed < open) {
                return g.wrong("closed is from 0 to less than open");
            }
            let own = PullMagnet {
                pull: pull_of_gap(g.above_0("turns")?, area, open, iron),
                resistance: g.number("resistance")?,
                mass: g.number("mass")?,
                load: -g.number("spring")?,
                stiffness: 1e3 * g.number("stiffness")?,
                damping: 0.0,
                ends: [0.0, open - closed],
                back: g.number("back")?,
                rests: 1e-3,
            };
            boxed(own.check()?)
        },
    },
    Sort {
        id: "time.iron_memory@1",
        title: "Iron that Remembers",
        summary: "The polarisation of iron at a field that comes and goes, with what it takes up in each loop. Keep the steps so short that the turns of the field are met.",
        group: Group::Machines,
        takes: &[Takes("field", None, "A/m")],
        gives: &[
            ("polarisation", "T"),
            ("flux_density", "T"),
            ("heat", "Since the start, J/m3"),
        ],
        joints: Joints::None,
        options: &[
            Setting("bends", Number(38.0), "The field at which half of it is reached, A/m"),
            Setting("full", Number(1.54), "The most it takes, T"),
            Setting("cells", Text("71 1"), "Friction, A/m, and part of each cell; the parts add up to 1"),
        ],
        make: |g| {
            let (bends, full) = (g.number("bends")?, g.number("full")?);
            boxed(IronMemory::new(bends, full, g.rows("cells")?)?)
        },
    },
];
