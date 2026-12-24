# Would Rust serve BloodCAD better?

A trial, not a part of BloodCAD. It ports three paths of BloodCAD to Rust with the same steps and the same arithmetic, so that only
the language differs. Nothing in the rest of the repository needs it.

| Folder | What it does | Its partner in Blood |
| --- | --- | --- |
| `kernel` | cuts, joins, sketches, extrusion and rounding | `cad` |
| `trial` | runs the pairs, chains and timed cuts | `probe` |
| `shape` | builds one box and writes STL and 3MF | `box` |
| `bend` | bends beams, rings and plates with known answers | `strength` with `bend/blood` |
| `variants` | patches for other data layouts, more cores, a quicker way to cut one by one, a rule against turning an edge back and forth, and a search tree that is split where its curve enters the other half of a cell (the last four in both languages) | |
| `libraries` | Manifold in C++ and its Rust port on the same cases, judged by `probe judge`, `probe judge-chains` and `probe judge-batch`. `probe clean` puts our own cleaning and proof behind them, and `export` writes them for a slicer | |
| `from-blood` | Blood calls the C++ Manifold through its C interface, with no Rust between, and with `clean` lets our own cleaning and proof follow. Its `vendor` folder holds what `manifold3d-sys` built and is not kept | |
| `curved` | drilled and rounded blocks with Truck, to STEP and back | |
| `blocks` | the same blocks with BloodCAD | |
| `verus` | a proof of how corners are numbered | |

Build Rust as Blood builds: whole numbers and indexes checked, for processors with AVX2.

```sh
RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --workspace
```

- `trial` and `probe` print what they take when they are run without arguments
- `shape FONT TEXT ROUNDS FOLDER` and `box_trial` take the same arguments
- The bending solver was on the branch `strength` at 9eb7fb51. In a copy of that commit, take `main` out of `strength/main.blood`, add
  `bend/blood/trial.blood` to `strength/`, apply `bend/blood/times-of-steps.patch`, and let the package reach `.Fs`.
  `strength write FOLDER` writes the 184 cases, and both programs read them with `check` and `time`
- `cargo build --release -p bend --features faer` eliminates with a library instead of by hand
- `kernel/src/proofs.rs` runs with `cargo kani`, and `verus/fans.rs` with `verus`
