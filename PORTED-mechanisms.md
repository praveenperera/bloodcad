# Mechanisms in Rust

What became of each file of the Blood engine (`cad/`) in this area. "Same" means that both engines gave the same bits for the
same seeds: `stress digest mechanisms FAMILY 1 1000` prints one line for each seed, which changes with any bit of any place, gap or
refusal.

## Assemblies and mates

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `placement` | `placement.rs` | same |
| `assembly` | `assembly.rs`, `assembly/print.rs` | same |
| `assembly_check` | `assembly/clearance.rs` | same |
| `mates` | `mates.rs` | same |
| `mates_geometry` | `mates/geometry.rs` | same |
| `mates_linear` | `mates/system.rs` | same |
| `mates_solve` | `mates/rule.rs`, `mates/system.rs` | same |
| `mates_together` | `mates/together.rs` | same, but see "a count below zero" |
| `fit` (`interference`, `Solid.group`) | `interference.rs` | changed, see "doubt has an answer of its own" |
| `lap` | `lap.rs`, `lap/*.rs` | done with the sweeps, see [PORTED-curves.md](PORTED-curves.md) |
| `drag` | | done with the edits of features, see [PORTED-topology.md](PORTED-topology.md) |

| Family | Seeds | Same | Different | Judged by itself: wrong | refused |
| --- | --- | --- | --- | --- | --- |
| chains | 1,000 | 1,000 | 0 | 0 | 18 |
| loops | 1,000 | 1,000 | 0 | 0 | 214 |
| linkages | 1,000 | 1,000 | 0 | 0 | 0 |
| torn | 1,000 | 999 | 1 | 0 | 543, as they should be |
| trees | 1,000 | 999 | 1 | 0 | 0 |
| axes | 1,000 | 1,000 | 0 | 0 | 0 |

`stress mechanisms all 1 1000` judges them. Each seed starts from places that are known, takes mates from them that hold there,
moves the parts away and solves. A result counts as wrong when a mate does not hold in it, checked by what the mate means and
not by the misses of the solver. The seed of `torn` that differs is the crash below. The one of `trees` has two pairs of
triangles that are equally far apart, and the two engines take different ones, which changes the last bit of the gap.

18 chains and 144 loops are refused with `Conflict` though a place exists, in both engines alike. The search starts from where the parts
are and can end in a dip that is no solution. The refusal says that no place was found, and not that there is none.

Models use these through `feruscad`: `Assembly`, `Seat`, `Mate` and `Mated`. [docs/mechanisms.md](docs/mechanisms.md) shows them.

### Changed on purpose

- **A count below zero.** The freedom of a part is six minus the mates that hold it. Where mates that contradict each other take more
  than that, Blood stops with an integer overflow (`torn`, seed 334). Rust counts no freedom, and the mates are then refused as a conflict
- **Doubt has an answer of its own.** `Solid::interference` answers `Unknown` where the surfaces come so close that neither a gap nor
  a shared volume can be told. Blood fails with `OnSurface`, so one such pair ends the comparison of all parts
- **Mates and rules are types.** A mate between a plane and an axis cannot be written for a pair that is known when the
  program is built. For seats that are found while it runs, `MatePair::new` refuses it

## Gears and the step drive

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `gear` | `gear.rs`, `gear/pair.rs`, `gear/error.rs` | same, and pairs that collide are refused, see below |
| `gear_root` | `gear/foot.rs` | same |
| `gear_profile` | `gear/outline.rs` | same |
| `gear_solid` | `gear/solid.rs` | same. A bore or a wall that does not fit names the size that does |
| `gear_wall` | `gear/wall.rs` | same |
| `gear_ring` | `gear/ring_fit.rs` | same, but looks at 512 instead of 256 places of a corner |
| `gear_drive` | `gear/drive.rs` | same |
| `gear_rack` | `gear/rack.rs` | same |
| `gear_bevel` | `gear/bevel.rs`, `gear/bevel/side.rs` | same |
| `gear_worm` | `gear/worm.rs`, `gear/worm/screw.rs` | same |
| `gear_planetary` | `gear/planetary.rs`, `gear/planetary/layout.rs` | changed, see below |
| `gear_in_place` | `gear/planetary/in_place.rs` | changed, see below |
| `geneva` | `geneva.rs`, `geneva/play.rs` | same |

