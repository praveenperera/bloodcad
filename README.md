# BloodCAD

**Parametric CAD for 3D printing, designed for AI agents.**

Describe a part to an agent, then refine its dimensions in a
[Blood](https://github.com/anomalyco/blood) program. BloodCAD uses native
Open CASCADE to build the solid. Export an STL for OrcaSlicer, where you
can adjust orientation, walls, infill and supports before printing.
Export STEP to work on the solid in another CAD tool.

BloodCAD is early. It supports sketches with lines, circular arcs and
ellipses, straight lofts, extrusions, boxes, cylinders, cones, balls, rings
and ellipsoids, cuts, joins, moves, mirrors, scales and other matrices, access
to the parts of a shape, meshes and measurements. The roadmap focuses on the
[brepjs](https://github.com/andymai/brepjs) features needed to design,
check and export printable parts.

```blood
namespace plate

pub fn main() -> u8 needs { std.sys.Fs } fails { cad.KernelError, cad.SketchError, std.sys.IoError } {
    provide { cad.Native } {
        let k = cad.Kernel.open()?
        defer cad.Kernel.close(move k)
        let plate = k.extrude(cad.rounded_rectangle(60.0, 40.0, 5.0)?, cad.plane_xy(0.0), 4.0)?
        let hole = k.cylinder(6.0, 6.0, .{ at: cad.Vector { x: 0.0, y: 0.0, z: -1.0 } })?
        let part = k.single(k.cut(plate, hole)?)?
        std.sys.Fs.write("plate.step", k.step(part)?)?
        0
    }
}
```

A shape's type says what it is. `cad.Shape<cad.Solid>` is one solid, while a
cut returns `cad.Shape<cad.Solids>`, which may hold none or several.
`k.single` takes the only one or fails. `k.narrow<cad.ValidSolid>` checks a
shape before a step that needs a valid one.

A `Kernel` owns every shape, and the compiler requires it to be closed.
`k.scoped`, `k.scoped_shape` and `k.release` free shapes earlier, during a long
run. A `cad.KernelError` holds a kind to match on, the step and a reason.
Freed shapes and shapes from another kernel are refused.

## Build

You need Ubuntu 26.04 on x86-64, a C++20 compiler, Blood 0.0.19 and Rust,
whose toolchain supplies the LLD linker that Blood needs. Set `BLOOD_HOME`
if Blood is not in `~/.local/opt/blood-0.0.19`.

```sh
scripts/setup.sh              # Open CASCADE and the C++ bridge
scripts/example.sh bassinet   # writes out/bassinet/
scripts/test.sh               # every check, needs Node.js and npm
```

To use the library in your own package, put this repository in a folder of your
workspace, as in `Workspace { members: ["plate", "bloodcad/cad"] }`, run its
`scripts/setup.sh`, and depend on `cad` by path. `examples/plate/package.blood`
shows the dependency.

The first setup downloads 22 MB of Ubuntu packages into `.deps/`, checks their
hashes and unpacks them there. It needs no root access and installs nothing.

| Folder | Contents |
| --- | --- |
| `cad/` | The library |
| `cad/bridge/` | C interface to Open CASCADE |
| `docs/design.md` | How the library is built, for contributors |
| `examples/plate/` | The program above, in a package of its own |
| `examples/bassinet/` | A doll bassinet with a 170 mm rim, for a 256 mm print bed |
| `verify/` | Checks the exported files with brepjs |

## Checks

`verify/bassinet.ts` opens the exported files in brepjs, which has a newer
kernel, and compares them with measurements of the same model made in brepjs.

| | BloodCAD | brepjs |
| --- | ---: | ---: |
| Basket volume, mm³ | 279,099.7576 | 279,099.7576 |
| Frame volume, mm³ | 56,464.5755 | 56,464.5754 |
| Faces, basket and frame | 257 and 92 | 257 and 92 |
| Assembly, mm | 272.4 × 192 × 150 | 272.4 × 192 × 150 |
| Open edges or flat triangles in the STL files | 0 | 0 |

## Limits

- It runs only on x86-64 Linux with Ubuntu 26.04 packages.
- Blood 0.0.19 refuses relative library paths, so programs store the full path
  of the bridge. Run `scripts/setup.sh` and rebuild them after moving the folder.
- Nothing has been sliced or printed from these files.

## License

[Apache-2.0](LICENSE). Open CASCADE is a separate library under LGPL-2.1 with
an exception. The setup script downloads it, and the bridge links to it
dynamically.
