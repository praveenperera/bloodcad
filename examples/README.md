# FerusCAD examples

Each `.fcad` file here sets its parameters and builds its parts. Before writing files for a slicer, `feruscad` checks printability, clearances, and fits.

```sh
feruscad check examples/starter.fcad width=80mm
feruscad export examples/starter.fcad --out out/starter
```

If `feruscad` is not installed yet, see [rust/docs/install.md](../rust/docs/install.md) or build from `rust/` with `cargo build --release -p feruscad-cli`.

| Example | What it shows |
| --- | --- |
| [starter.fcad](starter.fcad) | Parametric box with a drop-in lid and clearance set from the printer |
| [bracket.fcad](bracket.fcad) | Wall bracket with a rounded inside corner, chamfer, and countersunk screw holes |
| [clamp.fcad](clamp.fcad) | Two-part pipe clamp with fillets, screw holes, and a checked gap. `feruscad demo` builds it |
| [screw.fcad](screw.fcad) | Printable hex-head bolt and matching nut |
| [knob.fcad](knob.fcad) | Knurled grip knob with raised text around its foot and a D-shaft hole |
| [label.fcad](label.fcad) | Raised and engraved signs sized to stay legible for a 0.4 mm nozzle |
| [nameplate.fcad](nameplate.fcad) | Multi-color nameplate with raised, engraved, or inlaid lettering |
| [sensorbox.fcad](sensorbox.fcad) | Electronics enclosure with standoffs, vents, notch, and embossed label |
| [crank.fcad](crank.fcad) | Moving crank-slider assembly with clearance checks |
| [duct.fcad](duct.fcad) | Transition duct from a round hose collar to a rectangular mouth |
| [funnel.fcad](funnel.fcad) | Lofted funnel from a rounded-square mouth to a round spout |
| [handle.fcad](handle.fcad) | Lofted tool handle through oval cross-sections |
| [channel.fcad](channel.fcad) | Curved cable channel split into pieces that fit a print bed |
| [bassinet.fcad](bassinet.fcad) | Multi-part doll bassinet with interlocking leg frames |
| [vase.fcad](vase.fcad) | Lithophane vase with a procedural height-map texture |
| [measure.fcad](measure.fcad) | Inspects an STL file and reports its bounds, volume, and faces |

[rust/models/ladder/](../rust/models/ladder/) has 47 more `.fcad` models, from simple brackets to gearboxes. To write your own, start with [rust/docs/quick.md](../rust/docs/quick.md).

## Frozen Blood reference examples

The subdirectories (`bassinet/`, `bracket/`, `knob/`, `label/`, `measure/`) hold the original Blood programs kept for the reference test suite.
