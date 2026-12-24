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
| `lap` | `lap.rs`, `lap/*.rs` | same, see [PORTED-curves.md](PORTED-curves.md) |
| `drag` | none yet | what it waited for is here now |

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

Models use these through `bloodcad`: `Assembly`, `Seat`, `Mate` and `Mated`. [docs/mechanisms.md](docs/mechanisms.md) shows them.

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
- **Undercut and thin rims.** The kernel makes them as Blood does. `bloodcad` refuses a gear that is undercut, unless the model allows
  it, and a rim below 0.8 mm

New for models in `bloodcad`: `Gear` (`external`, `ring`, `mate`, `ring_around`, `mesh`, `rack`), `GearOptions`, `BevelOptions`,
`WormOptions`, `PlanetaryOptions`, `PlanetarySetOptions` and `StepDriveOptions`.

## Motion

| Blood | Rust (`kernel/src`) | State |
| --- | --- | --- |
| `motion` | `motion.rs`, `motion/moves.rs`, `motion/error.rs` | same, and pairs that may touch are proven too |
| `motion_path` | `motion/path.rs` | same |
| `motion_search` | `motion/search.rs`, `motion/leg.rs`, `motion/pair.rs` | same. Parts that turn around one axis are first compared by their rings around it (`motion/ring.rs`), which keeps every answer |
| `motion_play` | `motion/play.rs`, `motion/skin.rs` | changed, see below |
| `motion_drop` | `motion/drop.rs` | same |
| `motion_rest` | `motion/rest.rs` | changed, see below |
| `motion_looks`, `Motion.positions` | | left out. They give places to look at, and the proof needs none |
| `kit/movement`, `kit/play` | | left out. A model calls `Motion::check` itself, and a design has no list of movements yet |

### Changed on purpose

- **Nothing slips through between two looks.** Blood compares parts that touch at a number of places on their way, about 0.2 mm apart
  and at most 1,000 of them, and never looks between those. So a thin part passed through a thin wall, in `play_of` and in `at_rest`
  as in every `with_touching`. Here the surface of what lies 0.01 mm deep in each part is made (`motion/skin.rs`), and the search for a
  first contact proves over the whole way that the two surfaces stay apart. Two parts share a ball of 0.02 mm just when these
  surfaces meet
- **`check` proves parts that may touch.** Blood leaves such a pair out and asks the model to look at it. Here `deep` is a limit that is
  proven, and `Motion::sinks` answers for two parts
- **A part at rest that runs into something from the side is a collision.** Blood lifts it over, however high the thing is, or says that
  nothing is proven. A climb is only told where the shape of the parts lifts it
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
| sleds | 187 | 75 | a rib is in the way, and Blood let the sled rest behind it |
| | | 38 | a rib is in the way, and Blood said that nothing is proven |

Places can differ among the same results. Where parts meet along a whole edge, any place of it is right, and the search tree of the
core finds another one first.

`stress mechanisms` judges the results of this engine. The boxes of the first four have exact answers from their sides alone, with parts
of 0.02 to 1 mm on ways of up to 1,000 mm. Knobs are round parts in snug holes between thin posts, judged by `bloodcad-check`:

| Family | Judged | Refused | Wrong here | Wrong of 1,000 before the cure |
|---|---|---|---|---|
| rails | 40000 | 0 | 0 | 14 |
| arms | 16000 | 711 start in each other | 0 | 52 |
| swings | 16000 | 0 | 0 | 0 |
| sleds | 16000 | 5701, a rib in the way or, about once in 1,000, not proven | 0 | 209 |
| knobs | 553 | 101 that the judge itself gave up | 0 | |

### Limits

- Something thinner than 0.02 mm counts as contact for parts that may touch and for parts on their way in `play_of`. Something up to a
  tenth thinner than the limit can count already
- A `deep` that is allowed also hides whatever is thinner than it
- A path is compared with its function at three places of each piece, so a jump that comes back between them stays unseen
- A search that takes too many steps answers `Unproven` with the place that it got to

New for models in `bloodcad`: `Motion` (`with_moving`, `with_still`, `with_path`, `with_assembly`, `with_touching`, `with_joined`, `check`,
`closest`, `collisions`, `check_rest`), `Follow::around`, `Pushed`, `Solid::play_along`, `Solid::play_around`, `motion` of `GearDrive`, `StepDrive` and
`PlanetaryGears`, and `PlanetarySet::check`.
