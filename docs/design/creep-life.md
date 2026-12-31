# Design note: Creep Life

How long a hot part under load lasts, how far it creeps, and what starts and stops add to that: a
boiler tube, an exhaust, a mould, a hook in a furnace, a hot wheel. A described kind
([../patterns/study-kinds.md](../patterns/study-kinds.md)) on `kangal_fatigue::creep::Course`.

## Decisions

- **Any course over the hours of one run.** The loads stand still, follow a table (hours, times the
  loads) or go through the states of a Nonlinear Static study. The temperature is even, follows a table, or
  comes from a study of heat with all its moments. Between two points both run straight; two points at
  one time are a jump. The last value stays to the end of the run. The tables lie in `Study::courses`.
- **Rupture** by Larson and Miller from the material, a number of standard errors below the mean (1.65
  by default: about one test in twenty lies lower). The shares of the rupture time add up over the run
  (Robinson 1952), in steps so small that neither stress nor temperature changes much.
- **Which stress**: von Mises; a part of the largest principal stress can be mixed in for metals that
  break along their grains.
- **Strain**: the creep rate of the material, with strain hardening from step to step. Without a rate the
  time to rupture is still given and the missing strain is said. Time to a strain is that at which the
  law reaches it; no table of measured times to 1 % is kept (see Not built).
- **Cycles** between the points of the run, and down to nothing between two runs when the loads stop:
  rainflow and Miner, by S-N curve or local strains, with the values at the hottest temperature; a remark says how the mean stress was corrected.
- **Together**: the two damages add up to 1, or stand under two lines through a corner. ASME III, division 5, HBB-T
  gives (0.3, 0.3) for the steels 304 and 316, (0.1, 0.1) for 2.25Cr-1Mo and alloy 800H, and (0.1, 0.01) for
  9Cr-1Mo-V: read in C. Gong and others, SMiRT-25 (2019), figure 2, not in the code. Other papers
  repeat the first and that of 800H; for 2.25Cr-1Mo this figure is the only source.
- **One verdict**: the weakest place with its body, runs and hours, which of the two does it, and how much
  hotter it could be: the least of what the weakest place of each body allows. The table shows which part of the run uses the life.

## Limits

- Stresses of a Static study do not relax, which is on the safe side for loads that stay and far too
  hard for heat stresses. Compute those as a Nonlinear Static study with creep and take its states.
- Outside the tests of the material the life is a guess; the nodes where that matters are counted.
- Both meshes must be the same when temperatures come from a study.
- Time spent under pressure and time under pull count the same.

## Material

Alloy 800H carries rupture and creep rate from one report (Booker, ORNL); the alloys 718, 713C and 247
have rupture only ([material-data.md](material-data.md)).

## Tests

`kangal-fatigue` (`course_tests.rs`): loads that stand, a jump, a ramp against its integral, rising heat, slowing
creep, the reserve. Through the window (`session_creep_life_tests.rs`): a tube of alloy 800H under
pressure against the equations of the report by hand, then with tables; a steel without values is refused.

## Not built

- Measured times to a small strain as a property of a material: makers print them, but no table
  with a free, readable source is known.
- Fatigue values that depend on the temperature of each cycle.
