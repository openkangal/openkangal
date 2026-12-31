# Noise of flows

`kangal_sound::flowing` estimates how loud a fan, a free jet and a straight pipe with air are. These
are rules of thumb: no flow is computed and no shape is read. Each rule says how far it may be off
and where it is stretched, and the study shows both.

| Source | Asks for | Gives | May be off by |
|---|---|---|---|
| Fan | kind, flow, pressure, diameter, blades, speed, efficiency | octaves 63 Hz to 8 kHz, the tone of the blades | 4 dB (usually named for the method, not stated in the source of the tables) |
| Free jet | nozzle, velocity, temperature | octaves | 5 dB (our judgement) |
| Pipe | section, velocity | octaves, inside the pipe | how far two rules are apart, 5 dB at least |

The Flow Noise study is a described kind on `Basis::Own` without a mesh. It gives the sound power
and the level at a distance (over half a ball on a hard floor, else a whole one), in a pipe that of
plane waves. The Judged Sound study makes it audible.

## Fans

`Lw = Kw + 10 lg Q + 20 lg P + C` in each octave, `Q` in cubic feet a minute, `P` in inches of
water; `Kw` by kind and size, `C` by how far the fan runs from its best point. In the octave of the
passing blades a surcharge is added, which is given here as a tone. Tips faster than 0.8 of the
speed of sound and an uneven inflow are outside the rule.

## Free jets

Lighthill: the part `1e-4 M⁵` of the power of the jet becomes noise; the factor is an
order of magnitude for cold jets below the speed of sound. Per Hz the spectrum goes as
`x²/(x + b)⁴`, our own form with the known slopes at both ends (2 up, 2 down) and the peak of its
thirds at `f D / U = 0.2`; its integral is closed. Faster than the sound in it a jet is refused:
shock noise and screech follow other laws.

## Pipes

VDI 2081: `Lw = 7 + 50 lg v + 10 lg S`, spread over the octaves by `-2 - 26 lg(1.14 + 0.02 f/v)`.
This second formula is from memory and is **not checked** against the guideline; the
weighted level it leads to meets the guideline's own `-25 + 70 lg v + 10 lg S` within 3.5 dB from
8 to 30 m/s, which is a test. A second rule (Woods) gives the uncertainty.

## Not computed

Bends, branches and valves: no source that may be read was found. Rotating instabilities, tones of
blade rows on each other, jets faster than sound, the noise of a flame.
Nothing here has been compared with a measurement.

## Sources

* UFC 3-450-01, Noise and Vibration Control, US Department of Defense: the levels of fans, in the form of
  the ASHRAE handbooks.
* M. J. Lighthill, Proc. R. Soc. London A 222 (1954) 1; M. Kandula and B. Vu, NASA 2003, on scaling
  the spectra of jets.
* VDI 2081 part 1; Woods Practical Guide to Fan Engineering.
