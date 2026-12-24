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
| `lap`, `drag` | none yet | wait for plates, offsets and strips of rounds from the branch with shells |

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
