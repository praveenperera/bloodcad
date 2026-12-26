# feruscad

[FerusCAD](https://github.com/praveenperera/feruscad) is a parametric CAD tool for 3D printing. It checks a model that is written in the
`.fcad` language, builds it, and writes 3MF and STL files for a slicer only if everything that the model asks for holds.

```sh
npm i -g feruscad

feruscad new cable-box      # a box with a lid, to start from
feruscad check cable-box.fcad
feruscad export cable-box.fcad --out out/cable-box
```

`npx feruscad` runs it without an install. `feruscad guide` has all pages of the manual in it.

There are programs for Linux on x64 and arm64, with or without glibc, for macOS on both, and for Windows on x64. npm takes the one for your
system as an optional dependency, so do not install with `--omit=optional`. No script runs at the install.

[Other ways to install it](https://github.com/praveenperera/feruscad/blob/master/rust/docs/install.md) need no Node.
