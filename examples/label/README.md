# Label

A sign with raised letters and one with engraved letters. The plate grows with
the text, and both signs are checked before they are written.

```sh
. scripts/env.sh && mkdir -p build
blood build label.main --release -o build/label
build/label "BloodCAD" 10
```

The first argument is the text and the second is the font size in mm. Run
the program from the repository root so it can find its font. It writes
`label-raised.stl` and `label-engraved.stl`, both lying flat on the bed.

Letters are raised or engraved by 0.8 mm (4 layers of 0.2 mm). Before writing,
`cad.Nozzle` simulates drawing the letters with a 0.45 mm line; if any stroke is
thinner than 0.5 mm or any gap would close, the program asks for a larger size. "BloodCAD" works
from about 9 mm up. A sign can be up to 400 mm long. Nothing made with it has been printed yet.
