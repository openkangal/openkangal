# Design note: chokes and transformers

Choke or Transformer (Part Design, Sketch-Based) finds the smallest ferrite core that does what is asked and stays cool enough, and draws it
with its coils. Engine: `crates/kangal-machine/src/wound_core/`; command: `kangal-cmd-part/src/commands/core_layout.rs`. The laws of wire and
core are those of the Alternating Field study ([electro.md](electro.md)); the study then checks the drawing.

## The core

Two halves with three legs. The middle leg `b x d` stands in two windows `h x w`; outer legs and yokes are `b/2`, so the flux density is the same
all around. Section `Ae = b d`, window `Wa = h w`, mean turn `lt = 2 (b + d) + π w`, way `le = 2 (h + w) + π b / 2`. The row has 14 sizes with
`h = 2.2 b`, `w = 0.8 b`, `d = b`: proportions of ours. Tables of standards are not copied; a bought core is typed by its sizes.

## Choke

1. Core number `Ae² Wa / lt ≥ ρ L² Îp² I² / (B² Pcu Ku)`, `Pcu` half of the heat the skin gives off at the warmth allowed.
2. Turns `L Îp / (B Ae)`, rounded up.
3. Gap by halving: `N² / L = le / (μ0 μ Ae) + 1 / Pg`, `Pg = μ0 g F(b) F(d)`, `F(x) = x/g + (2/π)(1 + ln(π l / 2g))`, `l` the leg on one side of the gap. `F` is
   exact far from the ends for a field in the plane; the product of both directions is a rule. A gap over a tenth of the window is refused.
4. The steady current meets `R`, the ripple `R` times its factor at the frequency; its waves above the first are left out.

## Transformer

Square voltage, no steady part. Copper `Kc / B²` and core `Kf B^β` are least together at `B = (2 Kc / (β Kf))^(1/(β + 2))`, at most the highest flux density.
Each coil gets half of the window, the first next to the leg. The current is a square with edges of 2 % of the period; all its waves count.
Leakage `μ0 N² lt / h (gap between coils + (both thicknesses) / 3)`. The current that magnetises the core is not in the heat.

## Wire, core loss and warmth

* Wire: the fewest round strands whose resistance to the frequency is at most 1.3 times the steady one, not below 0.05 mm. The field rises
  evenly through a coil. What the gap does to turns near it is not in it.
* Core: three numbers, for a sine. A flux density along straight lines loses `4^α / ((2π)^(α-1) ∫ |cos|^α)` of that (K. Venkatachalam and others, 2002).
* Warmth: `P = A (5.67e-14 · 0.95 (T⁴ - Ta⁴) + 2.17e-6 ΔT^1.25)`, W and mm², still air at the level of the sea (W. T. McLyman, JPL TM 33-767, 1976). Copper
  follows its temperature until both agree to 0.1 K; the core loss does not.

## Sources and tests

Core number: R. W. Erickson, D. Maksimovic, Fundamentals of Power Electronics. Loss of a MnZn ferrite: Core Loss Datasheet of the National Energy
Technology Laboratory, 2018, sine at room temperature. `wound_core/tests.rs`: gap with bulge, warmth, best swing and the shape of a triangle
against numbers worked out apart; `session_core_layout_tests.rs`: the drawing.

## Open

A drawn choke against the Alternating Field study; more than two coils; rings, pots and other shapes; a table of bought cores; powder whose
permeability falls with the steady field; losses with a steady field.
