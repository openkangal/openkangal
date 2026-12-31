# Analysis: every kind of study, one shared mesh

**Belongs here:** strength, vibration, life, heat, flow, sound, electric and magnetic fields, waves, light, motion, making.
One analysis document, studies linked to each other, no workbench for a single kind.

**Where:** description in `kangal-model/src/analysis`, dialogs and pictures in `kangal-cmd-analysis`, joining in
`kangal-analysis`, physics in a crate for each field, meshes in `kangal-volmesh`, solvers in `kangal-linsolve`; tests in
`kangal-commands/tests/analysis`, known answers in `kangal-verify`.
Pattern: [study kinds](../patterns/study-kinds.md). Notes: [analysis areas](../design/analysis-areas.md).

## The standard

| Of | What holds |
|---|---|
| Number | Held against a known answer: a formula by hand, a published problem, a second way. The note says how near |
| Doubt | What the study leaves out, and what makes this result unsure, stands with the result |
| Settled | Only what has settled is a result. No number, a limit of rounds or a stop is never one |
| Out of date | Everything read of part, material and settings counts |
| Mesh | One for strength, heat and flow where they share bodies. Sizes are wishes of the person; finer changes the numbers less and less |
| Compute | Beside the window, with stages, a true time and Cancel; the unknowns and memory are told before. Processor or card is [the choice of the person](hardware.md) |
| Pictures | Say field, unit, step and whether the shape is drawn larger than it moves |
| Material | A value that is missing is asked for, never taken as nought |

## With every change

- [A new kind of study](fitting-together.md#a-new-kind-of-study).
- A changed engine: all known answers of its field again; what moved is told ([updates](updates.md)).
- Balance: forces, heat, mass, momentum and energy add up; a mirrored or turned model gives the same.
- Two meshes, one finer; a fault that vanishes with a finer mesh is still a fault.

## Tests

`every_problem_is_complete_and_named_once` and the problems of `kangal-verify`, `what_is_read_of_a_material_counts_in_the_stamp`,
`session_stamp_tests`, `every_kind_gives_a_number`, `study_form_words_tests`, one session test for each kind.

## Who else is touched

The design graph (each kind is a block), reports, templates, `kangal-run`, other computers, loads taken from another study.

## Judged here

- A wrong number is weight 1. While it is not repaired the study refuses that case, or warns beside the number how far it is off.
- A new physics of one trade: does its general half stand alone (waves, burning)? That half is the study.
- A calculation without a mesh, by a formula: *Simple Calculation* or a plugin.
