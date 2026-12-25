# Comparing two exports

`feruscad-compare` reads finished files with the readers and the judge of `crates/check`, so no engine is asked about its
own results. It has three commands:

- `exports FIRST SECOND` compares two folders of the same model, such as one from each engine, or two single `.stl`, `.3mf`
  or `.step` files
- `frozen SET FOLDER` compares a folder of many cases with the kept results of the reference, without running Blood
- `make` runs the Blood programs again, and compares the kept results with them or writes new ones

## Two exports

```sh
cargo run --release -p feruscad-compare -- exports FIRST SECOND \
  --surface 0.01 --precision 0.001 --bounds 0.001 --center 0.01 --volume 0.05 --area 0.1 \
  --pose 0.001 --settings same --faces any --bytes any
```

There are no usual limits. Each one has to be given, or `any` to measure without a verdict. The last line names what was
not judged. `--json` prints every finding with both values, the difference, the limit and the verdict.

| Finding | Judged by |
| --- | --- |
| the same parts and bodies by name, also in a single 3MF file, every file can be read, both surfaces sound | always |
| as many solids, hollows and tunnels | always |
| largest distance between the surfaces, each way, with its place | `--surface`, found to `--precision` where it is above that |
| box, middle of the volume, volume, area | `--bounds`, `--center`, `--volume`, `--area` |
| 3MF: where a part lies on its plate. Its shape is compared after that move | `--pose` |
| 3MF: names, filaments, supports, plates, the kind of each body, materials, all marks of OrcaSlicer | `--settings` |
| 3MF: painted areas by filament | `--area` |
| STEP: products, places in assemblies, solids, faces by kind of surface, colors, unit | `--faces` |
| bytes, and which files there are | `--bytes` |

The exit status is 0 when all that was judged holds, 1 when something does not or could not be decided, 2 when nothing
was compared, and 3 when nothing is wrong but a case is built that the reference refuses (see below).

A distance between surfaces is told as two numbers: a place was measured that is so far away, and no place is farther than
the second number. That one is proven for the whole surface and not only for samples, so a dent between the corners cannot
hide. When the limit lies between the two, the finding is undecided until `--precision` is finer. Below the limit nobody
looks closer, so the second number can then be as large as the limit.

A line of facts that the reference keeps and that `feruscad-check facts` cannot tell, such as a long movement of parts that
scrape along each other, is undecided too.

An area that the first file has none of cannot differ by a share of it. Then only the two areas are told, and the finding
fails under any limit.

What it cannot see:

- The faces of a STEP file are counted by their kind. Their geometry is not compared, only the box around their corners
- Whether parts of one folder overlap each other is a question for `feruscad-check parts`
- Pictures and reports are compared by their bytes only

## The kept results of the reference

`rust/reference` has five sets, each with the commit of the reference, the compiler, and for every case what made it, its
measures or why it is refused, and the checksum of every file. `verify/cases` and `docs/ladder.md` are in the code of the reference,
on the branch `legacy-blood`:

| Set | Cases |
| --- | --- |
| `cases` | the cases of `verify/cases`, which use one operation each. Many give numbers and words and no file |
| `ladder` | the parts of `docs/ladder.md`, levels 1 to 7, with the lists of facts that there are |
| `kits` | the models that make a kit, with each of their sizes at both ends of its range, one beyond it, and with its other choices |
| `examples` | the examples that write one file |
| `everyday` | right and wrong answers to the public everyday requests, with the facts that `verify/everyday/check.ts` found wrong |

```sh
cargo run --release -p feruscad-compare -- frozen rust/reference/ladder.json out/ladder \
  --surface 0.02 --precision 0.001 --bounds 0.01 --center 0.01 --volume 0.1 --area 0.5 \
  --pose 0.001 --settings same --faces any --bytes any --angle 0.001 --reasons any
```

`out/ladder` has a folder for each case with the files of that case under the names that the reference gave them.
`--case worm-box` judges one, and `--case solids/` all that begin like this. A case without files, or with measures of its
own, says so in `outcome.json` in its folder:

```json
{ "refused": "the wall is thinner than two lines" }
```

```json
{ "built": [{ "name": "weight", "is": { "volume": 1200.5 } }] }
```

A case that the reference builds has to be built. `--reasons same` compares the words of refusals too.

A refusal of the reference is no proof that a part cannot be made. It refuses some that it should build, such as rounds of
2 mm on both edges at the foot of a round post that is cut off beside its axis. So a case that only the other engine builds
is `UNPROVEN`: it is counted apart from those that agree and those that differ, and without a difference the exit status is
3. The judge still looks at its bodies, and one that is not sound fails. Whether it is the right part needs another proof,
such as a volume by hand or a third program

What it cannot see:

- Without the files of the reference, a surface is measured at up to 32 corners and 32 middles of triangles of each body,
  spread as far apart as they can be, and only from the reference to the other one. What was added elsewhere shows only in the
  counts, the volume, its middle, the area and the box. The last line then says that the way back was not judged. `--files`
  takes the folder with the files that `make` wrote, and compares all over and both ways
- Boxes and places are kept with the digits of 32-bit numbers, which is up to 0.00006 mm at 1000 mm
- The answers of `everyday` were made with another kernel than Blood's. Two of them, `coin-holder-sealed` and
  `pipe-adapter-elbow`, have edges that do not join two triangles, and so no folder agrees with them
- One line of the facts of `worm-box` does not hold for the reference: behind the closed bearing seat it leaves 0.5 mm of
  room where the request wants material. Such lines are kept as missed, and are not asked of others
- `channel/turn=90` and `channel/radius=200` of `kits` have pins at places that a tie of rounding decides. An engine whose
  sines differ in the last digit puts them 0.3 and 0.1 mm elsewhere, and that is as right. The two results stay as the
  reference made them, and are no reason for a wider limit: such a difference has to be looked at and explained
- STEP files of the kits, and the example that only prints numbers, are in no set

## Making them again

The files take some hundred MB and are not in the repository. It needs Blood, Node.js 24 or newer, and a checkout of the
commit that the sets name, in which `npm ci` has run in `verify/`:

```sh
cd CHECKOUT && . scripts/env.sh
feruscad-compare make --blood . --files FILES --frozen REPOSITORY/rust/reference
```

This makes every file again and says which cases are not what they were. `--set ladder` does it for one set, and `--write`
puts new results in place of the old ones.
