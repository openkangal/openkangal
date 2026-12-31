# Design note: light as a wave

Three studies of numbers alone, no body in them: Thin Layers, Light Guide, Grating Orders. The waves are in
`kangal-optics/src/layers` and `src/grooves`, what the studies ask in `kangal-model/src/analysis/forms/light`
(`thin.rs`, `guide.rs`, `grating.rs`), how they are answered in `kangal-cmd-analysis/src/forms/light/waves`.

The time factor is exp(-iωt): what swallows light has the index `n + ik` with `k > 0`. Studies of radio waves use the
other sign. `S = n sin θ` is the same in all layers, `c_j = sqrt(1 - S²/n_j²)` with the root whose `n c` has an
imaginary part of 0 or more. A layer admits `e = n c` when the field lies across the plane of the light (s) and
`e = n / c` when it lies in it (p).

## A stack

`layers::meet` goes from the body up. With `Y` what is admitted below a layer and `X = exp(i 2π n c d / λ)`:

    g = (e - Y) / (e + Y)
    Y' = e (1 - g X²) / (1 + g X²)
    field below / field above = X (1 + g) / (1 + g X²)

and at the top `r = (e0 - Y) / (e0 + Y)`. It is the same as the product of the matrices of F. Abelès, but only numbers
that fall are in it, so thick metal does not overflow. The power through each face is `Re(Y) |E|² / e0`; what a layer
keeps is the difference of two. `r` for p is that of the field along the face; the field across the ray has the other
sign.

`Plate`: two faces, each with thin layers, and light that has lost step between them. Parts of light are added:
`T = T1 T2 a / (1 - R1' R2 a²)`, `R = R1 + T1 T1' R2 a² / (1 - R1' R2 a²)`, `a = exp(-4π k d / (λ cos))`. The faces are
taken without the loss of the plate, so a loss above 1e-3 is refused.

## Waves that are carried

Flat layers: with both sides dying out (`e` imaginary there) the matrix of the layers `M` has to fulfil
`Im(e0 M11 + e0 es M12 + M21 + es M22) = 0`. Between the larger index of the sides and the largest inside, 4000 steps
are looked through and each change of sign is halved. Where the value nears zero without a change, two waves may lie
side by side: it is looked at closely (`roots.rs`). The first two waves give the way after which light has gone over
between two like layers, `λ / (2 (N1 - N2))`.

Round fibre: the equations of T. Nieddu and others (2015) multiplied out, so that they have no poles; `u` from 0.02 V
on, since rounding shows false zeros below. HE and EH waves take turns as `u` rises. J and K are integrals by equal
steps, which for these functions converge faster than any power. LP waves (weak step) give the light in the core, the
width (K. Petermann's second rule) and how much of a laser beam or of another fibre is taken in; above a step of 0.02
the study calls them rough. Above V = 60 it refuses.

Rod whose index falls outwards: `r' = T, T' = ½ grad n²`, by the rule of Runge and Kutta in 240 steps for a swing near
the axis. The end is known beforehand: the part of `T` along the axis stays.

## Grooves

`grooves::Grating`: light square to the grooves, a field summed over the orders `-Q..Q`, grooves cut into layers. In
each layer the waves that keep their shape are eigenvectors: for s of `[n²] - K²`, for p of
`[1/n²]⁻¹ (1 - K [n²]⁻¹ K)`; which brackets are inverted matters (L. Li 1996). From the lowest layer up, again only
what falls is used. `dense.rs` has the eigenvalues of full complex matrices (Householder, then shifted turns).

`Q` starts at `3 + 2 n D / λ` and doubles until no share changes by more than 0.001, 48 at most. The change that is
left is a number of the result: metals settle slowly, and a sum of all shares of 1 does not show that `Q` is enough.
An order that runs exactly along the face has no limit; the period is moved by a millionth there.

## Known answers

Closed forms: a bare plate, `u tan u = w` of a layer, an even layer of grooves against the stack, grooves far finer
than the wave against a layer with the mean of `n²` (s) or of `1/n²` (p), a ray in a rod. From a separate calculation in
another language: three layers on glass at three colours with their phases, a metal film, the waves of three guides and
two fibres, bars at 4 to 16 orders; the bars were also computed by elements in the wave studies (0.576242 and
0.295112 for the first order).

## Not there

Indices that change over the diagram, crystals with two indices, light that comes askew to the grooves, waves that
leak from bent fibres, layers that shine, strips that end at their sides, long devices.
