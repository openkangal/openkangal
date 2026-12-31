# How a sound is felt

`kangal_sound::heard` judges a pressure over time: any curve, measured or computed. It knows nothing
of studies; the Judged Sound study gives it a table or a sound made from another study. Pressures
are in Pa, times in s.

## The study

A described kind ([../patterns/study-kinds.md](../patterns/study-kinds.md)) from solutions alone.
Its sound comes from

* a table over the time, held in `Study::curve`: typed, pasted, or read from a file with a pair in
  each line. At most 100 000 pairs, as they stand in the document. Between the points it is
  straight; it is judged at even steps as short as its shortest, but at 48 000 a second at most.
  The mean is taken away;
* a recording, held in `Study::recording`;
* a Room Sound or Sent Sound study: one curve of its chart of levels;
* a Flow Noise study.

The numbers can be watched by sensors. Results kept in the document are thinned to 400 points a
line, each the highest of its piece.

## Levels

The A and C weightings of IEC 61672-1, and B of older meters, are taken at every line of the Fourier transform of the
whole, so they are exact also near half the rate. Levels passed in 10, 50 and 90 % of the time leave
out the first 0.6 s, in which a meter still rises. "Fast" is the mean square with a lag of 125 ms.

## Bands

Thirds of an octave from 25 Hz to 12.5 kHz with the slopes of a Butterworth filter of the third
order, made in the spectrum. Without the negative frequencies the transform back is the wave with
its envelope; its square needs only the smoothing of `2/(3f)`, three times over. A level comes
every 2 ms. The levels over the time in octaves are sums of these.

## Spectrum

The mean of pieces of about 0.7 s that overlap by half, under Hann's window; it serves the tones.

## Loudness

E. Zwicker's method for steady sounds, as published by Zwicker, Fastl and others in 1991 and in
ISO 532-1:2017, from levels in thirds. The tables are those of the publication (`tables.rs`).
The published example, the noise of a machine with 83.3 sone, is a unit test, as is 1 sone for a
tone of 1 kHz at 40 dB. No band may be louder than 120 dB.

## Over time

Each critical band fills at once and empties slowly, the slower the longer it was full: two
vessels, with 5, 15 and 75 ms. The whole is felt with a lag of two parts, 3.5 and 70 ms. This is
the model of the method for sounds that vary (E. Zwicker 1977, ISO 532-1), written anew; the test
signals of the standard, which come as sound files, have not been run through it. What people say
of the whole is the loudness passed in 5 % of the time.

## Sharpness

`0.11 ∫ N' g(z) z dz / N` of DIN 45692. The mean counts each moment by its loudness.

## Roughness

The model of P. Daniel and R. Weber: pieces of 0.2 s every 0.1 s; each line of the spectrum that is
heard excites the places of the ear, half a Bark apart, falling off to both sides; the excitation of
a place is the wave of all its lines, whose size swings with the beats. How far it swings, weighted
by how fast, times how much the places beside it swing with it, squared and summed, is the
roughness. The tables are in `ear_tables.rs`. Beats of a place are read in the spectrum, which
needs no way back into time. A tone of 1 kHz at 60 dB with 70 full beats a second gives 1.006 asper;
nothing is tuned to 1 by hand. The table of tones from 125 Hz to 8 kHz in `roughness_tests.rs` was
worked out by a second program; what listeners say of tones other than 1 kHz was not at hand as
numbers. The results are the mean and what is passed in 10 % of the time.

## Fluctuation

Fastl and Zwicker: it grows with the depth the specific loudness swings by, over `f/4 + 4/f`. The
beats are the strongest line of the whole loudness over the time; the depth lies between the values
passed in 1 and 99 % of the time, and counts by the root of the part of all changes that line has.
It is scaled by its reference sound (1 kHz, 60 dB, full depth, 4 beats a second), judged once. It
serves to compare sounds. The hearing model of ECMA-418-2 is not computed.

