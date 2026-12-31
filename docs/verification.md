# Verification

Reference problems with known answers, computed by this program. Generated
by the ignored test `write_the_table` of `kangal-verify`; do not edit. How it
works and how to add a problem: [design/verification.md](design/verification.md).

The error is a part of the reference, or the value itself where the
reference is 0. *Accepted* is agreed before the computation and holds from the
size marked with `*` on. The order is the power of the element size with which
the error falls, from the two finest meshes; with *(d)* it comes from the
differences of three meshes, because the reference is an approximation
itself. A dash: only rounding is left, or the values do not show an order.

The summary gives, of each problem, the quantity that comes nearest to what
was accepted for it: how far the program is from the reference at the finest
mesh, and how far it may be. Every other quantity is nearer; the sections below
have them all.

## Summary

| Problem | Physics | Error | Accepted | Result |
|---|---|---|---|---|
| [Patch test on a distorted mesh](#patch-test-on-a-distorted-mesh) | Static | 4.7e-14 | 1e-9 | passed |
| [Bar in tension](#bar-in-tension) | Static | 1e-11 % | 1e-4 % | passed |
| [Cantilever with an end force](#cantilever-with-an-end-force) | Static | 0.761 % | 1.5 % | passed |
| [Cantilever with an end moment](#cantilever-with-an-end-moment) | Static | 6e-7 % | 1 % | passed |
| [Torsion of a round bar](#torsion-of-a-round-bar) | Static | 0.015 % | 2 % | passed |
| [Thick curved beam in pure bending](#thick-curved-beam-in-pure-bending) | Static | 0.152 % | 4 % | passed |
| [Slender curved cantilever](#slender-curved-cantilever) | Static | 0.073 % | 1.5 % | passed |
| [Thick cylinder under pressure](#thick-cylinder-under-pressure) | Static | 0.064 % | 5 % | passed |
| [Hollow ball under pressure](#hollow-ball-under-pressure) | Static | 0.01 % | 1 % | passed |
| [Strip with a hole in tension](#strip-with-a-hole-in-tension) | Static | 0.035 % | 3 % | passed |
| [Two load cases add up](#two-load-cases-add-up) | Static | 4.4e-14 | 1e-8 | passed |
| [Balance of forces, moments and energy](#balance-of-forces-moments-and-energy) | Static | 7.6e-13 | 1e-8 | passed |
| [Bar under its own weight](#bar-under-its-own-weight) | Static | 0.014 % | 0.1 % | passed |
| [Spinning solid disc](#spinning-solid-disc) | Static | 0.092 % | 2 % | passed |
| [Heated bar between sliders](#heated-bar-between-sliders) | Thermal stress | 2e-12 % | 1e-4 % | passed |
| [Heated strip of two metals](#heated-strip-of-two-metals) | Thermal stress | 0.002 % | 2 % | passed |
| [Press fit of two rings](#press-fit-of-two-rings) | Nonlinear | 0.296 % | 5 % | passed |
| [Ball on a plane](#ball-on-a-plane) | Nonlinear | 3.503 % | 5 % | passed |
| [Block on a slope](#block-on-a-slope) | Nonlinear | 2e-5 % | 0.1 % | passed |
| [First frequency of a cantilever](#first-frequency-of-a-cantilever) | Frequency | 0.08 % | 1 % | passed |
| [Buckling of a column](#buckling-of-a-column) | Buckling | 0.079 % | 1 % | passed |
| [Cantilever at resonance](#cantilever-at-resonance) | Response | 0.033 % | 1 % | passed |
| [Spinning disc on one sector](#spinning-disc-on-one-sector) | Static | 0.126 % | 2 % | passed |
| [Ring by nodal diameters](#ring-by-nodal-diameters) | Frequency | 0.532 % | 2 % | passed |
| [Limit pressure of a thick cylinder](#limit-pressure-of-a-thick-cylinder) | Nonlinear | 0.421 % | 2 % | passed |
| [Collapse of a beam](#collapse-of-a-beam) | Nonlinear | 3.228 % | 4 % | passed |
| [Limit pull of a strip with a hole](#limit-pull-of-a-strip-with-a-hole) | Nonlinear | 1.576 % | 3 % | passed |
| [Cantilever bent far over](#cantilever-bent-far-over) | Nonlinear | 0.134 % | 1 % | passed |
| [Rubber drawn to twice its length](#rubber-drawn-to-twice-its-length) | Nonlinear | 0.075 % | 0.2 % | passed |
| [Heat through the wall of a tube](#heat-through-the-wall-of-a-tube) | Thermal | 3e-4 % | 0.5 % | passed |
| [Plate with cooled edges](#plate-with-cooled-edges) | Thermal | 0.023 % | 1 % | passed |
| [Fin in moving air](#fin-in-moving-air) | Thermal | 0.013 % | 0.5 % | passed |
| [Heated cylinder, cone and sphere](#heated-cylinder-cone-and-sphere) | Thermal stress | 0.391 % | 3 % | passed |
| [Bar with a varying end temperature](#bar-with-a-varying-end-temperature) | Thermal | 0.004 % | 1 % | passed |
| [Heat across a joint of two bars](#heat-across-a-joint-of-two-bars) | Thermal | 9e-13 % | 1e-4 % | passed |
| [Missions of a hot spinning disc](#missions-of-a-hot-spinning-disc) | Fatigue | 0.281 % | 5 % | passed |
| [Layers as one material](#layers-as-one-material) | Static | 1e-6 % | 0.01 % | passed |
| [Stiffest beam of half the volume](#stiffest-beam-of-half-the-volume) | Topology | 0.022 % | 0.2 % | passed |
| [Soap film between two rings](#soap-film-between-two-rings) | Form finding | 0.007 % | 0.5 % | passed |
| [Hanging strip](#hanging-strip) | Form finding | 0.013 % | 0.2 % | passed |
| [Laminar flow in a round pipe](#laminar-flow-in-a-round-pipe) | Flow | 0.017 % | 2 % | passed |
| [Shaft turning in a wide bearing](#shaft-turning-in-a-wide-bearing) | Flow | 0.173 % | 2 % | passed |
| [Square room with a sliding lid](#square-room-with-a-sliding-lid) | Flow | 2.02 % | 3 % | passed |
| [Flow over a step](#flow-over-a-step) | Flow | 0.641 % | 2 % | passed |
| [Friction on a flat plate](#friction-on-a-flat-plate) | Flow | 0.379 % | 3 % | passed |
| [Rod across a steady stream](#rod-across-a-steady-stream) | Flow | 0.175 % | 2 % | passed |
| [Eddies behind a rod](#eddies-behind-a-rod) | Flow | 1.133 % | 3 % | passed |
| [Turbulent flow in a smooth pipe](#turbulent-flow-in-a-smooth-pipe) | Flow | 2.37 % | 6 % | passed |
| [Turbulent flow in a rough pipe](#turbulent-flow-in-a-rough-pipe) | Flow | 2.694 % | 6 % | passed |
| [Channel with warm walls](#channel-with-warm-walls) | Flow | 0.061 % | 1 % | passed |
| [Air rising at a warm wall](#air-rising-at-a-warm-wall) | Flow | 0.024 % | 2 % | passed |
| [Plate cooled by a flow](#plate-cooled-by-a-flow) | Flow | 0.045 % | 1 % | passed |
| [Flow warmed through a plate](#flow-warmed-through-a-plate) | Flow | 0.516 % | 2 % | passed |

## Patch test on a distorted mesh

The surface nodes of a box with irregular elements are moved by a linear field, then by a rigid motion. Errors are parts of the largest displacement or stress; the parabolic elements are curved.

Reference: closed form, a linear field has constant stress, a rigid motion none.

Inputs: length 20 mm, width 15 mm, height 10 mm, largest strain 0.001, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | linear elements: displacement off the field | linear elements: stress off the constant | linear elements: stress of a rigid motion | parabolic elements: displacement off the field | parabolic elements: stress off the constant | parabolic elements: stress of a rigid motion |
|---|---|---|---|---|---|---|---|---|
| 5* | 144 | 315 | 1.4e-16 | 7.4e-16 | 2.5e-15 | 9.4e-16 | 7.2e-15 | 1.1e-14 |
| 2.5 | 1152 | 1989 | 5.4e-16 | 3.0e-15 | 5.8e-15 | 2.0e-15 | 2.4e-14 | 4.7e-14 |
| **Reference** | | | 0 | 0 | 0 | 0 | 0 | 0 |
| **Accepted** | | | 1e-9 | 1e-9 | 1e-9 | 1e-9 | 1e-9 | 1e-9 |
| **Order** | | | - | - | - | - | - | - |
| **Result** | | | passed | passed | passed | passed | passed | passed |

## Bar in tension

A bar pulled at one end by a force spread over the end face; sliders on the other end and on two long faces.

Reference: closed form, uniform uniaxial stress.

Inputs: length 60 mm, width 12 mm, height 8 mm, force 9600 N, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | elongation (mm) | change of width (mm) | largest von Mises stress (MPa) | strain energy (N mm) | reaction along the bar (N) |
|---|---|---|---|---|---|---|---|
| 6* | 320 | 695 | 0.028571 (3e-13 %) | -0.0017143 (5e-13 %) | 100 (6e-12 %) | 137.14 (3e-13 %) | -9600 (5e-13 %) |
| 4 | 958 | 1809 | 0.028571 (1e-12 %) | -0.0017143 (2e-12 %) | 100 (5e-12 %) | 137.14 (1e-12 %) | -9600 (1e-12 %) |
| 3 | 2539 | 4422 | 0.028571 (6e-13 %) | -0.0017143 (2e-13 %) | 100 (1e-11 %) | 137.14 (6e-13 %) | -9600 (1e-12 %) |
| **Reference** | | | 0.028571 | -0.0017143 | 100 | 137.14 | -9600 |
| **Accepted** | | | 1e-4 % | 1e-4 % | 1e-4 % | 1e-4 % | 1e-4 % |
| **Order** | | | - | - | - | - | - |
| **Result** | | | passed | passed | passed | passed | passed |

## Cantilever with an end force

A square bar clamped at one end, a force across it spread over the other end.

Reference: closed form, Timoshenko beam; bending stress of Saint-Venant's flexure.

Inputs: length 100 mm, side of the section 10 mm, force 1000 N, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | deflection of the end (mm) | bending stress at half length (MPa) |
|---|---|---|---|---|
| 5 | 896 | 1770 | -1.9028 (0.877 %) | 299.92 (0.028 %) |
| 3.5* | 2629 | 4694 | -1.9041 (0.807 %) | 299.99 (0.004 %) |
| 2.5 | 7262 | 11975 | -1.905 (0.761 %) | 300.01 (0.003 %) |
| **Reference** | | | -1.9196 | 300 |
| **Accepted** | | | 1.5 % | 1 % |
| **Order** | | | 1.0 (d) | 0.7 |
| **Result** | | | passed | passed |

## Cantilever with an end moment

A square bar clamped at one end, with a wider head at the other; equal pressures push on the back of the head above the bar and pull below it.

Reference: closed form, pure bending of a prismatic bar.

Inputs: length up to the head 100 mm, side of the section 10 mm, overhang and thickness of the head 10 mm, pressure 10 MPa, moment it makes 20000 N mm, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | curvature (1/mm) | bending stress (MPa) |
|---|---|---|---|---|
| 5 | 1155 | 2256 | 1.1429e-4 (1e-6 %) | 120 (6e-6 %) |
| 3.5* | 3585 | 6414 | 1.1429e-4 (9e-8 %) | 120 (9e-7 %) |
| 2.5 | 9372 | 15456 | 1.1429e-4 (6e-8 %) | 120 (6e-7 %) |
| **Reference** | | | 1.1429e-4 | 120 |
| **Accepted** | | | 0.5 % | 1 % |
| **Order** | | | - | 1.3 |
| **Result** | | | passed | passed |

## Torsion of a round bar

A round bar held at one end, the other end turned about the axis by a prescribed angle.

Reference: closed form, Coulomb's torsion of a circular section.

Inputs: radius 10 mm, length 30 mm, angle 0.002 rad, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | torque at the turned end (N mm) | torque at the held end (N mm) | shear stress at the surface (MPa) |
|---|---|---|---|---|---|
| 5 | 1795 | 3337 | 84582 (3e-4 %) | -84582 (3e-4 %) | 53.875 (0.053 %) |
| 3.5* | 2817 | 4649 | 84581 (1e-4 %) | -84581 (1e-4 %) | 53.863 (0.031 %) |
| 2.5 | 7000 | 10890 | 84581 (8e-5 %) | -84581 (8e-5 %) | 53.854 (0.015 %) |
| **Reference** | | | 84581 | -84581 | 53.846 |
| **Accepted** | | | 0.5 % | 0.5 % | 2 % |
| **Order** | | | 1.9 | 1.9 | 2.5 |
| **Result** | | | passed | passed | passed |

## Thick curved beam in pure bending

A quarter of a thick ring between sliders on its flat sides; one end on a slider, the other turned about the centre by a prescribed angle and free along the radius.

Reference: closed form, Golovin's solution for a curved bar (plane strain).

Inputs: inner radius 20 mm, outer radius 40 mm, thickness 6 mm, turn of the end 0.001 rad, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | moment at the turned end (N mm) | hoop stress inside (MPa) | hoop stress outside (MPa) |
|---|---|---|---|---|---|
| 5 | 639 | 1283 | 19291 (0.029 %) | -61.8 (0.833 %) | 39.582 (0.176 %) |
| 3.5* | 1605 | 2991 | 19287 (0.007 %) | -62.181 (0.222 %) | 39.536 (0.061 %) |
| 2.5 | 4287 | 7275 | 19286 (0.002 %) | -62.225 (0.152 %) | 39.532 (0.051 %) |
| **Reference** | | | 19286 | -62.32 | 39.512 |
| **Accepted** | | | 0.5 % | 4 % | 4 % |
| **Order** | | | 3.4 | 1.2 | 0.6 |
| **Result** | | | passed | passed | passed |

## Slender curved cantilever

A quarter ring of rectangular section clamped at one end, a force along the radius spread over the other.

Reference: benchmark, MacNeal and Harder, curved beam loaded in its plane (enlarged 25 times); value by plane elasticity.

Inputs: inner radius 103 mm, outer radius 108 mm, thickness 2.5 mm, force 5 N, Young's modulus 70000 MPa, Poisson's ratio 0.25.

| Size (mm) | Elements | Nodes | deflection of the end (mm) |
|---|---|---|---|
| 2.5 | 1242 | 2898 | 2.528 (0.097 %) |
| 2* | 3381 | 6717 | 2.5283 (0.084 %) |
| 1.4 | 8289 | 15490 | 2.5286 (0.073 %) |
| **Reference** | | | 2.5304 |
| **Accepted** | | | 1.5 % |
| **Order** | | | 0.3 (d) |
| **Result** | | | passed |

## Thick cylinder under pressure

A quarter of a tube with pressure in the bore; sliders on the planes of symmetry and on both ends.

Reference: closed form, Lamé (plane strain).

Inputs: inner radius 10 mm, outer radius 20 mm, length 8 mm, pressure 50 MPa, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | growth of the bore radius (mm) | growth of the outer radius (mm) | hoop stress in the bore (MPa) | hoop stress outside (MPa) | axial stress outside (MPa) |
|---|---|---|---|---|---|---|---|
| 4 | 398 | 786 | 0.0045383 (0.031 %) | 0.0028878 (0.037 %) | 82.785 (0.658 %) | 33.271 (0.187 %) | 10.011 (0.109 %) |
| 2* | 2801 | 4719 | 0.0045386 (0.024 %) | 0.0028882 (0.023 %) | 83.186 (0.177 %) | 33.316 (0.053 %) | 10.004 (0.045 %) |
| 1.4 | 7680 | 12104 | 0.0045396 (0.002 %) | 0.0028889 (8e-4 %) | 83.28 (0.064 %) | 33.33 (0.011 %) | 10.005 (0.046 %) |
| **Reference** | | | 0.0045397 | 0.0028889 | 83.333 | 33.333 | 10 |
| **Accepted** | | | 0.5 % | 0.5 % | 5 % | 5 % | 5 % |
| **Order** | | | 7.4 | 9.8 | 3.0 | 4.7 | -0.1 |
| **Result** | | | passed | passed | passed | passed | passed |

## Hollow ball under pressure

A piece of a hollow ball, cut by two planes and two cones through the centre, with sliders on the cuts and pressure inside.

Reference: closed form, Lamé (ball).

Inputs: inner radius 10 mm, outer radius 20 mm, pressure 50 MPa, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | growth of the inner radius (mm) | growth of the outer radius (mm) | hoop stress inside (MPa) | hoop stress outside (MPa) |
|---|---|---|---|---|---|---|
| 4 | 489 | 927 | 0.0019023 (0.129 %) | 7.135e-4 (0.109 %) | 35.247 (1.308 %) | 10.696 (0.167 %) |
| 2* | 3383 | 5515 | 0.0019045 (0.015 %) | 7.1423e-4 (0.008 %) | 35.643 (0.199 %) | 10.711 (0.034 %) |
| 1.5 | 7878 | 12289 | 0.0019046 (0.01 %) | 7.1427e-4 (0.003 %) | 35.696 (0.051 %) | 10.713 (0.009 %) |
| **Reference** | | | 0.0019048 | 7.1429e-4 | 35.714 | 10.714 |
| **Accepted** | | | 1 % | 1 % | 6 % | 6 % |
| **Order** | | | 1.5 | 3.9 | 4.8 | 4.6 |
| **Result** | | | passed | passed | passed | passed |

## Strip with a hole in tension

A quarter of a strip with a central round hole, pulled along its length; sliders on the planes of symmetry and on both flat sides. The elements at the hole have a quarter of the size.

Reference: closed form, Howland's strip, in the fit of Peterson's charts.

Inputs: radius of the hole 5 mm, half width 25 mm, half length 60 mm, thickness 4 mm, tension 100 MPa, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | largest stress over the tension |
|---|---|---|---|
| 4 | 1596 | 3135 | 3.1288 (0.635 %) |
| 3* | 3649 | 6615 | 3.1335 (0.485 %) |
| 2 | 10143 | 17197 | 3.1499 (0.035 %) |
| **Reference** | | | 3.1488 |
| **Accepted** | | | 3 % |
| **Order** | | | - |
| **Result** | | | passed |

## Two load cases add up

A gusset plate 80 by 60 with a sloping side, clamped in two holes; a force in its bore, a pressure on one flat side, and both together on the same mesh.

Reference: closed form, linearity.

Inputs: thickness 10 mm, force along x 500 N, force along y -2000 N, pressure 0.5 MPa, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | displacement off the sum | stress off the sum |
|---|---|---|---|---|
| 8* | 1466 | 2817 | 8.4e-16 | 3.4e-14 |
| 5 | 3228 | 5733 | 8.4e-16 | 4.4e-14 |
| **Reference** | | | 0 | 0 |
| **Accepted** | | | 1e-8 | 1e-8 |
| **Order** | | | - | - |
| **Result** | | | passed | passed |

## Balance of forces, moments and energy

An angle bracket clamped at the end of its base; a pressure on the outside of the wall, and a second case with a force on its top.

Reference: closed form, equilibrium, Clapeyron's and Betti's theorems.

Inputs: base 60 mm, height 48 mm, wall and base thickness 8 mm, width 30 mm, pressure 1 MPa, force along y -500 N, force along z 200 N, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | reaction to the pressure (N) | force left over, over the load | moment left over, over that of the load | work less strain energy, over the work | difference of the two mutual works, over one |
|---|---|---|---|---|---|---|---|
| 8* | 550 | 1185 | -1440 (9e-11 %) | 1.3e-12 | 9.6e-13 | 3.3e-13 | 1.0e-15 |
| 5 | 1984 | 3675 | -1440 (7e-12 %) | 7.6e-13 | 3.5e-13 | 7.0e-13 | 3.5e-16 |
| **Reference** | | | -1440 | 0 | 0 | 0 | 0 |
| **Accepted** | | | 1e-6 % | 1e-8 | 1e-8 | 1e-8 | 1e-8 |
| **Order** | | | - | - | - | - | - |
| **Result** | | | passed | passed | passed | passed | passed |

## Bar under its own weight

A bar hanging from a slider on its upper end.

Reference: closed form, slender bar in uniaxial tension.

Inputs: length 1000 mm, side of the section 100 mm, gravity 9810 mm/s², density 7.85e-9 t/mm³, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | stress at the top (MPa) | sinking of the end (mm) | reaction (N) |
|---|---|---|---|---|---|
| 80* | 272 | 611 | 0.076815 (0.251 %) | 1.833e-4 (0.031 %) | 770.08 (2e-12 %) |
| 50 | 896 | 1770 | 0.076901 (0.139 %) | 1.8333e-4 (0.014 %) | 770.08 (5e-12 %) |
| **Reference** | | | 0.077009 | 1.8335e-4 | 770.09 |
| **Accepted** | | | 1 % | 0.1 % | 1e-4 % |
| **Order** | | | - | - | - |
| **Result** | | | passed | passed | passed |

## Spinning solid disc

A thin free disc turning about its axis; a quarter of it.

Reference: closed form, rotating disc in plane stress.

Inputs: radius 100 mm, thickness 4 mm, speed 1000 rad/s, density 7.85e-9 t/mm³, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | stress at the centre (MPa) | growth of the rim (mm) |
|---|---|---|---|---|
| 12* | 1597 | 3364 | 32.39 (0.027 %) | 0.0065412 (0.006 %) |
| 8 | 1062 | 2265 | 32.411 (0.092 %) | 0.0065407 (0.014 %) |
| **Reference** | | | 32.381 | 0.0065417 |
| **Accepted** | | | 2 % | 1 % |
| **Order** | | | - | - |
| **Result** | | | passed | passed |

## Heated bar between sliders

A bar with sliders on both ends, free across, warmed evenly.

Reference: closed form, hindered expansion.

Inputs: length 60 mm, width 12 mm, height 8 mm, expansion 1.2e-5 1/K, rise of temperature 100 K, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | stress along the bar (MPa) | change of width (mm) | strain energy (N mm) |
|---|---|---|---|---|---|
| 6* | 320 | 695 | -252 (0 %) | 0.01872 (2e-13 %) | 870.91 (1e-12 %) |
| 4 | 958 | 1809 | -252 (0 %) | 0.01872 (2e-13 %) | 870.91 (2e-12 %) |
| **Reference** | | | -252 | 0.01872 | 870.91 |
| **Accepted** | | | 1e-4 % | 1e-4 % | 1e-4 % |
| **Order** | | | - | - | - |
| **Result** | | | passed | passed | passed |

## Heated strip of two metals

Two bonded layers with meshes that do not match, clamped at one end, warmed evenly.

Reference: closed form, Timoshenko's bimetal strip.

Inputs: length 60 mm, width 4 mm, thickness of a layer 2 mm, Young's modulus of the lower layer 210000 MPa, Young's modulus of the upper layer 70000 MPa, Poisson's ratio of both 0.3, expansion of the lower layer 1.2e-5 1/K, expansion of the upper layer 2.4e-5 1/K, rise of temperature 100 K.

| Size (mm) | Elements | Nodes | curvature (1/mm) |
|---|---|---|---|
| 2* | 2011 | 4348 | -4.1519e-4 (0.046 %) |
| 1.2 | 6776 | 12469 | -4.1539e-4 (0.002 %) |
| **Reference** | | | -4.1538e-4 |
| **Accepted** | | | 2 % |
| **Order** | | | - |
| **Result** | | | passed |

## Press fit of two rings

A bush in a ring, drawn with the difference of their radii, without friction; a quarter with sliders on the planes of symmetry.

Reference: closed form, Lamé (plane stress).

Inputs: bore of the bush, radius 10 mm, radius of the fit 20 mm, outer radius 32 mm, length 6 mm, difference of the radii 0.02 mm, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | pressure in the fit (MPa) | hoop stress in the bore of the ring (MPa) | hoop stress in the bore of the bush (MPa) |
|---|---|---|---|---|---|
| 4* | 636 | 1317 | 53.235 (0.099 %) | 121.17 (0.16 %) | -140.86 (0.677 %) |
| 2.5 | 2168 | 3985 | 53.159 (0.042 %) | 121.36 (0.004 %) | -141.4 (0.296 %) |
| **Reference** | | | 53.182 | 121.36 | -141.82 |
| **Accepted** | | | 1 % | 5 % | 5 % |
| **Order** | | | 2.1 | 8.8 | 2.0 |
| **Result** | | | passed | passed | passed |

## Ball on a plane

A ball pressed on a large block of the same material, without friction.

Reference: closed form, Hertz.

Inputs: radius of the ball 50 mm, force 1000 N, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | radius of the contact (mm) | largest contact pressure (MPa) |
|---|---|---|---|---|
| 0.2 | 4160 | 7139 | 0.62746 (8.738 %) | 1274.6 (26.192 %) |
| 0.14 | 6626 | 11199 | 0.65497 (4.737 %) | 1106.7 (9.571 %) |
| 0.08* | 16778 | 27920 | 0.66994 (2.56 %) | 1045.5 (3.503 %) |
| **Reference** | | | 0.68753 | 1010.1 |
| **Accepted** | | | 5 % | 5 % |
| **Order** | | | 6.0 (d) | 8.1 (d) |
| **Result** | | | passed | passed |

## Block on a slope

A flat block under its weight on a slope, with friction: 5 % below and 5 % above the slope at which it slides.

Reference: closed form, Coulomb friction.

Inputs: friction 0.3, side of the block 24 mm, thickness of the block 6 mm, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | friction over pressing force, resting | steeper slopes on which it rests |
|---|---|---|---|---|
| 8* | 142 | 349 | 0.285 (2e-5 %) | 0.0e0 |
| 5 | 433 | 951 | 0.285 (2e-5 %) | 0.0e0 |
| **Reference** | | | 0.285 | 0 |
| **Accepted** | | | 0.1 % | 1e-9 |
| **Order** | | | -0.4 | - |
| **Result** | | | passed | passed |

## First frequency of a cantilever

A slender square bar bonded from two pieces, clamped at one end.

Reference: closed form, Euler-Bernoulli beam.

Inputs: length 200 mm, side of the section 10 mm, place of the joint 80 mm, density 7.85e-9 t/mm³, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | first frequency (Hz) |
|---|---|---|---|
| 6* | 1798 | 3561 | 209.21 (0.16 %) |
| 4 | 5662 | 10115 | 209.05 (0.08 %) |
| **Reference** | | | 208.88 |
| **Accepted** | | | 1 % |
| **Order** | | | - |
| **Result** | | | passed |

## Buckling of a column

A slender square bar clamped at one end, pressed along its axis at the free one.

Reference: closed form, Euler's column.

Inputs: length 200 mm, side of the section 10 mm, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | critical force (N) |
|---|---|---|---|
| 6* | 804 | 1699 | 10810 (0.139 %) |
| 4 | 4649 | 8511 | 10803 (0.079 %) |
| **Reference** | | | 10795 |
| **Accepted** | | | 1 % |
| **Order** | | | - |
| **Result** | | | passed |

## Cantilever at resonance

A slender bar clamped at one end, its free end driven across at its first frequency.

Reference: closed form, damped oscillator and the modes of a beam.

Inputs: length 200 mm, height of the section 10 mm, width of the section 11 mm, density 7.85e-9 t/mm³, damping ratio 0.02, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | amplitude over the deflection at rest |
|---|---|---|---|
| 6* | 900 | 1889 | 24.259 (0.033 %) |
| 4 | 4597 | 8355 | 24.259 (0.033 %) |
| **Reference** | | | 24.267 |
| **Accepted** | | | 1 % |
| **Order** | | | - |
| **Result** | | | passed |

## Spinning disc on one sector

A thin disc with a bore turning about its axis, computed on a twelfth of it.

Reference: closed form, rotating disc in plane stress.

Inputs: radius of the bore 20 mm, radius 100 mm, thickness 4 mm, speed 1000 rad/s, density 7.85e-9 t/mm³, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | tangential stress at the bore (MPa) | growth of the rim (mm) |
|---|---|---|---|---|
| 6* | 645 | 1404 | 65.063 (0.381 %) | 0.0077742 (0.013 %) |
| 4 | 2193 | 4384 | 65.23 (0.126 %) | 0.0077781 (0.037 %) |
| **Reference** | | | 65.312 | 0.0077752 |
| **Accepted** | | | 2 % | 1 % |
| **Order** | | | - | - |
| **Result** | | | passed | passed |

## Ring by nodal diameters

A thin ring clamped at its bore, computed on a twelfth of it.

Reference: closed form, Leissa, Vibration of Plates, annular plates.

Inputs: radius of the bore 50 mm, radius 100 mm, thickness 2 mm, density 7.85e-9 t/mm³, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | frequency without nodal diameter (Hz) | with one (Hz) | with two (Hz) | with three (Hz) |
|---|---|---|---|---|---|---|
| 8* | 626 | 1337 | 653.08 (0.834 %) | 666.13 (0.53 %) | 735.7 (0.455 %) | 926.56 (0.529 %) |
| 5 | 1249 | 2626 | 651.12 (0.532 %) | 664.06 (0.217 %) | 733.47 (0.15 %) | 923.81 (0.229 %) |
| **Reference** | | | 647.67 | 662.62 | 732.37 | 921.69 |
| **Accepted** | | | 2 % | 2 % | 2 % | 2 % |
| **Order** | | | - | - | - | - |
| **Result** | | | passed | passed | passed | passed |

## Limit pressure of a thick cylinder

A tube held along its axis, under a pressure inside that rises until the whole wall yields; a quarter with sliders.

Reference: closed form, Hill, thick tube after von Mises.

Inputs: inner radius 100 mm, outer radius 200 mm, length 25 mm, yield stress 240 MPa, plastic front at the first reading 150 mm, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | limit pressure (MPa) | growth of the outer radius (mm) |
|---|---|---|---|---|
| 25 | 546 | 1129 | 191.65 (0.227 %) | 0.13524 (0.107 %) |
| 16* | 1565 | 2909 | 191.9 (0.1 %) | 0.13599 (0.658 %) |
| 10 | 7396 | 12350 | 192.02 (0.037 %) | 0.13567 (0.421 %) |
| **Reference** | | | 192.09 | 0.1351 |
| **Accepted** | | | 2 % | 2 % |
| **Order** | | | 1.9 | - |
| **Result** | | | passed | passed |

## Collapse of a beam

An ideally plastic beam on two supports with a force on its middle section, loaded past first yield, unloaded, and loaded until it collapses; a quarter with sliders.

Reference: closed form, plastic hinge theory.

Inputs: half length 200 mm, height 10 mm, half width 5 mm, yield stress 240 MPa, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | collapse force on the quarter (N) | spring back of the middle (mm) |
|---|---|---|---|---|
| 5 | 1182 | 2625 | 153.05 (2.034 %) | 4.3158 (4.898 %) |
| 3* | 3573 | 6709 | 154.66 (3.108 %) | 4.1694 (1.338 %) |
| 2 | 16309 | 28075 | 154.84 (3.228 %) | 4.1384 (0.586 %) |
| **Reference** | | | 150 | 4.1143 |
| **Accepted** | | | 4 % | 2 % |
| **Order** | | | 6.1 (d) | 4.5 (d) |
| **Result** | | | passed | passed |

## Limit pull of a strip with a hole

An ideally plastic strip with a central hole, pulled along its length until the section beside the hole flows; an eighth with sliders.

Reference: closed form, limit analysis, plane stress.

Inputs: radius of the hole 10 mm, half width 25 mm, half length 60 mm, thickness 2 mm, yield stress 240 MPa, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | limit pull (N) |
|---|---|---|---|
| 6 | 312 | 711 | 14892 (3.418 %) |
| 4* | 1322 | 2810 | 14667 (1.856 %) |
| 2.5 | 2283 | 4764 | 14627 (1.576 %) |
| **Reference** | | | 14400 |
| **Accepted** | | | 3 % |
| **Order** | | | 2.1 (d) |
| **Result** | | | passed |

## Cantilever bent far over

A thin elastic cantilever under a force at its end that keeps its direction, bent through more than half a right angle.

Reference: closed form, elastica, Bisshopp and Drucker 1945.

Inputs: length 100 mm, height 2 mm, width 2 mm, force 112 N, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | way of the end across (mm) | way of the end towards the clamp (mm) |
|---|---|---|---|---|
| 3 | 198 | 603 | 66.783 (0.319 %) | 32.703 (0.582 %) |
| 2* | 951 | 2160 | 66.944 (0.079 %) | 32.835 (0.181 %) |
| 1.4 | 1720 | 3609 | 66.963 (0.05 %) | 32.85 (0.134 %) |
| **Reference** | | | 66.996 | 32.894 |
| **Accepted** | | | 1 % | 1 % |
| **Order** | | | 2.9 (d) | 3.0 (d) |
| **Result** | | | passed | passed |

## Rubber drawn to twice its length

A block of nearly incompressible Mooney-Rivlin rubber, its end moved until it is twice as long; an eighth with sliders.

Reference: closed form, Mooney 1940, Rivlin 1948.

Inputs: length 30 mm, side of the section 20 mm, first constant 0.3 MPa, second constant 0.1 MPa, bulk modulus 2000 MPa.

| Size (mm) | Elements | Nodes | force at the end (N) | true stress along the pull (MPa) |
|---|---|---|---|---|
| 10* | 134 | 303 | 489.83 (0.035 %) | 2.4482 (0.075 %) |
| 7 | 496 | 941 | 489.83 (0.035 %) | 2.4482 (0.075 %) |
| **Reference** | | | 490 | 2.45 |
| **Accepted** | | | 0.2 % | 0.2 % |
| **Order** | | | - | - |
| **Result** | | | passed | passed |

## Heat through the wall of a tube

A tube with a given temperature inside and outside, steady.

Reference: closed form, radial conduction.

Inputs: inner radius 20 mm, outer radius 40 mm, length 10 mm, conductivity 0.05 W/(mm K), temperature inside 100 °C, temperature outside 20 °C.

| Size (mm) | Elements | Nodes | temperature at the middle radius (°C) | heat flow (W) |
|---|---|---|---|---|
| 6* | 471 | 943 | 53.204 (0.003 %) | 362.6 (0.002 %) |
| 4 | 2067 | 3597 | 53.203 (1e-4 %) | 362.59 (3e-4 %) |
| **Reference** | | | 53.203 | 362.59 |
| **Accepted** | | | 0.2 % | 0.5 % |
| **Order** | | | 6.5 | 4.3 |
| **Result** | | | passed | passed |

## Plate with cooled edges

NAFEMS T4: steady heat flow in a rectangle with one side at a given temperature and two sides cooled by convection.

Reference: benchmark, NAFEMS T4.

Inputs: width 600 mm, height 1000 mm, conductivity 52 W/(m K), film coefficient 750 W/(m² K).

| Size (mm) | Elements | Nodes | temperature at point E (°C) |
|---|---|---|---|
| 80 | 804 | 1725 | 18.323 (0.402 %) |
| 50* | 2477 | 5035 | 18.248 (0.009 %) |
| 30 | 11919 | 20770 | 18.254 (0.023 %) |
| **Reference** | | | 18.25 |
| **Accepted** | | | 1 % |
| **Order** | | | - |
| **Result** | | | passed |

## Fin in moving air

A flat aluminium fin, warm at its root and cooled by air on all other faces.

Reference: closed form, fin equation with a cooled tip.

Inputs: length 60 mm, width 10 mm, thickness 2 mm, conductivity 180 W/(m K), film coefficient 60 W/(m² K), temperature of the root 90 °C, temperature of the air 20 °C.

| Size (mm) | Elements | Nodes | heat from the root (W) | temperature of the tip (°C) |
|---|---|---|---|---|
| 4* | 414 | 939 | 4.2264 (0.013 %) | 58.128 (0.004 %) |
| 2.5 | 732 | 1623 | 4.2264 (0.013 %) | 58.129 (0.002 %) |
| **Reference** | | | 4.2269 | 58.13 |
| **Accepted** | | | 0.5 % | 0.5 % |
| **Order** | | | - | - |
| **Result** | | | passed | passed |

## Heated cylinder, cone and sphere

NAFEMS LE11: a solid of a cylinder, a cone and a sphere with a temperature that varies along the radius and the axis.

Reference: benchmark, NAFEMS LE11.

Inputs: expansion 2.3e-4 1/K, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | stress zz at point A (MPa) |
|---|---|---|---|
| 200 | 1707 | 3036 | -101.08 (3.737 %) |
| 120* | 6694 | 10882 | -103.29 (1.633 %) |
| 80 | 23743 | 36520 | -104.59 (0.391 %) |
| **Reference** | | | -105 |
| **Accepted** | | | 3 % |
| **Order** | | | 1.0 (d) |
| **Result** | | | passed |

## Bar with a varying end temperature

NAFEMS T3: one-dimensional heat flow in a bar whose end temperature follows a sine; the temperature near that end after 32 s.

Reference: benchmark, NAFEMS T3.

Inputs: length 100 mm, conductivity 35 W/(m K), density 7200 kg/m³, heat capacity 440.5 J/(kg K).

| Size (mm) | Elements | Nodes | temperature after 32 s (°C) |
|---|---|---|---|
| 10* | 192 | 447 | 36.69 (0.247 %) |
| 5 | 896 | 1770 | 36.598 (0.004 %) |
| **Reference** | | | 36.6 |
| **Accepted** | | | 1 % |
| **Order** | | | - |
| **Result** | | | passed |

## Heat across a joint of two bars

A copper and a steel bar end to end with meshes that do not match and a contact resistance.

Reference: closed form, thermal resistances in series.

Inputs: side of the section 12 mm, length of the copper bar 20 mm, length of the steel bar 30 mm, conductivity of copper 380 W/(m K), conductivity of steel 16 W/(m K), contact conductance 2000 W/(m² K), temperature of the hot end 200 °C, temperature of the cold end 20 °C.

| Size (mm) | Elements | Nodes | heat (W) | drop across the joint (K) |
|---|---|---|---|---|
| 5* | 1194 | 2219 | 10.677 (2e-13 %) | 37.073 (2e-13 %) |
| 3 | 4736 | 7901 | 10.677 (9e-13 %) | 37.073 (4e-13 %) |
| **Reference** | | | 10.677 | 37.073 |
| **Accepted** | | | 1e-4 % | 1e-4 % |
| **Order** | | | - | - |
| **Result** | | | passed | passed |

## Missions of a hot spinning disc

A thin free disc that starts, runs hot for an hour and stops; a quarter of it.

Reference: closed form, rotating disc in plane stress, Goodman's line, Larson and Miller's parameter.

Inputs: radius 100 mm, thickness 4 mm, speed 3000 rad/s, density 7.85e-9 t/mm³, temperature 900 K, endurance limit 250 MPa, tensile strength 900 MPa, creep parameter at 100 MPa 24000 K, creep parameter at 1000 MPa 20000 K, constant of the creep parameter 20, Young's modulus 210000 MPa, Poisson's ratio 0.3.

| Size (mm) | Elements | Nodes | safety of starts and stops at the centre | missions to creep rupture at the centre |
|---|---|---|---|---|
| 12* | 1597 | 3364 | 1.3424 (0.02 %) | 39965 (0.087 %) |
| 8 | 1062 | 2265 | 1.3418 (0.063 %) | 39888 (0.281 %) |
| **Reference** | | | 1.3427 | 40000 |
| **Accepted** | | | 2 % | 5 % |
| **Order** | | | - | - |
| **Result** | | | passed | passed |

## Layers as one material

A pattern of stiff and soft layers without an end, homogenised.

Reference: closed form, Backus, layered media.

Inputs: Young's modulus 70000 MPa, Poisson's ratio 0.33, soft over stiff 0.05, soft part of the thickness 0.75.

| Size (mm) | Elements | Nodes | C11 (MPa) | C33 (MPa) | C44 (MPa) | C66 (MPa) |
|---|---|---|---|---|---|---|
| 2* | 36 | 36 | 24234 (3e-7 %) | 6801 (1e-6 %) | 1725.6 (1e-6 %) | 7565.8 (2e-7 %) |
| **Reference** | | | 24234 | 6801 | 1725.6 | 7565.8 |
| **Accepted** | | | 0.01 % | 0.01 % | 0.01 % | 0.01 % |
| **Order** | | | - | - | - | - |
| **Result** | | | passed | passed | passed | passed |

## Stiffest beam of half the volume

Half of a beam on two supports, its material placed by the density method.

Reference: benchmark, 88-line topology optimisation, density filter.

Inputs: elements along 60, elements across 20, filled part 0.5, filter radius 2.4 elements.

| Size (mm) | Elements | Nodes | compliance |
|---|---|---|---|
| 1* | 1200 | 2562 | 233.76 (0.022 %) |
| **Reference** | | | 233.71 |
| **Accepted** | | | 0.2 % |
| **Order** | | | - |
| **Result** | | | passed |

## Soap film between two rings

Two rings of the same size facing each other, with the least surface between.

Reference: closed form, Catenoid.

Inputs: radius of the rings 50 mm, half their distance 25 mm.

| Size (mm) | Elements | Nodes | radius of the neck (mm) | area (mm²) |
|---|---|---|---|---|
| 5* | 1260 | 693 | 42.399 (0.043 %) | 14979 (0.003 %) |
| 2.5 | 5040 | 2646 | 42.414 (0.007 %) | 14979 (9e-4 %) |
| **Reference** | | | 42.417 | 14979 |
| **Accepted** | | | 0.5 % | 0.5 % |
| **Order** | | | 3.9 | 2.9 |
| **Result** | | | passed | passed |

## Hanging strip

A strip between two level lines, found under its own weight for a given rise.

Reference: closed form, Catenary.

Inputs: half the span 50 mm, rise 30 mm, weight 0.02 N/mm².

| Size (mm) | Elements | Nodes | area over width (mm) | pull in the middle (N/mm) |
|---|---|---|---|---|
| 5* | 320 | 189 | 120.88 (0.051 %) | 0.92091 (0.22 %) |
| 2.5 | 1280 | 697 | 120.93 (0.013 %) | 0.9194 (0.055 %) |
| **Reference** | | | 120.94 | 0.91889 |
| **Accepted** | | | 0.2 % | 2 % |
| **Order** | | | 3.0 | 3.0 |
| **Result** | | | passed | passed |

## Laminar flow in a round pipe

A slice of an endless pipe of 1 m bore, driven by an even fall of pressure that gives a mean speed of 1 m/s.

Reference: closed form, Hagen and Poiseuille.

Inputs: bore 1000 mm, Reynolds number 100.

| Size (mm) | Elements | Nodes | mean speed (m/s) |
|---|---|---|---|
| 125 | 52 | 0 | 0.99196 (0.804 %) |
| 62.5* | 211 | 0 | 1.0016 (0.156 %) |
| 31.25 | 821 | 0 | 1.0002 (0.017 %) |
| **Reference** | | | 1 |
| **Accepted** | | | 2 % |
| **Order** | | | 4.9 |
| **Result** | | | passed |

## Shaft turning in a wide bearing

Fluid between two cylinders of which the inner one turns with 1 rad/s.

Reference: closed form, Couette.

Inputs: radius of the shaft 500 mm, radius of the bore 1000 mm, viscosity 0.05 Pa s.

| Size (mm) | Elements | Nodes | torque per length (N) | torque on the bore (N) |
|---|---|---|---|---|
| 125 | 162 | 0 | 0.20544 (1.91 %) | 0.20497 (2.136 %) |
| 62.5* | 630 | 0 | 0.20814 (0.619 %) | 0.20816 (0.609 %) |
| 31.25 | 2474 | 0 | 0.20908 (0.173 %) | 0.20909 (0.169 %) |
| **Reference** | | | 0.20944 | 0.20944 |
| **Accepted** | | | 2 % | 2 % |
| **Order** | | | 2.8 | 2.8 |
| **Result** | | | passed | passed |

## Square room with a sliding lid

Fluid in a square room of 1 m, driven by its lid that slides with 1 m/s.

Reference: benchmark, Botella and Peyret 1998.

Inputs: side 1000 mm, Reynolds number 1000.

| Size (mm) | Elements | Nodes | least u on the upright centre line (m/s) | largest v on the level centre line (m/s) | least v on the level centre line (m/s) |
|---|---|---|---|---|---|
| 62.5 | 256 | 0 | -0.33073 (14.885 %) | 0.30733 (18.467 %) | -0.4338 (17.697 %) |
| 31.25 | 1024 | 0 | -0.36883 (5.08 %) | 0.35746 (5.169 %) | -0.49011 (7.014 %) |
| 15.625* | 4096 | 0 | -0.38151 (1.817 %) | 0.37014 (1.806 %) | -0.51643 (2.02 %) |
| **Reference** | | | -0.38857 | 0.37694 | -0.52708 |
| **Accepted** | | | 3 % | 3 % | 3 % |
| **Order** | | | 2.2 | 2.3 | 2.7 |
| **Result** | | | passed | passed | passed |

## Flow over a step

A channel 1 m high that widens to 2 m at a step, with a developed flow of 1 m/s before it.

Reference: benchmark, Erturk 2008.

Inputs: height of the step 1000 mm, Reynolds number 200.

| Size (mm) | Elements | Nodes | length of the eddy (mm) |
|---|---|---|---|
| 125 | 2752 | 0 | 4914.5 (1.356 %) |
| 62.5* | 11008 | 0 | 4950 (0.641 %) |
| **Reference** | | | 4982 |
| **Accepted** | | | 2 % |
| **Order** | | | - |
| **Result** | | | passed |

## Friction on a flat plate

A plate of 1.2 m along a stream of 1 m/s; the friction at two places.

Reference: closed form, Blasius.

Inputs: Reynolds number 10000.

| Size (mm) | Elements | Nodes | friction number at 0.5 m | friction number at 0.9 m |
|---|---|---|---|---|
| 42.5 | 3960 | 0 | 0.0095013 (1.182 %) | 0.0070294 (0.432 %) |
| 21.25* | 15840 | 0 | 0.0093749 (0.164 %) | 0.0069727 (0.379 %) |
| **Reference** | | | 0.0093904 | 0.0069992 |
| **Accepted** | | | 3 % | 3 % |
| **Order** | | | - | - |
| **Result** | | | passed | passed |

## Rod across a steady stream

A rod of 0.1 m in a channel of 0.41 m, 0.2 m above its floor, with a developed flow of 0.2 m/s.

Reference: benchmark, Schäfer and Turek, 2D-1.

Inputs: diameter 100 mm, Reynolds number 20.

| Size (mm) | Elements | Nodes | drag number | pressure front to back (Pa) |
|---|---|---|---|---|
| 10.25 | 1221 | 0 | 5.5478 (0.568 %) | 0.11772 (0.167 %) |
| 5.125* | 4284 | 0 | 5.5716 (0.142 %) | 0.11635 (0.997 %) |
| 2.5625 | 16117 | 0 | 5.5698 (0.175 %) | 0.11751 (0.01 %) |
| **Reference** | | | 5.5795 | 0.11752 |
| **Accepted** | | | 2 % | 3 % |
| **Order** | | | -0.5 | 10.5 |
| **Result** | | | passed | passed |

## Eddies behind a rod

The rod of the steady case in a flow of 1 m/s, followed in time until the eddies come and go evenly.

Reference: benchmark, Schäfer and Turek, 2D-2.

Inputs: diameter 100 mm, Reynolds number 100, step in time 0.005 s.

| Size (mm) | Elements | Nodes | largest drag number | shedding number |
|---|---|---|---|---|
| 5.125* | 4284 | 0 | 3.1727 (1.775 %) | 0.29658 (1.14 %) |
| 2.5625 | 16117 | 0 | 3.1934 (1.133 %) | 0.30074 (0.247 %) |
| **Reference** | | | 3.23 | 0.3 |
| **Accepted** | | | 3 % | 3 % |
| **Order** | | | - | - |
| **Result** | | | passed | passed |

## Turbulent flow in a smooth pipe

A slice of an endless smooth pipe of 1 m bore.

Reference: closed form, Colebrook and White.

Inputs: bore 1000 mm, sand grains 0 mm, Reynolds number 100000.

| Size (mm) | Elements | Nodes | friction number |
|---|---|---|---|
| 62.5* | 211 | 0 | 0.017875 (0.637 %) |
| 31.25 | 821 | 0 | 0.017563 (2.37 %) |
| **Reference** | | | 0.01799 |
| **Accepted** | | | 6 % |
| **Order** | | | - |
| **Result** | | | passed |

## Turbulent flow in a rough pipe

A slice of an endless pipe of 1 m bore whose wall is rough like sand grains of 1 mm.

Reference: closed form, Colebrook and White.

Inputs: bore 1000 mm, sand grains 1 mm, Reynolds number 1000000.

| Size (mm) | Elements | Nodes | friction number |
|---|---|---|---|
| 62.5* | 211 | 0 | 0.019763 (0.904 %) |
| 31.25 | 821 | 0 | 0.019406 (2.694 %) |
| **Reference** | | | 0.019943 |
| **Accepted** | | | 6 % |
| **Order** | | | - |
| **Result** | | | passed |

## Channel with warm walls

A channel 1 m high and 10 m long with a developed flow of 1 m/s; the heat numbers near its end, with walls of 1 °C and with 1 W/m² from each wall.

Reference: closed form, Shah and London.

Inputs: Reynolds number 100.

| Size (mm) | Elements | Nodes | heat number, walls of one temperature | heat number, even flow of heat |
|---|---|---|---|---|
| 100 | 600 | 0 | 7.5175 (0.308 %) | 8.2521 (0.204 %) |
| 50* | 2400 | 0 | 7.5361 (0.061 %) | 8.2399 (0.056 %) |
| **Reference** | | | 7.5407 | 8.2353 |
| **Accepted** | | | 1 % | 1 % |
| **Order** | | | 3.5 | 2.8 |
| **Result** | | | passed | passed |

## Air rising at a warm wall

A square room with one warm and one cold upright wall, floor and ceiling insulated.

Reference: benchmark, de Vahl Davis 1983.

Inputs: Rayleigh number 100000, Prandtl number 0.71.

| Size (mm) | Elements | Nodes | mean heat number |
|---|---|---|---|
| 50 | 400 | 0 | 4.6548 (2.937 %) |
| 25* | 1600 | 0 | 4.5367 (0.325 %) |
| 12.5 | 6400 | 0 | 4.5231 (0.024 %) |
| **Reference** | | | 4.522 |
| **Accepted** | | | 2 % |
| **Order** | | | 5.7 |
| **Result** | | | passed |

## Plate cooled by a flow

A plate with heat made evenly inside, under a channel with a cold upper wall; temperatures of its two faces.

Reference: closed form, conduction through two layers.

Inputs: thickness of the plate 300 mm, height of the channel 700 mm, conductivity of the plate 0.1 W/(m K), conductivity of the fluid 0.02 W/(m K).

| Size (mm) | Elements | Nodes | upper face (°C) | lower face (°C) |
|---|---|---|---|---|
| 125* | 18 | 0 | 10.5 (1e-5 %) | 10.97 (0.178 %) |
| 62.5 | 32 | 0 | 10.5 (2e-5 %) | 10.955 (0.045 %) |
| **Reference** | | | 10.5 | 10.95 |
| **Accepted** | | | 1 % | 1 % |
| **Order** | | | -1.6 | 7.2 |
| **Result** | | | passed | passed |

## Flow warmed through a plate

A channel between an insulated wall and a plate that is warm outside, mean speed 1 m/s; far behind the inlet: the heat number, the temperature of the wall, and how fast the fluid warms.

Reference: closed form, Graetz's problem behind a resistance.

Inputs: thickness of the plate 300 mm, height of the channel 700 mm, conductivity of the plate 0.04 W/(m K), conductivity of the fluid 0.02 W/(m K).

| Size (mm) | Elements | Nodes | heat number | wall over fluid | approach (1/m) |
|---|---|---|---|---|---|
| 125 | 864 | 0 | 5.026 (0.297 %) | 0.35005 (0.183 %) | 0.065663 (1.701 %) |
| 62.5* | 3072 | 0 | 5.0388 (0.044 %) | 0.35063 (0.018 %) | 0.066454 (0.516 %) |
| **Reference** | | | 5.041 | 0.35069 | 0.066799 |
| **Accepted** | | | 2 % | 2 % | 2 % |
| **Order** | | | 4.5 | 5.5 | 2.8 |
| **Result** | | | passed | passed | passed |

## Open problems

Their reference values are ready; the program cannot solve them yet.

| Problem | Physics | Quantity | Reference | Source | Needs |
|---|---|---|---|---|---|
| Thick elliptic plate under pressure | Static | stress yy at point D | -5.38 MPa | NAFEMS LE10 | a support on an edge |
