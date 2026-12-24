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
| `gear_drive` | `gear/drive.rs` | same. `check` and `motion` come with motion |
| `gear_rack` | `gear/rack.rs` | same |
| `gear_bevel` | `gear/bevel.rs`, `gear/bevel/side.rs` | same |
| `gear_worm` | `gear/worm.rs`, `gear/worm/screw.rs` | same |
| `gear_planetary` | `gear/planetary.rs`, `gear/planetary/layout.rs` | changed, see below |
| `gear_in_place` | `gear/planetary/in_place.rs` | changed, see below |
| `geneva` | `geneva.rs`, `geneva/play.rs` | same. `check` and `motion` come with motion |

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
