# Design note: a small turbojet as an example of a chain of analyses

OpenKangal is not a program for jets. Its tools are general: each of them must
serve other machines as well (pumps, fans, turbochargers, burners, pipes,
flywheels), and no command, study or text names an engine unless it only makes
sense there. The turbojet is an example that needs many of them at once, so it
shows whether results pass from one study to the next. It is built as a template
of a graph out of general blocks ([design-loop.md](design-loop.md)).

The table names the questions a designer of such an engine has to answer, the
general tool that answers them, and what that tool leaves out.

| Question | Answered by | Not covered |
|---|---|---|
| Thrust, fuel, speed, main dimensions | Stages (any machines on one shaft), cycle | |
| Shape of the wheels | [Bladed Wheel](bladed-wheel.md), [volute](volute.md); liner and casing are drawn with the ordinary tools | |
| Behaviour away from the design point: maps, running line, start, slowing down | [Flow Network](network.md): components over time, with maps of the machines | |
| Leaks at seals, cooling air, pressure in cavities, axial thrust on the bearing | the same network: seals, holes, turning discs | |
| Flow in one blade passage that turns, compressible and turbulent; stages one behind the other | [Blade Passage](blade-passage.md) | between rows only means: no wakes |
| Intake, diffuser, nozzle | flow, gas under pressure | |
| Flame temperature, burning, blow-out, exit temperature pattern | [Flame study, burning in the flow](burning.md) | soot, drops, nitric oxides in a flow |
| Metal temperature of liner, guide vanes, wheel; film cooling | flow with heat in the bodies, Steady Heat study, Blowing Wall | single jets of a blowing wall |
| Stress in the wheels by spin, heat and gas | Static and Load Combination study | |
| Burst speed, yielding of the bore, overspeed | Nonlinear Static; [Burst Speed](burst.md), for anything that turns | |
| Creep of the turbine: life and growth into the gap | creep in the Nonlinear Static study; [Creep Life](creep-life.md), for any hot part | |
| Life by starts and stops: heat and spin cycles | Fatigue by strain, histories; Creep Life study counts cycles and creep over a run | |
| Blade vibration, what excites it | [Wheel Vibration](bladed-wheel-case.md), [Wheel Response](wheel-response.md) | |
| Critical speeds, unbalance, stability | Rotor Dynamics and Unbalance Response studies | |
| Stiffness, load and life of the bearings, preload, heat they make | [bearing cases](bearings.md) that feed the Rotor Dynamics study | |
| Gap at the tips from cold to hot, in time | [Running Gap](running-gap.md) | |
| Fit of wheel on shaft, tie bolt, casing joints | contact, shrink fit, bolts | |
| Buckling of liner and casing, their vibration | Thin Part, Buckling, Natural Frequencies study | |
| Does the casing hold a lost blade | [Containment](impact-cases.md): a piece breaks off, shield, bearings; the unbalance goes on to the Unbalance Response study; a ring by hand for the first thickness | |
| Growth of a crack in a wheel | Crack Growth | |
| Noise | sound cases, [noise of fans and jets](flow-noise.md) | blade rows acting on each other, jets faster than sound, noise of a flame |

The chain from the cycle to the life of the wheels runs as one graph
([design-loop.md](design-loop.md)): each study hands its result to the next, and a
changed dimension runs through all of them.

Values of a calculator are estimates by the method named beside them. None of
this replaces a test run of an engine behind a shield.
