# {product} {version}

Checks a model for a 3D printer, builds it and writes files for a slicer. Everything runs from this folder, without a
network and without anything else to install.

- `{program}` checks and exports a model. `{program} --help` says what else it does
- `{program}-check` judges finished files, without any code of the first one
- `{program}-compare` compares two exports
- `{program}-view` draws a picture of a part

How to start, and how to write a model: {repository}/tree/{commit}/rust/docs

This work is under the Apache License 2.0, in `LICENSE`. What others wrote is in `NOTICES.md`, `LICENSES.txt` and
`RUST-LIBRARY.html`. Pass these files on with the programs.

Built for {target} from commit {commit} with {compiler}.