## Annoyance

`N5 (1 + sqrt(wS² + wF²))` of Zwicker and Fastl, from the loudness passed in 5 % of the time, the
sharpness above 1.75 acum, and roughness with fluctuation.

## Recordings

The WAV file stays in the study as it came (`Study::recording`, 48 MB at most); piece and band are
settings, so nothing of it is ever changed. A full value stands for a typed pressure, or for what a
calibrator in the recording says: its level over the middle 80 % in the octave about 1 kHz, steady
within 0.2 dB. Without either the study refuses. The name of a file written by `Sound File` says
its pressure and fills the row. A piece comes and goes in 5 ms; a band is made in the spectrum and
turns no phases. More than three values in a row at the highest a file can hold are told: the
recorder was overloaded.

## Orders

Marks of the shaft come from a channel of pulses (rising through half of their swing, armed below
30 % of it) or from a table of the speed. Between them the angle is a parabola through three marks.
The sound is read at even steps of the angle, 64 a turn at least and four times the highest order,
by a curve of the third order through four values, after what is too fast for the steps was taken
out and after the values were doubled until there are five for each period. Pieces of 32 turns, half
over each other, under Hann's window: orders 1/32 apart. When the time between two marks changes by
more than 30 % from one to the next the course is broken there, and told.

## Power

Of microphones with equal shares of a surface S: mean energy, less the noise of the silent room (at
most 1.26 dB; then the power is told as "at most"), less `10 lg(1 + 4 S/A)` for walls that swallow
like an open window of A m², plus `10 lg S`. In dB(A), with 400 kg/(m² s) for the air.

## Dose

Hours at a level against those allowed, which halve for each 3 dB (or 4, 5, 6) above a level for 8
hours.

## Tones

Tone to noise and prominence ratio of ECMA-74, annex D, with their limits. The noise beside a tone
is read from the critical band without the lines of its tones. A tone below the threshold of
hearing in quiet (Terhardt) is left out.

## Sounds from results

A curve of levels has no time in it. It is played as one tone through all its frequencies, the
same time for each octave, or as a steady tone; the size is that of the study. A flow noise is
made with random phases and Rayleigh's sizes in its bands, the same one each time, with its tones.
Beginning and end are soft (20 ms).

## Files

`Sound File` writes WAV, one channel, 16 bits, as loud as the file can hold. The name says which
pressure a full value stands for. Read are plain WAV files of 8 to 32 bits and of 32 and 64 bits
with a point, with one or many channels, also with the longer head and with pieces of others in
between; packed ones and those for more than 4 GB are refused by name.

## Not computed

Two ears and the shape of the head; the hearing model of ECMA-418-2; a picture of the spectrum over
the time and the difference of two recordings (the levels in octaves over the time and the tables of
two studies side by side serve for now); microphones with uneven shares; power in bands; loudness by
ISO 532-2 and -3; how well speech is understood.

## Sources

* P. Daniel and R. Weber, Acustica 83 (1997) 113: roughness.
* NIOSH 98-126 (1998): dose. ISO 3744: the idea of power from microphones; its places are not in here.
* K. R. Fyfe and E. D. S. Munck, Mech. Syst. Signal Process. 11 (1997) 187: orders.
* E. Zwicker, H. Fastl, U. Widmann, K. Kurakata, S. Kuwano, S. Namba, J. Acoust. Soc. Jpn. (E) 12
  (1991) 39; ISO 532-1:2017; E. Zwicker, J. Acoust. Soc. Am. 62 (1977) 675.
* H. Fastl and E. Zwicker, Psychoacoustics, 3rd edition, Springer 2007, chapters 8 to 11.
* DIN 45692:2009, sharpness. ECMA-74, 17th edition 2019, annex D, tones.
* E. Terhardt, Hear. Res. 1 (1979) 155: the threshold in quiet.
* J. W. Cooley and J. W. Tukey, Math. Comput. 19 (1965) 297.
