# Design note: Nonlinear Motion

Bodies that swing, snap through, turn far and yield, step by step in time. The
engine: [nonlinear.md](nonlinear.md), "Motion". How the kind is described:
[../patterns/study-kinds.md](../patterns/study-kinds.md).

## Use

The study stands on the volume mesh, with restraints, loads, joints and
materials as a Nonlinear Static study has them. It adds the time: how long, how
it begins, and what loads and moved supports do meanwhile. Results have a
picture for each state kept, the way and the speed of one place, and the
energies.

## Decisions

* **Beginning.** Without load (the loads then come at once, or by the table), or
  at rest under the loads, which is a static solution of its own before the time
  begins. A speed is that of all bodies.
* **Tables.** One for all loads together and one for the supports that move,
  typed as a running schedule: seconds, straight between two rows, two rows at
  one time are a jump. A support cannot jump. Tables for single loads are not
  there yet.
* **Method.** That of the engine: Hilber, Hughes and Taylor on Newmark's
  formulas, which loses energy at high frequencies alone, as the one of Chung
  and Hulbert (J. Appl. Mech. 60, 1993, 371) does; the two differ in where the
  mass is taken. `calming` is its number.
* **Steps** are chosen by their error. The first one is found by the engine, so
  it is not asked for.
* **What calming takes from a swing** hangs on the steps in it, so "keeps its
  energy" is said with them. From the matrix of one step on `u'' + w² u = 0`:

  | Calming | Steps in a swing | Energy lost in one swing | Left after a hundred |
  |---|---|---|---|
  | 0 | any | 0 | 1 |
  | 0.05 | 20 | 0.210 % | 0.81 |
  | 0.05 | 50 | 0.0140 % | 0.986 |
  | 0.05 | 100 | 0.0018 % | 0.998 |

  Short waves in the same body have fewer steps and lose more. Many swings want
  calming 0 or a longest step of a hundredth of the swing; the verdict tells
  what was lost.
* **What sets nothing in motion is refused** before the mesh is made: no load
  and no speed, a table for supports that do not move, supports that move and
  nothing that says when.
* **Blows are refused.** The engine has no law for faces that meet, and says so
  by the name of the joint; Impact and Drop are for them.
* **The verdict** begins with the energies: what the steps lost or made against
  the most the run was given. Good within 1 %, not to be used above 5 %.

## Tests

`crates/kangal-analysis/tests/structure/swinging.rs`:

| Known answer | Source |
|---|---|
| Quarter swing of a rod let go level: `K(sin 45°) sqrt(I / m g d)`, with `K` = 1.85407 | elliptic integral of the pendulum, e.g. Goldstein, Classical Mechanics |
| A shallow truss of two bars snaps under a load that comes at once from 8/27 of `E A h³ / a³`, at rest from `2 / (3 √3)` | the energy at the top of the hill: `(h² - z²)² / 4 = z (h² - z²)(h - z)` gives `z = h / 3` |
| A bar let go keeps its energy over a hundred swings, without calming | the sum of motion and strain |

Window: `crates/kangal-commands/tests/analysis/session_nonlinear_motion_tests.rs`.
