# Welds, bolts and fits by rules

Code: `crates/kangal-fasten` (pure: numbers in, demands out), reached through `kangal_analysis::fastening`. The computation gives the
forces in a joint ([mesh-connections.md](mesh-connections.md), [analysis-bodies.md](analysis-bodies.md)); this crate turns them
into stresses, safeties and words, as a designer checks them by hand. Nothing here changes a result.

Every demand is a `Verdict`: what is asked, what acts, what is allowed. `Verdict::of` says whether that is a stress, a
force or a plain number, so that it is shown in the right unit. `worst` picks the one that is used up most. In the window the demands stand in
Results (analysis-bodies.md, "Welds and connectors in the window").

## Sources

| Numbers | Compared with |
|---|---|
| Seams: correlation factors, 0.9, 1.25, least throat and length | text of EN 1993-1-8:2005 (tables 2.1 and 4.1, 4.5) and EN 1993-1-12:2007 (2.8) |
| Seams of stainless steel: correlation factor 1 (EN 1993-1-4, 6.3) | Design Manual for Structural Stainless Steel, third edition, 6.4.2, and what others print of the clause |
| Bolts: shear with pull, hole bearing, 1.25 (EN 1993-1-8, table 3.4); reduced strength of a stainless plate | the same manual, 6.2.3 and 6.2.4, and an open table of resistances (eurocodeapplied.com); not the standard itself |
| Spots: shear, usual diameter, limits | text of EN 1993-1-3:2006 (8.4, table 8.5) |
| Spots: pull, and pull with shear | **nothing**: the clause has none. Half of the shear of the nugget is an assumption; the results say so |
| Life: classes 36 and 80, their sum | text of EN 1993-1-9:2005 (table 8.5, 8(3)) |
| Scatter of tightening, endurance of threads, half of the torsion | VDI 2230 part 1 (2015) as others print it, not the guideline |
| Shear of threads, 0.5 of the tensile strength | the usual rule, on the safe side; the sizes are nominal, without tolerances. VDI 2230 as two others print it: 0.65 (8.8), 0.62 (10.9), 0.60 (12.9), 0.72 (A4-70), 0.68 (A4-80). Not taken by class: later tests, TU Clausthal 2020, found the ratios of strong bolts too high. The result says so |
| Smoothing of a fit, 0.4 | publisher's note on DIN 7190-1:2017, which replaced the 0.8 of 2001 |

The edition of 2024 of EN 1993-1-8 has other correlation factors for S420 and S460; it is not used. The formulas from statics are
tested against closed forms.

## Welds

- A seam is a line with a throat. At each place `Frame` gives the direction along it and the one out of the plate it lies on.
- **Fillet**: the throat stands at 45° to both plates. A force splits into stress across the throat, shear square to the seam and
  shear along it. **Butt**: the throat stands square to the plates.
- The moment about the seam bends the throat, `6 m / a²`. It is added where it is worse; the codes leave it out where the plates
  cannot turn, so the result is on the safe side.
- `SeamRule::Directional`: `sqrt(s² + 3 (t² + t_along²)) <= fu / (beta gamma)` and `s <= 0.9 fu / gamma`. `Simple`: the size of the
  force whatever its direction. `Allowed`: the equivalent stress against one number.
- **Which steel** (`joint_rating/strong.rs`): the group of the material in the library says it, not its modulus. Structural steels take
  the correlation factor of their grade, stainless ones 1. A steel of another group, or one that only its modulus tells, takes 1 too, the
  safest, and the result says so. Another metal is held against its yield strength over 1.5. Of two parts the safer rule counts.
  304 passed for S235 before: 520 MPa where 416 are right.
- `resultant` is the calculation by hand for a group of seams: rigid plates, the seam as a line, an even part and one that turns.
- **Spots** (a moment that bends a spot is named with its stress; no rule for it is known here): tearing of the sheet beside the nugget, shear and pull of the nugget, and both together. `Spot::notes` and `spacing_note` name what
  lies outside the rules. The end of the sheet and its section between the spots are not judged.

### Life of a seam

