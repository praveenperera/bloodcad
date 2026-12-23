# Label

A sign with raised letters and one with engraved letters. The plate grows with
the text, and both signs are checked before they are written.

```sh
. scripts/env.sh && mkdir -p build
blood build label.main --release -o build/label
build/label "BloodCAD" 10
```

The first argument is the text and the second the size of the font in mm. Start
the program in the folder of the repository, where it finds its font. It writes
`label-raised.stl` and `label-engraved.stl`. Both lie flat on the bed.

Letters stand out or go in by 0.8 mm, which is 4 layers of 0.2 mm. Before that,
`nozzle.blood` draws the letters with a round line of 0.4 mm. If a stroke would
break or a gap would close, the program asks for a larger size. "BloodCAD" works
from about 7 mm on. A sign may be up to 400 mm long. Nothing made with it has been printed yet.
