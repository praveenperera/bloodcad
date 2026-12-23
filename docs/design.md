# Design

BloodCAD is one Blood package, `cad`, over a C++ bridge to Open CASCADE. The
bridge does the exact geometry. Blood holds the types, options and errors.

## Layout

Each area owns its files, and nobody else edits them. A new file of an area
starts with the area's name or with a name from its row.

| Area | Blood files in `cad/` | Files in `cad/bridge/` | Bundle |
| --- | --- | --- | --- |
| Core, shared | `kernel` `error` `shape` `native` `vector` `plane` `placement` `transform` `primitive` | `abi.h` `internal.h` `session` `transform` `primitive` | `CoreArea` |
| Sketch: curves and sketches | `sketch*` `profile` `curve*` | `sketch*` `curve*` | `SketchArea` |
| Solid: making and changing solids | `solid*` | `solid*` | `SolidArea` |
| Query: checks, topology, measuring, healing | `topology*` `checked` `measure*` `heal*` | `topology*` `checked` `measure*` `heal*` | `QueryArea` |
| Exchange: meshes and files | `mesh*` `step*` and other formats | the same | `ExchangeArea` |
| Drawing: text and projection | `drawing*` | `drawing*` | `DrawingArea` |
| Field: implicit solids, lattices, voxels | `field*` | `field*` | `FieldArea` |

A change to a core file is small, only adds, and gets its own commit.

`scripts/build-bridge.sh` compiles every `cad/bridge/*.cpp` and links the Open
CASCADE libraries for modeling, healing, data exchange and hidden lines. A new
file needs no change to the script.

## Adding an operation

1. Declare it in the area's header with `BC_API bc_status`. Put results that
   have a fixed size in out parameters.
2. Write the body in `guard(session, [&] { ... })`. Read shapes with
   `s->solid(handle)`, `s->any(handle)` and the like. Store the result with
   `s->keep(shape, kind)`, which checks that it is of that kind.
3. Return arrays by pushing to `s->out.numbers`, `indices`, `bytes` or
   `shapes`. Blood takes them in the same order with `take_numbers`,
   `take_indices`, `take_bytes` and `take_shapes<K>`.
4. Add a `priv fn` to the area's `extern service`. For a new service, add it to
   the area's bundle. `cad.Native` joins the bundles, so callers change nothing.
5. Write the public method on `Kernel` with `needs { Native }`, a doc comment,
   and `check(status, "step name")?` around the call. If brepjs uses another
   name, say so in the comment.
6. Test it in `cad/<file>_tests.blood`.

`cad/primitive.blood` and `cad/bridge/primitive.cpp` are a short example, and
`mesh` shows returned arrays. A free `priv fn` works in every file of the
package, but a private method such as `priv fn Kernel.x` only in its own file.

## Shapes

`Shape<K>` is a handle to a shape of the kind `K`. The kinds are the topological
ones, `Any`, and the checked ones:

| Checked kind | Promise |
| --- | --- |
| `ClosedWire`, `Outline` | One closed loop, and for `Outline` also in one plane |
| `OrientedFace`, `PlanarFace` | Passes the kernel's check, and for `PlanarFace` also flat |
| `ManifoldShell` | Valid, watertight, and its faces agree on which side is out |
| `ValidSolid` | Has faces and passes the kernel's check |
| `Solids` | Holds only solids, of any number, also none |

- Return the strongest kind that the bridge checks, and never claim more. The
  Blood type and the kind passed to `keep` must match.
- An operation that may give several solids or none returns `Shape<Solids>`.
  `Kernel.single` takes the only one.
- An operation that keeps the kind takes and returns `Shape<K>`. One that can
  break a promise takes `K: Kind` and passes `K.proof().code` to the bridge,
  which checks again. See `Kernel.transform`.
- Take the weakest kind that works, through a trait such as `SolidLike`.
- `Kernel.parse` finds the kind of a `Shape<Any>`, `Kernel.narrow<K>` proves
  one, and methods such as `.solid()` and `.any()` forget one.

## Handles

A handle holds the serial number of its session and a slot that is never used
twice. The bridge refuses a handle of another session as `Foreign` and a freed
one as `Released`. An operation that makes helper shapes runs in
`k.scoped_shape`, so that they are freed also when a step fails.

## Errors

- `KernelError` has a kind, the step and a reason. The bridge picks the kind
  where it finds the problem, with `refuse(BC_NOT_FLAT, "...")`. An exception
  from Open CASCADE is `Failed`, and any other exception is `Internal`.
- `bc_status` in `abi.h` and `error_kind` in `error.blood` list the same
  numbers. A new kind goes at the end of both.
- Values that can be checked without the kernel have types that cannot be
  wrong, such as `Direction`, `Plane`, `Matrix` and `Turn`. Their constructors
  fail with `GeometryError`.
- Sizes and positions are plain numbers. The bridge refuses those that are not
  finite, not above zero where they must be, or too short for Open CASCADE, as
  `BadInput`. `finite`, `positive` and `length` in `internal.h` do this.
- A failure is never an empty result or a default value.

| brepjs kind | `ErrorKind` |
| --- | --- |
| `VALIDATION` | `BadInput`, `NotClosed`, `NotFlat`, `NotValid`, `Empty` |
| `TYPE_CAST` | `WrongKind`, `NotSingle` |
| `KERNEL_OPERATION`, `COMPUTATION` | `Failed` |
| `QUERY` | `NotFound`, `NotSingle` |
| `IO` | `BadFile` for reading, `Failed` for writing |
| `UNSUPPORTED` | `Unsupported` |
| None | `Foreign`, `Released`, `Internal` |

## Tests

- Test files end in `_tests.blood` and sit beside the code. Shared helpers are
  in `cad_tests.blood`.
- Compare with an exact value where one exists, and otherwise with brepjs.
- Test one refusal for each way that a step can fail, by its kind.
- `scripts/test.sh` runs everything, also the bassinet and a package outside
  this repository.
