# Design note: Shaft Not Round

A shaft with a flat, a keyway, a square or two poles bends more easily one way than
the other. Between the two critical speeds that gives it swings up by itself, whatever
its balance; its weight shakes it twice a turn. Engine:
`crates/kangal-rotor/src/uneven.rs`. Shaft, bearings and wheels are taken as in
[rotor-dynamics.md](rotor-dynamics.md).

## Method

Seen from the shaft everything stands still while the bearings are the same all round.
With `w` the speed, `J = [0 -1; 1 0]`, `L` the mass of the ways, `T` that of the tilting
sections and `C` the damping of the bearings (which stands still outside):

`M x'' + (C + b K + 2 w L J) x' + (K - w² (L - T) + w C J) x = f`

* A disc with the inertias `d` across and `p` about the axis adds `w (2 d - p) J` to the
  second term and `w² (p - d)` to the last one. For a thin section `p = 2 d`, or the sum of
  both when it is not round, so its tilting has no coupling.
* `b K` is the loss of the material, which turns with the shaft.
* **From solids** (`structure/rotor.rs`): three cuts in each piece give, about the middle
  of the section, the mean second moment, by which part the largest is above it, and where
  it stands around the shaft. Below 0.3 % the piece counts as round: the edge of a cut mesh
  is a row of chords. Both planes bend with the shapes of the mean section.
* **Bands.** The growth is the largest real part of the motions, found at even speeds. The
  number of ways in which the last term is negative goes up by one at every critical
  speed; where it goes up by two between neighbours a band lies between them, and the
  speeds between are halved until one falls inside. So no band is missed because it is
  narrow, if it is wider than a millionth of the highest speed. The ends are then halved
  in on.
* **Weight.** `m g (cos w t, -sin w t)`: it goes round backward once a turn. Of the answer
  one part stands still outside, the sag, the other goes round twice a turn.

For one mass with the own speeds `w1 < w2`: it grows between them, fastest by about
`(w2² - w1²) / (4 w)`; damping from outside of `(w2² - w1²) / (4 w²)` of the critical one
stops it; its weight shakes it most at `w1 w2 / sqrt(2 (w1² + w2²))`. O. N. Kirillov,
arXiv 1012.0892, has the band between the two speeds; the rest is worked out here.

## Limits

* Bearings that are stiffer one way than the other are refused: then there are no axes in
  which all stands still. Films of oil are of that kind.
* Wheels are rigid and round. A section off the axis bends about its own middle, but
  its unbalance is for [Unbalance Response](unbalance-case.md).
* Right on a critical speed without damping the weight has no answer; the curve has a gap.

## Tests

`crates/kangal-rotor/tests/uneven.rs`: one mass on two stiffnesses against the closed
forms, a round shaft against the engine that looks from outside. `src/uneven_tests.rs`: mass,
damping and stiffness of a shaft with two unlike pieces, a wheel and a bearing against the
material followed point by point in space (written, not run yet).
`crates/kangal-analysis/tests/structure/loaded.rs`: a flat bar cut from a solid. Window:
`crates/kangal-commands/tests/analysis/session_uneven_shaft_tests.rs`.
