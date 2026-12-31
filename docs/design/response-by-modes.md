# Response by modes

Harmonic loads, loads in time, response spectra and random vibration.
Crate `crates/kangal-response`: no meshes, no dependencies. Door:
`crates/kangal-analysis/src/structure/response.rs`.

## Weights and patterns

`Modes` (frequencies, damping) and `Excitation`s (force on each mode, curve)
give **weights**. Any linear quantity at a node is the sum of its **patterns**
times the weights: the value in every mode (modal mass 1), the **rest** of each
excitation and what each **carries** along. Nothing is kept at nodes; a result
at the nodes is made when it is looked at.

| Function | Gives |
|---|---|
| `harmonic(modes, excitations, frequencies, stopped)` | complex weights by frequency; `curve` of one value, `peaks` of a curve |
| `transient(modes, excitations, span, start, stopped)` | weights by time; `history` of one value, `patterns::envelope` over all nodes |
| `spectrum(modes, shaken, case, patterns, (form, quantity))` | the largest values |
| `random(modes, excitations, stopped)` | how the weights go together; `rms`, `crossings`, `density` |
| `Coverage::of(modes, excitation, whole, highest)` | are there enough modes |

* **Rest** (static correction): `K⁻¹ F - sum(shape f / w²)`. It follows the load
  without delay. With it only the modes up to about 1.5 times the highest
  frequency of the load are needed, whatever they take of the load.
* **Damping**: one ratio for all, more per mode, Rayleigh, structural (loss
  factor). In time and by a spectrum the structural one counts as half of it as
  a ratio.
* **Harmonic**: more points around every resonance, 0.25 to 8 half widths of
  the peak away on both sides. A mode without damping driven at its own
  frequency is refused.
* **In time**: exact for loads that change evenly between the points of their
  table, so the step only says how often the motion is written down. The
  proposed step has 20 points on the shortest period.
* **Response spectrum**: SRSS, CQC (usual), ten percent, sum; missing mass with
  the acceleration of the ground; directions by SRSS or with a part. The von
  Mises stress is combined as a whole, not from combined parts, which would
  lose their signs.
* **Random**: one integration over the frequency for all nodes; the grid grows
  away from each resonance, four Gauss points in a piece. The mean square of
  the von Mises stress after Segalman, Reese, Field and Fulcher (Sandia, 1998).

## Cases

`kangal_analysis::structure::shaken::respond` takes the basis of a structure
(`modal_basis_on`), the losses, a case and places to follow, and gives curves
and fields. Loads and motions of the restraints are shakes of the basis; a case
uses any of them with a curve each. A field is a `StaticResult`, so the window
draws it as any other.

| Case | Curve at a place | Field |
|---|---|---|
| harmonic | amplitude and phase over the frequency, peaks with their width | at the largest peak of the first place: the moment furthest away, and the largest equivalent stress over a turn |
| in time | displacement | at the largest displacement of the first place, and the largest equivalent stress over the time |
| spectrum | the largest value | the largest values, without signs |
| random | spectral density and root of the mean square | roots of the mean square, and how often each node passes zero |

Damping by material (`Damping::by_material`): each mode gets the ratios of the
bodies in the parts in which its strain energy lies in them. The studies take it with
"Damping of the materials" (`Shaking::by_material`, `engines/response/damped.rs`); a
material without its own takes the typed ratio, dampers add to it. The rule for the sum
of a shock is `Shaking::sum`. A plastic without a damping but with a relaxation loses by its
shares (`G2 / 2 G1` at the frequency). By modes it counts as stiff as at once; by the full
equations each body has its own `G1 + i G2` at each frequency, over that at once, for the change
of volume as well. The stresses are then still those of the stiffness at once, so rather too
high, and the study says so. The static part of the motions that are not taken is in all
four kinds of study: `rest` of a load, the ground less the taken mass of a base.

## By the full equations