A seam that is not welded through cracks from its root. `stresses_of` writes the stresses in the throat as tensors, one for each
place, so every loading and every measure of `kangal-fatigue` works on them. `seam_life` uses two classes, one for the stress across
the seam (its size with the shear square to it) and one for the shear along it, and adds their damages. A crack from the toe goes
into the plate and is judged with the structural stress of the plate (`kangal_fatigue::weld::HotSpot`).

## Bolts

One bolt with what it clamps, after the way of VDI 2230. A computation is made with the middle preload. The load changes the
tension and the clamping by the same amount whatever the preload is, as long as the parts touch, so both ends of the scatter follow
from one run.

| Demand | Acts | With |
|---|---|---|
| the parts stay together | what the load takes off the clamping, and what a seal needs | least preload, settled |
| they do not slip | the force along the faces | friction of what is left |
| stress while tightening | tension and torsion | largest preload, 0.9 of the yield strength |
| stress under the loads | tension and half of the torsion; with a shank that carries shear also that and its bending | largest preload and the rise of the tension |
| swing of the stress | half of the rise, and of the bending | endurance of the thread |
| pressure under the head | largest tension over the ring | what the material stands |
| the thread does not strip | largest tension | the weaker of both threads, sheared at the teeth |

`bolt_loads` reads the loads of the bolts from a computed joint. The loss of clamping and the shear are shared evenly, because the
faces do not say which bolt holds what: a joint loaded at one side needs its bolts looked at one by one.

### A shank that carries shear

Friction keeps the shear from the shank when it holds 1.25 times as much (`gamma_M3`) with the least preload. Then the shear is only in
the demand against slipping. Otherwise, or when no faces join the parts, `bolt/shank.rs` counts all of it on the shank, and the result
says which of both it is:

- **Shear and pull**, EN 1993-1-8, table 3.4: `V / FvRd + N / (1.4 FtRd)`, and `N / FtRd` alone, the larger one. The cut goes through the thread
  (`As`), since where it ends is not known; it stands 0.6 of the tensile strength for 4.6, 5.6 and 8.8, 0.5 for all others and for
  stainless bolts. `N` is what the loads pull, without the preload: that goes as the shank gives way.
- **The hole**: `k1 alpha_b fu d t / gamma_M2`. `joint_rating/plates.rs` reads thickness, nearest edge and nearest other hole from the
  solid. The nearest edge counts both along and across the shear, on the safe side. In a thread, or without a round hole, it is
  not judged and named.
- **One row** (`joint_rating/lap.rs`): two plates that lie on each other with one row of bolts bend, and `k1 alpha_b` counts with at most
  1.5 (3.6.1). One row it is with a single bolt, or when all bolts of the two parts stand within half a diameter along the force. Rows
  2.2 holes apart, or a fork, are no such lap. In between, with a third plate or a hole not known, the result says that one row holds
  less. M20 in 10 mm of S275: 98.4 kN, not 164.
- **The stress under the loads** has the shear and the bending in it against the yield strength. This asks for more than the
  table, which lets a shank yield: M10 of class 8.8 at 26 kN with 20 kN across uses 1.54 of it (0.95 without the shear) and 0.90 by the
  table.
- **Bending** is that at the worse end of the beam. Between parts that friction holds it is in the swing alone, as in VDI 2230. What
  tightening bends cannot be told apart from what the loads bend.

Not judged and said: how often the shear comes and goes.

## Warm joints

Seams, spots, holes and bolts take the yield and tensile strength at the highest temperature of each part where the joint is
(`joint_rating/warm.rs`): that of the study of heat or of the other analysis at the nearest node, else that of the analysis with its
warming. Beyond the end of its table a strength stays as there. More than 50 K above room, a strength without a table, one beyond its
table, and the class of a bolt are named with the part and its temperature: judged at room strength. The correlation factor of a seam
stays that of the grade when cold.

Not judged: what tightening loses as a warm bolt creeps, fatigue of a warm seam, and that seams lose more by heat than their plates.

## Fits

Lamé for both parts with free ends: pressure, force and torque that friction holds, the stresses, the interference for a wanted
pressure, how much warmer the hub must be to slip on, and the interference left when both are warm. The computation of the same fit
is a joint with a start gap below zero (analysis-bodies.md).

## Not here

Partial penetration, seams of aluminium, slip that happens
only in part, preloads of several bolts that change each other while they are tightened one after the other.
