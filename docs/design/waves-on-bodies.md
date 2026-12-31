# Design note: waves on large bodies

Antennas beside bodies of metal that are large against the wave: a car, a mast, a
housing. The air gets no elements; only the skin of the bodies has unknowns. Built:
currents on the skin, own currents. Waves in
closed spaces, ports and antennas with their feed are in [waves.md](waves.md).

| Part | Where |
|---|---|
| Skin, equations, fields, own shapes | `crates/kangal-surface-waves/src/` |
| What the study asks for and gives | `crates/kangal-model/src/analysis/forms/waves/on_body.rs` |
| Antenna on a Body study, Small Antenna | `crates/kangal-cmd-analysis/src/forms/waves/on_body/` |

## Currents on the skin

* **Unknowns.** For each edge that two triangles share, the current across it per length.
  An edge with more than two faces is refused. Skins of hollows are left out: no wave
  gets there.
* **Equations.** The electric field has no part along the metal; inside a closed skin
  there is no magnetic field. Either alone has no single solution at the resonances of
  the space inside (for a ball the first is at `k a = 2.7437`), the mean of both has one
  at every frequency. An open skin takes the electric one alone.
* **Integrals.** Three points on each triangle. Triangles nearer than 2.5 longest edges:
  `1/R` by hand, the rest by 48 points.
* **Matrix.** Full, up to 10 000 edges (1.6 GB).
* **Sources.** Short rods with a given current. Each is solved alone; what two hear of
  each other is the share of the power with both matched, for pairs that hand over less
  than a tenth.
* **Power** is the sum of the pattern over all directions, not the work of the antenna:
  with the mean of both equations the first is nearer to the truth (ball, 480 edges: off
  by 3 % against 1.5 to 7 %).
* **Ground.** An endless plane of metal, by the image of everything. Bodies stand clear
  of it.
* **Own currents.** `X I = λ R I` with `Z = R + jX`; the few values of `R` that count
  make a small matrix. Up to 4000 edges.

The result says how many edges go into a wave (15 sharp, below 8 not to be trusted) and
how much of the field is left inside the bodies, where there is none in truth.

## By formula

Dishes and a wave past an edge are formulas for one trade each. They are a plugin and
not part of the program: decided so that the program keeps what many need.

## Limits

* Metal that loses nothing, and nothing else: no glass, tyres, plastics.
* No whole car, ship or aircraft was held against a measured answer; the result says so.
* Not there: antennas drawn on the body or fed at a gap, the field of an Antenna study as
  source, matrices in short sums for more edges, rays between several bodies, real ground.
* The echo of a body is not a result.

## Tests

`crates/kangal-surface-waves/tests/balls.rs`: an antenna beside a ball and what a second one
hears, against their series; own currents of a ball, closed; the ground against a second
ball. Window:
`crates/kangal-commands/tests/analysis/session_waves_tests.rs`.

## Sources

S. M. Rao, D. R. Wilton, A. W. Glisson, IEEE Trans. Antennas Propag. 30 (1982) 409.
A. Tzoulis, T. F. Eibert, Adv. Radio Sci. 2 (2004) 93. R. F. Harrington, J. R. Mautz, IEEE
Trans. Antennas Propag. 19 (1971) 622.