Natural motions are those without damping. Dampers that take much, or rubber beside
metal, tie them to each other, and a response by modes with one ratio each is wrong
then. How much is said by `damper_work` (`structure/damper.rs`): with `C_ij` what the
dampers do between the motions `i` and `j`, they are tied when
`|C_ij| (w_i + w_j) / 2 > 0.1 (|w_i² - w_j²| + w_i C_ii + w_j C_jj)`. The notes name
the pair.

`structure/full.rs` solves `(K (1 + 2 i z) - w² M + i w C) x = F` instead:

* **Loss**: of each group of bodies with one material and of the joints apart, `z`
  the share of the critical damping, at each frequency its own. It is that of the
  material, so at a natural frequency both ways agree for light damping. What the
  stress adds to the stiffness loses nothing.
* **Dampers**: `c d dᵀ` beside the sparse matrix, `d` how far the ends move apart
  (`Model::joint_pulls`), since a damper ties all nodes of its faces to each other.
* **All frequencies**: from a few full solutions (`Quadratic::small`); how much of the
  force is left between them is measured with the full equations and is at most 1e-6.
  The answer is patterns times weights again, so the values at the nodes are made as
  those of the modes.
* **Motions with damping**: `x exp(l t)`, listed with their frequency and their share
  of the critical damping when the losses do not change with the frequency. They
  place the frequencies of the sweep around the resonances.

Not there: one support that moves alone, loads at random, shocks and motions over time
(these go on by modes), a loss of its own for each joint. Equations without symmetry,
where a motion can grow, are those of the Squeal study.

### Squeal

`kangal_fe::loaded::Squeal` has the equations about a state in which faces slide steadily. A
pressed node with the area `w`, the spring `e`, the row `g` of the overlap and the row `d` of the
sliding adds

* `w e g gT` to the stiffness, and `w f e d gT`: the friction `f` goes with the push. That one has
  no symmetry, and so two motions can run together and part into one that grows and one that dies;
* `w p f' d dT` to the damping, where the friction changes with the speed by `f'`: it feeds when the
  friction falls;
* `w p f / v` across the sliding, where the friction turns with the way.

A node that is pressed and does not slide holds along the faces as well. The motions come from
the same solver as the damped ones. One that grows says that steady sliding is not possible, not
how loud it is or whether it is heard; growth below 1e-6 of the motion is rounding. The inertia of
turning is left out, so it is for low speeds. Even damping lifts the limit, damping in one of
the two motions alone may lower it, so dampers have to stand where they are.

**The study** (`structure/squeal.rs`, `forms/squeal/`) has bodies pressed on one that turns under
them, whose mesh stands still.

* *Steady sliding*: faces between what turns and what stands give way along each other, and the
  friction acts on both as forces `f p w` against the sliding (`loaded::Drag`). The pressure sets
  the friction and that moves the pressure, so it goes round until the pressure changes by less than
  2e-3 of the largest. Where it does not settle in 40 rounds the faces jam, which is refused. All
  other connections keep what they do. Displacements are small and metals do not yield.
* *Over the friction*: every value has its own state and its own motions; the way between the last
  quiet and the first that squeals is halved as often as asked. Quiet again further up is said.
* *Known answer* (`kangal-analysis/tests/structure/squeal.rs`): a block on a spring `k` is drawn along
  by `f N / k`, swings with `sqrt(k / m)` and grows with `N f' / 2 m`.

Not in it: the stiffening by the stress, the inertia of the turning, bodies that slide straight on, the
size at which a motion stops growing, wear and heat.

## Quality

* `Coverage`: the part of the work at rest (load) or of the mass (base) taken
  by the modes, the reach over the highest frequency, and a `Verdict`.
* `Harmonic::power_balance`: what the load gives against what the damping takes.
* `TimeSpan::missed`: how much of a peak can fall between two times.

Hand formulas (`hand`, each with its source): `one_mass`, `magnification`,
`miles`, `cantilever`, `euler_column`, `plate_in_compression`, `taut_beam`,
`simple_rotor`, `unbalance`.

## Verified

