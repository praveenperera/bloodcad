<img src="icon.svg" width="80" alt="FerusCAD icon">

# FerusCAD

FerusCAD is a parametric CAD tool for 3D printing, built for AI agents. It includes a Rust geometry engine, a typed Rust SDK, and the `.fcad` modeling language. A model declares its parameters and fit rules, and `feruscad` checks that every part is closed, sits on the bed, clears its neighbors, and passes printability checks before writing 3MF or STL files for a slicer.

```sh
# build the command from source with stable Rust (https://rustup.rs)
cargo install --locked --git https://github.com/praveenperera/feruscad feruscad-cli
# the skill for Claude Code, Cursor, Codex and other agents
npx skills add praveenperera/feruscad --skill feruscad
# a finished clamp with its checks, STL, 3MF and STEP files, and a 3D viewer
feruscad demo
```

FerusCAD ships incrementally as `0.1.0`, `0.2.0`, `0.3.0`, and so on. It is still early, with known faults and missing pieces. Names may change, and nothing made with it has been printed yet.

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

[docs/install.md](docs/install.md) has the supported systems, other versions and folders, and how to update or remove it.

## Build

Build the CLI from the repository root with stable Rust:

```sh
cargo build --release -p feruscad-cli
target/release/feruscad check examples/starter.fcad width=80mm
target/release/feruscad export examples/starter.fcad --out out/starter
```

The compiler takes up to 6 GB for the crate `lang`. With little memory, add `-j 2`.

`feruscad init --printer bambu-p1s` writes a `printer.json` with the bed of your printer beside a first model, and `feruscad init --list` shows the other printers. Fits stay defaults until you measure them with `feruscad calibrate`.

`check` builds the parts and reports sizes, volumes, clearances, and printability warnings. `export` writes 3MF and STL files for a slicer, a JSON report, six-view inspection PNGs (`pictures/overview.png`), and an offline 3D viewer (`viewer.html`). A link such as `viewer.html#view=front&cut=z:12` opens the viewer at a cut. Existing `.bcad` models work alongside `.fcad`.

## For AI agents

Install the skill with `npx skills add praveenperera/feruscad --skill feruscad`, or in Claude Code as a plugin:

```text
/plugin marketplace add praveenperera/feruscad
/plugin install feruscad@feruscad
```

Without a skill, paste this into `AGENTS.md` or into a rule in `.cursor/rules`:

```md
- Model parts for 3D printing as `.fcad` files with FerusCAD. Before the first one, run `feruscad guide agents.md`
- Never guess a call: `feruscad guide <task>`, `feruscad calls <word>` and `feruscad explain <code>` look things up
- After each change run `feruscad check part.fcad --json`, and fix the model until no problem and no warning is left
- To see it, run `feruscad look part.fcad --view iso --cut y=0` and open the PNG
- At the end run `feruscad check part.fcad --ends` and `feruscad export part.fcad`, and say which fits are not measured
```

- Start with [docs/agents.md](docs/agents.md). The skill is in [skills/feruscad/SKILL.md](skills/feruscad/SKILL.md)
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

[STEP export](docs/step.md) keeps the corners of edge-to-edge ruled lofts and uses spline surfaces for round spring wire and involute worm flanks.

## Documentation

| To | Read |
| --- | --- |
| install FerusCAD and make a first part | [docs/start.md](docs/start.md) |
| make most parts after one page | [docs/quick.md](docs/quick.md) |
| copy a short program for a lid, a hinge, a sign or a gear | [docs/recipes.md](docs/recipes.md) |
| know what a printer can do, and what no check tells you | [docs/limits.md](docs/limits.md) |
| make parts as a coding assistant | [docs/agents.md](docs/agents.md) |
| look up the whole language | [docs/language.md](docs/language.md), and the models in `models/` |
| set up a printer | [docs/printers.md](docs/printers.md) |
| check a load in the Rust SDK and select a material | [docs/strength.md](docs/strength.md), [docs/filaments.md](docs/filaments.md) |
| check parts that move or go together, and play them in the viewer | [docs/motion.md](docs/motion.md) |
| add up tolerances, and tell a proof from a try | [docs/tolerance.md](docs/tolerance.md) |
| look up a command, its options, its JSON or its exit codes | [docs/command.md](docs/command.md) |
| check which curves and corners a STEP file keeps | [docs/step.md](docs/step.md) |
| write a model in Rust | `cargo doc --open -p feruscad`, the pages in `docs/`, and the models in `crates/models` |
| prove the gaps between parts to somebody else | [docs/certificates.md](docs/certificates.md) |
| judge a finished file | [crates/check/README.md](crates/check/README.md) |
| compare the files of two engines | [crates/compare/README.md](crates/compare/README.md) |
| change the engine, or make a release | [DESIGN.md](DESIGN.md), which says what each crate holds and how a release is made |
| know what came from the engine in Blood | [PORTED.md](PORTED.md) and the pages that it links to |

## Repository layout

| Path | Contents |
| --- | --- |
| [crates/](crates/) | Rust geometry kernel, typed `feruscad` SDK, `.fcad` language, CLI, and judge. [DESIGN.md](DESIGN.md) says what each crate holds |
| [docs/](docs/) | Guides for the CLI, the language, and the SDK |
| [models/](models/) | The models that the tests build, with the [ladder](models/ladder/) |
| [proofs/](proofs/README.md) | Proofs about the code, the geometry, the language, and how files are written |
| [validation/strength/](validation/strength/README.md) | Independent checks against formulas, simulations and published tests |
| [reference/](reference/) | Kept results of the older engine, which [feruscad-compare](crates/compare/README.md) reads |
| [release/](release/) | Scripts that pack, try, and draft a release |
| [npm/](npm/README.md) | npm packages for the `feruscad` command and the script that stages and publishes them |
| [site/](site/README.md) | Website, interactive demos and documentation |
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
