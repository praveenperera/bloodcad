# feruscad

The command of [FerusCAD](https://github.com/praveenperera/feruscad), a parametric CAD tool for 3D printing. It checks a model that is
written in the `.fcad` language, builds it, and writes 3MF and STL files for a slicer only if everything that the model asks for holds.

```sh
cargo install --locked feruscad-cli   # builds it. The compiler takes up to 6 GB for it
cargo binstall feruscad-cli           # or takes the finished program of the release

feruscad new cable-box                # a box with a lid, to start from
feruscad check cable-box.fcad
feruscad export cable-box.fcad --out out/cable-box
```

`feruscad guide` has all pages of the manual in it, and `feruscad --help` lists the commands. The same pages are
[on GitHub](https://github.com/praveenperera/feruscad/tree/master/rust/docs), with [other ways to install
it](https://github.com/praveenperera/feruscad/blob/master/rust/docs/install.md).

It is early. Names still change, so look at every part in your slicer before you print it.