`crates/kangal-response/tests/response/`: one mass under harmonic, sudden, short
and random loads against closed forms (1e-5 or better); white noise 1e-5; half
power width 0.4 %; five modes of an even chain by hand (SRSS 66.07, CQC 66.51, sum 98.41
kips) 5e-6; Table I of Wilson, Der Kiureghian and Bayo (1981) to its printed digits. The
combination by CQC agrees with the integral of white noise to 5e-6.

Supports: one mass between two springs on two supports, apart, together and in a wave
(1e-4), by a random shaking and by the largest values; the parts of two motions of two
masses. These were worked out apart from the code. Stiff motions: three motions by hand.

## Free structures

A structure that nothing holds has six motions as a whole (`kangal-fe/src/loaded/
free.rs`): modes with 0 Hz, first in the list and not counted among those asked
for. For the factor a small part `s` of the mass is added to the stiffness, which
moves every square of a natural frequency by `s` and no shape. The rest of a load
is that of the load less the inertia of the motion as a whole, so it strains and
does not move. They are not damped: there is nothing to be damped against. Only
loads shake such a structure; a start at rest under loads, and a spectrum, are
refused.

## Supports that move by themselves

`Shake::Supports`: the displacement at rest `r` that goes with the motion by 1 of
these supports takes the place of the motion as a whole: the modes are pushed by
`-M r`, and `r` is carried along. It strains the structure, so everything is seen
from outside (`ModalBasis::strains`). All supports, each by itself with the same
course, add up to the whole base.

## Random loads that know of each other

`random_linked`: between every two loads the cross density is `link` times the
root of the product of their densities, in phase. That is a part of its own for
each and one they share, so nothing negative can come out for 0 to 1.

`random_alike` takes any `Likeness`. That of a wave along the ground is
`y_kl = exp(-(a w d / v_s)²) exp(-i w d_L / v_a)`, with the distance `d` of two supports,
`d_L` along the wave, the speed `v_a` it is seen to run at and the loss `a / v_s` (K. Konakli and
A. Der Kiureghian, 15th World Conference on Earthquake Engineering, 2012). At each
frequency `y` falls into columns `c c*` (Cholesky, without the columns of a pivot
below 1e-10); each is a shaking by itself in which every excitation has its part, so
the sums are those of single shakings. A likeness no shaking can have is refused.

## A shock of supports that go their own ways

`spectrum_unlike` (A. Der Kiureghian and A. Neuenhofer, UCB/EERC-91/08, 1991): each
support strains the structure by its way at rest, of the size `U` (the largest way of the
ground, typed), and shakes its modes, whose sizes the spectrum says. How much these come
at one time is that of a random shaking with the same likeness, even from 0.5 to 33 Hz or
to the end of the spectrum. What the modes do not take goes with the ground and is added by
squares. Rules on how modes add up do not count: the likeness decides. With all supports as one
the ways strain nothing and the CQC is left. `Unlike::Worst`: what each support does by itself,
added by size.

## Stiff motions in a shock

A motion much stiffer than the shaking is fast goes with the ground, and all such parts
come at one time with their signs (R. Morante and Y. Wang, BNL-NUREG-66410). `Stiff` says how
much of each does: `ByFrequency` (Gupta) grows from 0 at `f1`, the largest acceleration over the
largest velocity of the spectrum, to 1 at `(f1 + 2 f_z) / 3`, `f_z` being where the curve stays
within 1 % of its end; `ByGround` (Lindley and Yow) is the ground's acceleration over that of
the motion, above the peak. The rest, `sqrt(1 - q²)`, adds up by the rule; the parts in
step and the modes not taken form one sum. A spectrum that does not rise 5 % above its end says
nothing of the ground: nothing is in step then. A new case takes `ByFrequency`; a file without
the setting means by chance, as before.

## Which motion brings how much

`shares_of_swing` and `shares_of_random`: the parts of the square of a motion at one
place. They add up to 1; one below 0 holds against the others.