Seeds 1 to 1,000 of each family of `stress digest mechanisms`, in both engines. Before the changes below all 8,000 gave the same
bits. With them:

| Family | Same | Different numbers | Refused here only | Refused by both, part of the same |
|---|---|---|---|---|
| gears | 1000 | 0 | 0 | 109 |
| meshes | 902 | 74 | 24 | 177 |
| racks | 1000 | 0 | 0 | 2 |
| bevels | 1000 | 0 | 0 | 180 |
| worms | 1000 | 0 | 0 | 230 |
| trains | 858 | 93 | 49 | 241 |
| sets | 731 | 269 | 0 | 401 |
| steps | 1000 | 0 | 0 | 335 |

`stress mechanisms` judges the results of this engine: flanks against the involute, and pairs over a turn against cuts that know
nothing of `gear/room.rs`. None is wrong:

| Family | Judged | Refused | Wrong |
|---|---|---|---|
| meshes | 4000 | 757 | 0 |
| trains | 200 | 65 | 0 |
| sets | 200 | 74 | 0 |
| steps | 200 | 66 | 0 |
| racks, bevels, worms | 160 each | | 0 |

Racks, bevels, worms and step drives are only judged at a number of places on their way.

### Changed on purpose

- **Gears that run into each other are refused.** Blood gives a place for any two gears. Their flanks fit, but the tips can run into
  the feet of the other gear, or into the tips of a ring with a few more teeth. `gear/room.rs` follows the corners of the teeth over
  a whole turn. `mesh_gears` refuses such a pair with the height of the teeth or the number of ring teeth that works, and tells in
  `gap` how close the others come
- **A ring that presses on its planets is refused.** Blood makes such a train and only warns that the shift of the ring is uneven.
  Here the refusal names the shift that fits. A ring with too much shift only has more play, and still gets the warning
- **A set that prints in place keeps its gap at the corners too.** Blood takes the play of the flanks for the gap of the set. In about
  one of 40 sets a corner came closer than that. The set now gets more play or deeper spaces until all of it keeps the gap
- **Undercut and thin rims.** The kernel makes them as Blood does. `feruscad` refuses a gear that is undercut, unless the model allows
  it, and a rim below 0.8 mm

New for models in `feruscad`: `Gear` (`external`, `ring`, `mate`, `ring_around`, `mesh`, `rack`), `GearOptions`, `BevelOptions`,
`WormOptions`, `PlanetaryOptions`, `PlanetarySetOptions` and `StepDriveOptions`.

## Motion

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `motion` | `motion.rs`, `motion/moves.rs`, `motion/error.rs` | same, and pairs that may touch are proven too |
| `motion_path` | `motion/path.rs` | same |
| `motion_search` | `motion/search.rs`, `motion/leg.rs`, `motion/pair.rs` | same. Parts that turn around one axis are first compared by their rings around it (`motion/ring.rs`), which keeps every answer |
| `motion_play` | `motion/play.rs`, `motion/skin.rs` | changed, see below |
| `motion_drop` | `motion/drop.rs`, `motion/support.rs` | changed, see "held up all the way" |
| `motion_rest` | `motion/rest.rs` | changed, see below |
| `motion_looks`, `Motion.positions` | | left out. They give places to look at, and the proof needs none |
| `kit/movement` | `feruscad/src/motion/rule.rs` | changed: a `Motion` gives requirements to a design with `keeps_clear`, `stays_down` and `skips_rest`. `bends` is `with_bent`. What touches is proven and not looked at, so there is no step of looks to tell |
| `kit/play` | `feruscad/src/motion/play.rs` | same: `PartPlay` and `Reach`. The bodies of one part cannot go apart yet |
| `kit/latch` | `feruscad/src/joints/latch.rs` | same: `SnapLatch::in_part` |

### Changed on purpose

- **Nothing slips through between two looks.** Blood compares parts that touch at a number of places on their way, about 0.2 mm apart
  and at most 1,000 of them, and never looks between those. So a thin part passed through a thin wall, in `play_of` and in `at_rest`
  as in every `with_touching`. Here the surface of what lies 0.01 mm deep in each part is made (`motion/skin.rs`), and the search for a
  first contact proves over the whole way that the two surfaces stay apart. Two parts share a ball of 0.02 mm just when these
  surfaces meet
