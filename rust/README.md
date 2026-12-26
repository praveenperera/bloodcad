# FerusCAD in Rust

A geometry engine for parts that a 3D printer makes, a typed SDK on top of it, and a language for models that needs no
compiler. A part is only written to a file after it was checked: closed, free of crossings, and with every size and
gap that its model asks for.

## Install

To build the command from source, use stable [Rust](https://rustup.rs). It takes several minutes and up to 6 GB of memory:

```sh
cargo install --locked --git https://github.com/praveenperera/feruscad feruscad-cli
npx skills add praveenperera/feruscad --skill feruscad   # for a coding agent
feruscad demo                                            # a finished clamp with its checks, files and 3D viewer
```

`feruscad init --printer bambu-p1s` then sets a folder up for your printer, and `feruscad init --list` shows the others.
[docs/install.md](docs/install.md) has one line for Linux and macOS, one for Windows, and the ways with Cargo and npm.
There is no release yet.

## Tell your agent

Paste this into `AGENTS.md`, or into a rule in `.cursor/rules`:

```md
- Model parts for 3D printing as `.fcad` files with FerusCAD. Before the first one, run `feruscad guide agents.md`
- Never guess a call: `feruscad guide <task>`, `feruscad calls <word>` and `feruscad explain <code>` look things up
- After each change run `feruscad check part.fcad --json`, and fix the model until no problem and no warning is left
- To see it, run `feruscad look part.fcad --view iso --cut y=0` and open the PNG
- At the end run `feruscad check part.fcad --ends` and `feruscad export part.fcad`, and say which fits are not measured
```

## Build

[rustup](https://rustup.rs) with the current stable Rust is all that you need.

```sh
cargo build --release -p feruscad-cli
target/release/feruscad check models/starter.fcad width=80mm      # builds a box with a lid, and checks it
target/release/feruscad export models/starter.fcad --out out/box  # the same, then writes files for a slicer
```

The compiler takes up to 6 GB for the crate `lang`. With little memory, add `-j 2`.

## Test

```sh
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

The same three run on GitHub, see `.github/workflows/rust.yml`. Tests of one crate run with `-p`, such as
`cargo test -p feruscad-kernel`. The crate `stress` also judges random parts, as many as you like: `cargo run --release -p
feruscad-stress -- skins all 1 1000`.

## Where to read on

| To | Read |
| --- | --- |
| install FerusCAD and make a first part | [docs/start.md](docs/start.md) |
| make most parts after one page | [docs/quick.md](docs/quick.md) |
| copy a short program for a lid, a hinge, a sign or a gear | [docs/recipes.md](docs/recipes.md) |
| know what a printer can do, and what no check tells you | [docs/limits.md](docs/limits.md) |
| make parts as a coding assistant | [docs/agents.md](docs/agents.md) |
| look up the whole language | [docs/language.md](docs/language.md), and the models in `models/` |
| set up a printer | [docs/printers.md](docs/printers.md) |
| check parts that move or go together, and play them in the viewer | [docs/motion.md](docs/motion.md) |
| add up tolerances, and tell a proof from a try | [docs/tolerance.md](docs/tolerance.md) |
| look up a command, its options, its JSON or its exit codes | [docs/command.md](docs/command.md) |
| write a model in Rust | `cargo doc --open -p feruscad`, the pages in `docs/`, and the models in `crates/models` |
| prove the gaps between parts to somebody else | [docs/certificates.md](docs/certificates.md) |
| judge a finished file | [crates/check/README.md](crates/check/README.md) |
| compare the files of two engines | [crates/compare/README.md](crates/compare/README.md) |
| change the engine, or make a release | [DESIGN.md](DESIGN.md), which says what each crate holds and how a release is made |
| know what came from the engine in Blood | [PORTED.md](PORTED.md) and the pages that it links to |
