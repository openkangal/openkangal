# Design note: Waves over time, cables

Two studies beside those of [waves at one frequency](waves.md): *Pulse through a Wall*, a pulse on
bricks that tells a whole band, and *Cables*, the equations of lines.

| Part | Place |
|---|---|
| Fields on bricks, pulse, open ends, late materials | `crates/kangal-pulse` |
| Solids as bricks, the answer on their skins | `crates/kangal-analysis/src/waves/pulse.rs` |
| Wires, shields, a wave on a wire, ready pulses | `crates/kangal-waves/src/lines/cables` |
| What the studies ask for and give | `crates/kangal-model/src/analysis/forms/waves/{pulse, cables}.rs` |
| Engines, words, help | `crates/kangal-cmd-analysis/src/forms/waves/{pulse, cables, cables_words}.rs` |

## The bricks

K. S. Yee's grid: the electric field along the edges at whole steps, the magnetic one across the
faces at half steps. The step is 0.99 of the longest that holds still.

- **Materials** at an edge are the mean of the bricks around it by area; the permeability at a face
  is that of two bricks one behind the other. Metal sets the field along its edges to 0.
- **Sides** (`Side`): metal, a mirror (half a brick, nothing flows from beyond), or open.
- **Open end** (`layer.rs`): ten bricks before metal in which each slope across them has a memory.
  Power 4 and no shift: with a shift (`al` over 0) all below its own frequency passes the layer, and
  a field of 4e-3 of the pulse stayed in the room.
- **Late materials** (`slow.rs`): the charge that follows late is kept for each edge and solved
  together with the field. A loss that is even over the band is made of three such parts, one more for
  each further factor of ten (`fitted.rs`); the outer ones turn a factor of 2 outside of the band. They
  meet the law of a board to 0.05 % of the permittivity. Parts below 0 are refused.
- **Pulse** (`pulse.rs`): its sum is 0 or next to it. One that is not leaves a charge at its source, whose
  field never dies.
- **End**: 1e-8 of the largest strength is left. When 500 periods pass first, the study says what
  still rings.

## The wall

Metal stands where the electric field ends on, mirrors on the two other sides, so an empty room carries a
plane wave as it is and the bodies repeat as in mirrors. The mean over a plane is the plane wave alone. A second line,
one brick wide and without bodies, runs along with the same step: it gives what comes in, and by its turn between
two planes what the way itself does. Where bricks grow a wave gets higher one way and lower the other,
so of the way back only the turn is taken.

- Bricks end at the ends of all bodies and at their flat sides along the axes; neighbours differ by
  1.3 at most. A brick belongs to the body its middle lies in (`inside.rs`).
- The room is a quarter of the longest wave on each side. Its bricks are a third of the size asked for
  against the wave there: with 20 in a wave the growing bricks alone cost 0.008 in a plate, with 60
  0.002.
- From `c / 2w` on (`w`: the wider side of the piece) waves leave slanting; this is told.

## Cables

Voltages and currents of `n` thin bare wires over flat metal, `C = L^-1 / c²`.

- **At one frequency** exact, with a resistor at each end. **Over time** by steps of the length of a piece, which
  are exact inside; half a piece at each end stands with its resistor. A line so short that more
  than 400 000 steps would be needed follows the first look.
- **First look**: shared inductance and shared capacitance apart. It tells which of both to fight.
- **Shield** (`shield.rs`): a tube by its wall, to 0.4 % up to a fifth of its radius. The holes of a braid are
  typed; no value of ours stands anywhere.
- **Wave** (`met.rs`): along the wire with its field upright, so only the ends drive.
- **Pulses** (`ready.rs`): formulas of papers. A current is the same as a voltage behind its resistor.
- Refused: frequencies at which the metal is more than a tenth of a wave away, or a shielded cable longer than that.

## Not there

Metal that loses in the bricks, skins that cut bricks, wires thinner than a brick, small steps in small bricks,
tetrahedra over time, gaps and guides as ports of a run over time, waves that come slanting; braids by formula,
bundles whose wires lie by chance, twisted pairs, wires with insulation or loss, cables that act back on
the field; lightning and sparks.

## Tests

`crates/kangal-pulse/tests/known.rs`: a box to rounding along each axis, a plate, one that fits the room, one that
conducts, water, metal strips that lose nothing, one piece turned all six ways, the open end. Beside their code: a drawn
plate and drawn metal (`waves/pulse.rs`), wires at four frequencies and over time, a tube against its exact form, a wave
on a wire, the peaks of the pulses. Window: `session_pulse_tests.rs`.