- **Touching does not hang on the last digits.** Blood drops two parts as clear once anything more than 0 is proven between them, and only then
  compares their gap with the 0.0001 mm that count as touching. So a block that slides onto a floor met it at once when it stood at 0.3, and
  47 mm later or never when it stood at 0.1 + 0.2. Now a pair is only clear when it is farther apart than that, for the first contact, for
  all contacts and for every gap that is asked for
- **`check` proves parts that may touch.** Blood leaves such a pair out and asks the model to look at it. Here `deep` is a limit that is
  proven, and `Motion::sinks` answers for two parts
- **A part at rest that runs into something from the side is a collision.** Blood lifts it over, however high the thing is, or says that
  nothing is proven. A climb is only told where the shape of the parts lifts it
- **Parts that may touch are compared wherever they are.** Two such parts that stood still or moved alike were left out, and so was
  one part wholly inside another one, and two bars that cross with no corner in each other. All of these are answered from what lies
  deep in both now
- **A gap is a hard limit.** `check` could take a gap for enough that was up to a tenth too small. Only 0.000001 mm are left for rounding
  now. The accuracy only says how well a gap that is too small gets told
- **Held up all the way.** Blood looks at places on the way to see what a loose part lies on, so a part could cross a hole that no look had
  under it, or climb a rib between two looks. `motion/support.rs` proves for the whole range that something is under each loose part, and
  `motion/rest.rs` that nothing lifts one by more than `most` above the deepest place that it had. That limit is exact, where a chain
  of loose parts could climb by twice as much before. Where the climb is too near to it, the kernel returns `CloseClimb`
  (`FaultCode::Undecided` / `Verdict::NotClear` in the SDK)
- **A press fit counts at rest too.** What `with_touching` allows two parts is also how deep they may be in each other before one lifts
  the other. So a rib that is thinner than this depth lifts nobody
- **Mates that hold only out of reach are refused.** Two planes that are nearly parallel can meet more than 1 km away, where rounding is
  as large as what the mates ask for. That is `TooFar` with the name of the part
- **Teeth that are thicker than their spaces.** Pairs, bevel gears, worms and racks with less than no backlash made parts that overlap, and
  are refused with the backlash
- **Joined parts move alike all the way.** Blood compares their places at a few shares of the range. Two parts that turned against each
  other a whole number of times between these looks passed as joined, and were never compared. A bound from their speeds covers what
  lies between two looks now
- **Every corner of a hollow counts.** A corner where no single edge turns much, such as the tip of a dent from a drill, left a hole in
  the surface that `motion/skin.rs` makes, and a pin went through the ground there. All ways into the material around a corner are taken
  together now
- **A drive moves over a range that you tell.** `motion` of gears, step drives and planets covered one tooth or one step. That is all for
  the teeth and nothing for a part beside them: a rack ran past its end into a block, and the answer was that all is free. It takes the
  range now, planets also whether the carrier or the ring stands still, and `check(gap)` is the proof for the teeth alone
- **The gap of a ring counts its round corners.** Where the tip of the gear passes beside a flank of the ring, the round corner behind
  the end of the flank can be nearer. The told gap was up to 0.006 mm too large for teeth of 1 mm module
- **The begin of a stop.** Blood tells it from two balls in what both parts share. Where the part first rubs along something else, that
  guess was up to 0.14 mm early. It is now checked against how far the part has gone straight into the stop

What that changes in seeds 1 to 300 of `stress digest mechanisms`. Before the cure the travels, gaps and heights of all of them had the
same bits, except for two gaps of swings that differ by less than the accuracy that was asked for:

| Family | Same | Changed | Why |
|---|---|---|---|
| rails | 293 | 4 | a thin wall stops the part earlier, by up to 257 mm |
| | | 3 | the begin of the stop is 0.02 mm more exact |
| arms | 270 | 28 | a thin post stops the arm, which 14 times came free before |
| | | 2 | the begin of the stop is 0.05 degrees more exact |
| swings | 298 | 2 | another gap within the accuracy |
| sleds | 197 | 52 | a rib is in the way, and Blood let the sled rest behind it |
| | | 38 | a rib is in the way, and Blood said that nothing is proven |
| | | 13 | the same height, told at another place of the same rib or floor |

Places can differ among the same results. Where parts meet along a whole edge, any place of it is right, and the search tree of the
core finds another one first.

