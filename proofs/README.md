# Proofs

What is proven about FerusCAD, and with which tool. Nobody needs any of it to build, test or use FerusCAD. Each folder is a
package of its own outside of the workspace, so no other build takes it along.

Some proofs run on the code that ships. Most are about a model or a formula that was written down from the code, and say nothing
about the code by themselves. Ordinary tests then run both on the same inputs, which is evidence and no proof. Each page says which of
the two it is, what it takes for granted, and what stays open.

## The suites

| Suite | What it is about | Tools |
| --- | --- | --- |
| [code](code/README.md) | Single functions, for every input up to a size: verdicts about sizes, volumes and masses, parts on their plates, readers of files, units, and the search in a tree of boxes | Kani, Verus |
| [geometry/solids](geometry/solids/README.md) | How joining, cutting and intersecting split triangles and put the pieces together, and what cleaning may change afterwards | Lean |
| [geometry/clearance](geometry/clearance/README.md) | When the engine may say that parts are clear of each other, or that a movement is free | Verus |
| [geometry/files](geometry/files/README.md) | Whether what was verified about a solid is still true of the file that gets printed | Lean, Kani |
| [geometry/certificates](geometry/certificates/README.md) | A trial: a small checker whose yes to "these parts are apart" is proven on the code that runs | Verus |
| [language/reference](language/reference/README.md) | A second evaluator, written from the documentation alone, that is compared with the interpreter. It is a comparison and no proof | none |
| [language/semantics](language/semantics/README.md) | That no failure, limit or requirement of a model gets lost on the way to the files | Lean |
| [language/units](language/units/README.md) | Arithmetic with units, from the digits of a literal to the type of a result | Kani, Lean |
| [lean](lean/README.md) | The signs that decide where solids cross, with their rounding, and which pieces are kept. Also gaps, movements and patterns | Lean, Kani |
| [models](models/README.md) | Every order in which the steps of an export can happen, also when two programs run at once or one is killed, and what becomes of threads when a limit is reached | WarpSpec, with TLA+ |
| [strength](strength/README.md) | Decisions from measured strength, loads and supports, and checks against the solver | Lean, Kani, Verus |

## Running the checks

From the root of the repository. These need nothing but Rust:

```sh
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- stamps
cargo run --release --manifest-path proofs/geometry/clearance/run/Cargo.toml -- stamps
cargo test --manifest-path proofs/geometry/files/Cargo.toml
cargo test --release --manifest-path proofs/geometry/certificates/Cargo.toml
cargo test --release --manifest-path proofs/language/reference/Cargo.toml
cargo test --manifest-path proofs/language/semantics/Cargo.toml
cargo test --manifest-path proofs/language/units/Cargo.toml
cargo run --locked --manifest-path proofs/strength/tie/Cargo.toml --bin stamps -- check
cargo test --locked --manifest-path proofs/strength/tie/Cargo.toml
```

`stamps` tells which functions have changed since somebody last compared them with their models. The tests of `semantics` and `units` build the
crate of the language, which takes up to 7 GB. The tests that tie models to the code run with those of the crates.

These need the tool in the last column of the table:

```sh
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- verus
cargo run --release --manifest-path proofs/code/run/Cargo.toml -- kani
cargo run --release --manifest-path proofs/geometry/clearance/run/Cargo.toml -- prove
cargo run --release --manifest-path proofs/geometry/certificates/Cargo.toml -- proofs
cargo run --manifest-path proofs/geometry/solids/lean/Cargo.toml -- lean
cargo run --manifest-path proofs/language/semantics/Cargo.toml -- prove
cargo run --manifest-path proofs/lean/Cargo.toml -- lean
cargo run --manifest-path proofs/models/Cargo.toml -- check
(cd proofs/geometry/files/lean && lake build)
(cd proofs/language/units/lean && lake build)
```

Each page names the version of its tool. [elan](https://github.com/leanprover/elan) gets the right Lean by itself.

A proof that cannot fail proves nothing. So most suites also have a command `faults` or `mistakes`, which puts mistakes into a copy of the code or of a
model, one after the other, and expects that each is found.
