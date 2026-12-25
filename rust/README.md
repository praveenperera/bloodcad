# FerusCAD in Rust

A geometry engine for parts that a 3D printer makes, a typed SDK on top of it, and a language for models that needs no
compiler. A part is only written to a file after it was checked: closed, free of crossings, and with every size and
gap that its model asks for.

## Install

```sh
cargo install --locked --git https://github.com/praveenperera/feruscad feruscad-cli
feruscad demo                            # a finished part in the 3D viewer
npx skills add praveenperera/feruscad    # the skill for a coding agent
```

[docs/install.md](docs/install.md) has one line that installs a release on Linux and macOS, and the way for Windows. There is no release yet.

An agent without skills reads this from `AGENTS.md` or a file in `.cursor/rules`:

```md
- Design 3D-printed parts with FerusCAD: one `.fcad` file per part. Read `feruscad guide quick.md#a-whole-model` before the first one
- Never guess a call: use `feruscad guide <task>`, `feruscad calls <word>`, and `feruscad explain <code>`
- After each change run `feruscad check part.fcad --json`, and `feruscad look part.fcad --out look.png` to see it
- Fix the model, never the check. Exit code 0 can come with warnings, so answer each one
- Finish with `feruscad export part.fcad`, and hand over `out/part/viewer.html` with the files for the slicer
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
| look up a command, its options, its JSON or its exit codes | [docs/command.md](docs/command.md) |
| write a model in Rust | `cargo doc --open -p feruscad`, the pages in `docs/`, and the models in `crates/models` |
| judge a finished file | [crates/check/README.md](crates/check/README.md) |
| compare the files of two engines | [crates/compare/README.md](crates/compare/README.md) |
| change the engine, or make a release | [DESIGN.md](DESIGN.md), which says what each crate holds and how a release is made |
| know what came from the engine in Blood | [PORTED.md](PORTED.md) and the pages that it links to |