`stress mechanisms` judges the results of this engine. The boxes of the first four have exact answers from their sides alone, with parts
of 0.02 to 1 mm on ways of up to 1,000 mm. Knobs are round parts in snug holes between thin posts, judged by `feruscad-check`:

| Family | Judged | Refused | Wrong here | Wrong of 1,000 before the cure |
|---|---|---|---|---|
| rails | 40000 | 0 | 0 | 14 |
| arms | 16000 | 711 start in each other | 0 | 52 |
| swings | 16000 | 0 | 0 | 0 |
| sleds | 16000 | 5701, a rib in the way or, about once in 1,000, not proven | 0 | 209 |
| knobs | 553 | 101 that the judge itself gave up | 0 | |

The next ones were each made for a fault that this engine had carried over, so the first column of numbers is the engine before its cure:

| Family | What it moves | Wrong before | Wrong of 300 now |
|---|---|---|---|
| stills | two boxes that stand still or move alike, in every way in which boxes can be in each other | 103 of 300 | 0 |
| gaps | a box that passes others with about the gap that is asked for | 6 of 300 | 0 |
| stacks | loose parts on each other, over ribs and holes | 19 of 300 | 0 |
| hubs | a loose wheel on a turning pin with a flat | 3 of 1,000 | 0 |
| dents | a pin that goes down into the tip of a dent | 122 of 1,000 | 0 |
| joins | two joined parts that move alike, or only at round places | 50 of 1,000 | 0 |

### Limits

- Something thinner than 0.02 mm counts as contact for parts that may touch and for parts on their way in `play_of`. Something up to a
  tenth thinner than the limit can count already
- A `deep` that is allowed also hides whatever is thinner than it
- A path is compared with its function at 4,000 even steps of the range and at three places of each piece. A bump that is shorter than
  1/1000 of the range may stay unseen. The reference looks only at the three places and misses bumps of 1/100 of the range
- A search that takes too many steps answers `Unproven` with the place that it got to

New for models in `feruscad`: `Motion` (`with_part`, `with_moving`, `with_still`, `with_path`, `with_assembly`, `with_touching`, `with_joined`,
`check`, `closest`, `collisions`, `check_rest`, `keeps_clear` and `stays_down` for a design), `Follow::around`, `Pushed`,
`Solid::play_along`, `Solid::play_around`, `motion(from, to)` and `check(gap)` of `GearDrive`, `StepDrive` and `PlanetaryGears`,
`GearDrive::turn_for`, `PlanetaryBase`, and `PlanetarySet::check`.

## Joints

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `joint` | `joint.rs`, `joint/check.rs`, `joint/fault.rs`, `joint/size.rs`, `joint/shape.rs` | same, and springs are proven to have room, see below |
| `joint_hinge` | `joint/hinge.rs`, `joint/flat_hinge.rs` | same |
| `joint_hinge_pin` | `joint/pin.rs` | same |
| `joint_box_hinge` | `joint/box_hinge.rs` | same |
| `joint_snap` | `joint/snap.rs`, `joint/bend.rs`, `joint/spring.rs` | same, and `Joint::bend` tells how far it bends in mm |
| `joint_tongue` | `joint/tongue.rs` | same |
| `joint_slide` | `joint/slide.rs` | same |
| `joint_ball` | `joint/ball.rs`, `joint/swing.rs` | same shapes, and every lean and every turn is proven, see below |
| `joint_bayonet` | `joint/bayonet.rs` | same |
| `joint_latch` | `joint/latch.rs`, `joint/latch/arm.rs`, `joint/latch/seat.rs` | same, with a finer sweep of the arm, see below |
| `joint_latch_change` | `joint/latch/change.rs` | same |
| `joint_pocket` | `joint/pocket.rs`, `joint/pocket/insert.rs`, `joint/pocket/nut.rs`, `joint/pocket/bearing.rs` | same |
| `joint_lid` (`screw_lid`) | `joint/lid.rs` | same method, with two cures, see below |

Seeds 1 to 200 of nine kinds of joints gave the same bits in both engines, 1,800 of 1,800: every solid, place, way, hold, number and refusal. `check`
said the same about seeds 1 to 40 of each kind, 360 of 360, before the changes below. So did seeds 1 to 100 of lids that screw on.

### Changed on purpose

