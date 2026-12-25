<img src="icon.svg" width="80" alt="FerusCAD icon">

# FerusCAD

FerusCAD is a parametric CAD tool for 3D printing, built for AI agents. It includes a Rust geometry engine, a typed Rust SDK, and the `.fcad` modeling language. A model declares its parameters and fit rules, and `feruscad` checks that every part is closed, sits on the bed, clears its neighbors, and passes printability checks before writing 3MF or STL files for a slicer.

FerusCAD is early and not ready for release yet. It still has known faults and missing pieces, names may change, and nothing made with it has been printed yet.

## A part in `.fcad`

This wall bracket has a rounded inside corner, two countersunk screw holes, and a chamfer ([examples/bracket.fcad](examples/bracket.fcad)):

```fcad
input width: Length = 30mm in 15mm..=100mm
input screw: Length = 4.5mm in 3mm..=6mm

let reach = 40mm
let height = 50mm
let thick = 5mm
let corner = 6mm
let bevel = 1mm

fn build() -> Result<Design> {
    let bracket = side_view()?.extrude(width)?
    let bracket = for up in [22mm, 40mm] with bracket = bracket {
        bracket.drill(
            at: (thick, up, width / 2),
            way: -X,
            radius: screw / 2,
            head: .Countersink(radius: screw, angle: 90deg),
        )?
    }
    let bracket = bracket.chamfer(edges().at((reach, thick, width / 2)), size: bevel)?
    design(parts: [part("bracket", bracket)?])
}

fn side_view() -> Result<Loop> {
    path(from: (0mm, 0mm))?
        .line(to: (reach, 0mm))?
        .line(to: (reach, thick))?
        .line(to: (thick + corner, thick))?
        .tangent_arc(to: (thick, thick + corner))?
        .line(to: (thick, height))?
        .line(to: (0mm, height))?
        .close()
}
```

## Build

Build the CLI with stable Rust, or see [docs/install.md](docs/install.md) for install notes:

```sh
cargo build --release -p feruscad-cli
target/release/feruscad check examples/starter.fcad width=80mm
target/release/feruscad export examples/starter.fcad --out out/starter
```

The compiler takes up to 6 GB for the crate `lang`. With little memory, add `-j 2`.

`check` builds the parts and reports sizes, volumes, clearances, and printability warnings. `export` writes 3MF and STL files for a slicer, a JSON report, and six-view inspection PNGs (`pictures/overview.png`). Existing `.bcad` models work alongside `.fcad`.

## For AI agents

- Start with [docs/agents.md](docs/agents.md) or install the skill in [skills/feruscad/SKILL.md](skills/feruscad/SKILL.md)
- Read [docs/quick.md](docs/quick.md) once to write most parts, and copy common patterns from [docs/recipes.md](docs/recipes.md)
- Look up calls and errors from the CLI with `feruscad calls <word>` and `feruscad explain <code>`
- Check [docs/limits.md](docs/limits.md) for what automated checks catch and what still needs a human look

## Examples and editor support

- [examples/](examples/README.md) has 15 runnable `.fcad` models, including a parametric box, hex bolt, crank-slider assembly, and lithophane vase
- [models/ladder/](models/ladder/) has 47 more `.fcad` models, including brackets and gearboxes
- [editors/](editors/README.md) has `.fcad` syntax highlighting for Zed (Tree-sitter), TextMate/Shiki editors, and GitHub

## What it does

2D drawings and sketches include lines, arcs, ellipses, Beziers, smooth curves, 2D Booleans, offsets, rounded corners, and constraint sketches. 3D modeling handles extrude with twist and taper, revolve, loft, sweep along paths or helices, NURBS and freeform surfaces, patches, shells, offsets, drafts, rounds, and chamfers. Surface detail and text cover raised, engraved, and inlaid TTF/OTF text, curved-face wrapping, knurled grips, procedural textures, and nozzle legibility checks.

Mechanisms and joints include spur, helical, herringbone, ring, rack, bevel, and worm gears, planetary sets, hinges, snap fits, dovetails, latches, screw lids, bayonets, and motion clearance checks. Field and lattice tools handle signed-distance blends, gyroid and strut lattices, wall infill, and grid-based offsets and mesh repair.

## Print

Print checks and inspection test bed contact, first-layer stability, overhangs, thin walls, narrow gaps, split bodies, and clearances, and render six-view annotated PNGs. FerusCAD exports checked 3MF, STL, OBJ, and STEP files and imports STL, OBJ, 3MF, GLB, DXF, and SVG.

## Documentation

| To | Read |
| --- | --- |
| Install FerusCAD and make a first part | [docs/start.md](docs/start.md) |
| Make most parts after one page | [docs/quick.md](docs/quick.md) |
| Copy a short program for a lid, a hinge, a sign, or a gear | [docs/recipes.md](docs/recipes.md) |
| Look up the whole language | [docs/language.md](docs/language.md) |
| Look up a command, its options, its JSON, or its exit codes | [docs/command.md](docs/command.md) |
| Know what a printer can do, and what no check tells you | [docs/limits.md](docs/limits.md) |
| Write a model in Rust | `cargo doc --open -p feruscad`, and the models in [crates/models](crates/models/) |
| Judge a finished file | [crates/check/README.md](crates/check/README.md) |
| Compare the files of two engines | [crates/compare/README.md](crates/compare/README.md) |
| Change the engine, or make a release | [DESIGN.md](DESIGN.md) |

## Repository layout

| Path | Contents |
| --- | --- |
| [crates/](crates/) | Rust geometry kernel, typed `feruscad` SDK, `.fcad` language, CLI, and judge. [DESIGN.md](DESIGN.md) says what each crate holds |
| [docs/](docs/) | Guides for the CLI, the language, and the SDK |
| [models/](models/) | The models that the tests build, with the [ladder](models/ladder/) |
| [proofs/](proofs/README.md) | Proofs about the code, the geometry, the language, and how files are written |
| [reference/](reference/) | Kept results of the older engine, which [feruscad-compare](crates/compare/README.md) reads |
| [release/](release/) | Scripts that pack, try, and draft a release |
| [examples/](examples/README.md) | Runnable `.fcad` example models |
| [editors/](editors/README.md) | Tree-sitter grammar, Zed extension, and TextMate grammar for `.fcad` |
| [skills/feruscad/SKILL.md](skills/feruscad/SKILL.md) | Agent skill for designing 3D-printed parts with FerusCAD |
| [fonts/inter/](fonts/inter/) | Subset Inter font used by text examples and tests |

## Tests

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The same checks run on GitHub, see [rust.yml](.github/workflows/rust.yml). Tests of one crate run with `-p`, such as `cargo test -p feruscad-kernel`. The crate `stress` also judges random parts: `cargo run --release -p feruscad-stress -- skins all 1 1000`.

## History

FerusCAD began as a set of packages in the Blood language. They are frozen on the [legacy-blood](https://github.com/praveenperera/feruscad/tree/legacy-blood) branch, and [reference/](reference/) keeps the results that this engine is still compared with.

## License

[Apache-2.0](LICENSE)
