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

## Install

There is no release yet, so for now [build it](#build). From the first release on, each of these installs the command `feruscad`:

```sh
# Linux and macOS
curl -fsSL https://github.com/praveenperera/feruscad/releases/latest/download/install.sh | sh

# Windows, in PowerShell
irm https://github.com/praveenperera/feruscad/releases/latest/download/install.ps1 | iex

# Cargo: builds it, or takes the finished program
cargo install --locked feruscad-cli
cargo binstall feruscad-cli

# npm: installs it, or runs it without an install
npm i -g feruscad
npx feruscad
```

[rust/docs/install.md](rust/docs/install.md) has the supported systems, other versions and folders, and how to update or remove it.

## Build

Build the CLI from `rust/` with stable Rust:

```sh
cd rust
cargo build --release -p feruscad-cli
target/release/feruscad check ../examples/starter.fcad width=80mm
target/release/feruscad export ../examples/starter.fcad --out out/starter
```

`check` builds the parts and reports sizes, volumes, clearances, and printability warnings. `export` writes 3MF and STL files for a slicer, a JSON report, and six-view inspection PNGs (`pictures/overview.png`). Existing `.bcad` models work alongside `.fcad`.

## For AI agents

- Start with [rust/docs/agents.md](rust/docs/agents.md) or install the skill in [skills/feruscad/SKILL.md](skills/feruscad/SKILL.md)
- Read [rust/docs/quick.md](rust/docs/quick.md) once to write most parts, and copy common patterns from [rust/docs/recipes.md](rust/docs/recipes.md)
- Look up calls and errors from the CLI with `feruscad calls <word>` and `feruscad explain <code>`
- Check [rust/docs/limits.md](rust/docs/limits.md) for what automated checks catch and what still needs a human look

## Examples and editor support

- [examples/](examples/README.md) has 15 runnable `.fcad` models, including a parametric box, hex bolt, crank-slider assembly, and lithophane vase
- [rust/models/ladder/](rust/models/ladder/) has 47 more `.fcad` models, including brackets and gearboxes
- [editors/](editors/README.md) has `.fcad` syntax highlighting for Zed (Tree-sitter), TextMate/Shiki editors, and GitHub

## What it does

2D drawings and sketches include lines, arcs, ellipses, Beziers, smooth curves, 2D Booleans, offsets, rounded corners, and constraint sketches. 3D modeling handles extrude with twist and taper, revolve, loft, sweep along paths or helices, NURBS and freeform surfaces, patches, shells, offsets, drafts, rounds, and chamfers. Surface detail and text cover raised, engraved, and inlaid TTF/OTF text, curved-face wrapping, knurled grips, procedural textures, and nozzle legibility checks.

Mechanisms and joints include spur, helical, herringbone, ring, rack, bevel, and worm gears, planetary sets, hinges, snap fits, dovetails, latches, screw lids, bayonets, and motion clearance checks. Field and lattice tools handle signed-distance blends, gyroid and strut lattices, wall infill, and grid-based offsets and mesh repair.

## Print

Print checks and inspection test bed contact, first-layer stability, overhangs, thin walls, narrow gaps, split bodies, and clearances, and render six-view annotated PNGs. FerusCAD exports checked 3MF, STL, OBJ, and STEP files and imports STL, OBJ, 3MF, GLB, DXF, and SVG.

## Repository layout

| Path | Contents |
| --- | --- |
| [rust/](rust/README.md) | Rust geometry kernel, typed `feruscad` SDK, `.fcad` language, CLI, proofs, and [rust/DESIGN.md](rust/DESIGN.md) |
| [npm/](npm/README.md) | npm packages for the `feruscad` command, and the script that stages and publishes them |
| [examples/](examples/README.md) | Runnable `.fcad` example models |
| [editors/](editors/README.md) | Tree-sitter grammar, Zed extension, and TextMate grammar for `.fcad` |
| [skills/feruscad/SKILL.md](skills/feruscad/SKILL.md) | Agent skill for designing 3D-printed parts with FerusCAD |
| [fonts/inter/](fonts/inter/) | Subset Inter font used by text examples and tests |

## Tests

```sh
cd rust
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Legacy Blood reference

The frozen Blood reference is still in this repository for reference tests (see [docs/agents.md](docs/agents.md)) and on the [legacy-blood](https://github.com/praveenperera/feruscad/tree/legacy-blood) branch.

## License

[Apache-2.0](LICENSE)