- **A spring has to find room.** Blood proves the way in with both halves at their most bent, and never asks whether a hook can get there. A
  web beside a beam, a stop between its rest and its bend, or a collar around the fingers of a socket passed the check. Only the arm of a latch was
  looked at, and not in the joint of the latch alone. `joint/spring.rs` now moves each spring from rest to its bend and proves that your
  own parts on both halves stay clear, by 0.2 mm at rest on its own half, where a printer would join them, and by 0.02 mm on the way.
  `ArmBlocked` is now `SpringBlocked`
- **A ball joint goes to every side.** Blood swings the stem around x and calls that the whole way. So a post beside x passed, where the
  stem runs into it, and so did a head that only touches after a turn of the stem. `joint/swing.rs` proves every lean to every side with
  every turn around the stem at once: how near two places get depends only on how far they are from the middle of the ball and on their
  angles to the stem, so no lean is left out and none is only looked at. `travel` is none for this joint, and `swing` tells how far it
  leans
- **The sweep of a latch.** The lid has to pass the arm at every place between rest and pulled. The steps between these places left out some
  of the arc of the tab, up to 0.02 mm for a short arm of 1.6 mm, and now 0.005 mm. No verdict in seeds 1 to 300 changed
- **Faults say where.** Those that come from two parts near each other carry the gap and the place
- **A way in comes from outside.** Blood starts it just where the bare halves are apart. With your own parts on them that can be inside of a
  closed room, and the check passed. `joint/outside.rs` starts the way behind everything on the first half, and that of a pin behind both
  halves. The joints without your own parts start where they did
- **A lid that screws on keeps all of its gap.** What the Booleans round off took up to 0.00001 mm of it, and the check of Blood then refuses the
  lid that it has just made. That was so for 4 of 16 random sizes. The gap is made 0.00004 mm wider now
- **No ledges in a lid.** The cones that open the thread ended flat on its core, with corners up to 0.01 mm out of it. In 24 of 300 random sizes that
  left 0.006 to 0.124 mm² that nothing holds up. They end inside of the core now
- **Angles and counts.** A slope or a turn outside its limits was reported in mm, and a wrong number of knuckles, fingers or lugs without the
  numbers that work

What the room of springs changes in the verdicts of seeds 1 to 300, for joints with a random part or cut of your own. No joint without one
changed, and no shape did:

| Kind | Changed | From | To | Why |
|---|---|---|---|---|
| hooks | 15 | ok | blocked | the part joins the beam or is in the way of its hook |
| hooks | 7 | too tight | blocked | the same, found before the gap |
| latches | 22 | ok | blocked | the part joins the arm in the joint of the latch alone |
| balls | 3 | ok | blocked | the part joins fingers |
| slides | 0 | | | nothing springs there |

`stress mechanisms` judges the results of this engine. The first run looks at shapes: clean files on the bed, no roof without support, gaps, places
and the way in by drawings of its own. The second one (`checked-hinges` and so on) judges what `check` says with `feruscad-check`, which proves
whole ways and shares no code with the engine: ways in, travel, holds and refusals. For lids that screw on, `feruscad-check` proves the whole
way in with half of the clearance and measures the full clearance at 101 places along that way; between those places, only the engine's own
proof covers the full clearance.

### Limits

- Strength is not promised. The strain is that of a straight beam or a thin ring, and the forces of a latch follow from it
- The way in is proven with a spring at its most bent. That it finds the room to bend is proven apart from that, with the other half at the
  start of the way and in place
- The prongs of a pin are proven to fit through their hole while they are pressed together, and not on the way there
- `check` says nothing about parts that tilt

New for models in `feruscad`: `JointPair` (`join_first`, `join_second`, `cut_first`, `cut_second`, `with_latch`, `check`, `motion`, `assembly`, `place`,
`way_in`, `travel`, `swing`, `holds`, `bend`, `forced`, `extra`), made by `HingeOptions`, `BoxHingeOptions`, `FlatHingeOptions`, `SnapFitOptions`, `SnapRingOptions`,
`SnapTongueOptions`, `SnapLatchOptions`, `DovetailOptions`, `BoltLatchOptions`, `BallJointOptions`, `BayonetOptions` and `ScrewLidOptions`, and `Pocket` by `InsertOptions`,
`NutOptions` and `BearingOptions`. New faults: `CannotAssemble` and `SpringBlocked`. [docs/joints.md](docs/joints.md) shows them.
