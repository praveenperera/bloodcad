//! Rules between inputs, at the ends of what they allow

/// Stands above each rule, beside `width` from 1mm to 90mm, which is 20mm
pub const INPUTS: &str = "/// n\ninput wall: Length = 2mm in 0mm..=10mm\n/// n\ninput count: Int = 3 in 0..=9\n/// n\ninput lid: Bool = true\n/// n\ninput word: Text = \"abc\" in 0..=9\n/// n\ninput fit: Fit = .Snug\n";

/// The sizes of the caller, `@@`, and items
pub const RULES: &str = r#"
@@ require width > 2 * wall
@@ require width > 2 * wall, "the walls leave no hole"
wall=10mm @@ require width > 2 * wall, "the walls leave no hole"
wall=9.99mm @@ require width > 2 * wall, "the walls leave no hole"
wall=10mm @@ require width >= 2 * wall
wall=10mm @@ require width > 2 * wall\nrequire count < 3\nrequire lid
wall=11mm @@ require width > 2 * wall
count=many @@ require count > 5
@@ require width < 2 * wall
wall=1mm @@ require width < 2 * wall
@@ require width <\n 2 * wall
@@ require width > 2 * wall require lid
@@ require width > 2 * wall; require lid
@@ require width > 2 * wall,
@@ require width > 2 * wall, 5
@@ require width > 2 * wall, "a {wall}"
@@ require width > 2 * wall, "a", "b"
@@ require (width > 2 * wall)
@@ require (width > 2 * wall, "a")
@@ require
@@ require width
@@ require 2 * wall
@@ require 0
@@ require width > 2
@@ require width > 20deg
@@ require width > count
@@ require width == 20mm
@@ require width != 20mm
@@ require lid
@@ require !lid
lid=false @@ require lid
lid=false @@ require !lid || width > 30mm
@@ require !lid || width > 30mm
@@ require true
@@ require 1 < 2
@@ require false
@@ require 1 / 0 > 1
count=0 @@ require width / count > 3mm
count=0 @@ require count > 0\nrequire width / count > 3mm
count=0 @@ require width / count > 3mm\nrequire count > 0
count=0 @@ require count > 0 && width / count > 3mm
count=0 @@ require count == 0 || width / count > 3mm
@@ require width / (count - 3) > 3mm
@@ require width / (count - 3) > 3mm\nrequire !lid
@@ require sqrt(1mm2 - width * wall) > 1mm
@@ require count * 9007199254740992 > 1
@@ require count % 2 == 1
count=2 @@ require count % 2 == 1
@@ require count.div(2) == 1 && div(count, 2) == 1
@@ require div(count, 0) == 1
@@ require min(width, wall) > 1mm && max(width, wall) < 30mm
@@ require width.clamp(1mm, 5mm) == 5mm
@@ require clamp(width, 5mm, 1mm) == 5mm
@@ require abs(wall - width) == 18mm
@@ require wall.squared() < 5mm2 && wall.cubed() < 9mm3
@@ require hypot(width, wall) > 20mm
@@ require atan2(wall, width) < 10deg
@@ require sin(30deg) * width >= 10mm
@@ require radians(180deg) > count
@@ require floor(width / wall) == 10 && ceil(width / wall) == 10 && round(width / wall) == 10
@@ require pow(count, 2) == 9
@@ require exp(count) > ln(count)
@@ require word.len() == count
word=abcd @@ require word.len() == count
@@ require word == "abc"
@@ require word != "abc"
@@ require word == "a{count}"
@@ require word.upper() == "ABC"
@@ require fit == .Snug
@@ require fit == Fit.Snug
fit=Free @@ require fit == .Snug
@@ require fit == .Nobody
@@ require fit == E.A\nenum E { A }
@@ require -wall < 0mm
@@ require width > a\nlet a = 5mm
@@ let a = 5mm\nrequire width > a
@@ require width > f()\nfn f() -> Length { 1mm }
@@ require width.f()\nfn f(x: Length) -> Bool { true }
@@ require abs(1) == 1 && lid\nfn abs(x: Int) -> Int { x }
@@ require P(1).a == count\nstruct P { a: Int }
@@ require width > printer.hole(2mm)
@@ require width > printer
@@ require X == X
@@ require X.x == 1
@@ require nobody > width
@@ require nobody(width) > width
@@ require width.nobody() > width
@@ require width.nobody
@@ require dbg(width) > 2mm
@@ require width > dbg(2mm)
@@ require ensure(lid, "a")
@@ require ensure(lid, "a")?
@@ require lid?
@@ require Some(1) == Some(1)
@@ require None == None
@@ require [1, 2].len() == 2
@@ require [width][0] > 1mm
@@ require (width, wall) == (1mm, 2mm)
@@ require (width, wall).x == 1mm
@@ require if lid { width > 1mm } else { true }
@@ require match lid { true => true, false => false }
@@ require { lid }
@@ require for i in 0..3 { lid }
@@ require return true
@@ require box(width, width, width)
@@ require circle(width).area() > 5mm2
@@ require abs(ensure(lid, "a")) > circle(width)
@@ require min(width) > 1mm
@@ require min(1mm, 2mm, width) > 1mm
@@ require clamp(high: 5mm, low: 1mm, x: width) == 5mm
@@ require min(width, 1deg) > 1mm
@@ require width > 1mm > 2mm
@@ require _ > 1mm
@@ /// a text\nrequire lid
@@ let require = 1
@@ fn require() -> Int { 1 }
@@ fn f() -> Int { require lid\n 1 }
@@ fn f() -> Int { require(lid, "a")\n 1 }
@@ fn f(require: Int) -> Int { require }
@@ /// n\ninput other: Length = 1mm in 1mm..=5mm
@@ /// n\ninput other: Length = 1mm in 1mm..=5mm\nrequire other < width
@@ /// n\ninput other: Font = "a.ttf"\nrequire lid\nrequire other == other
@@ /// n\ninput other: Length = 9mm in 1mm..=5mm\nrequire other < 2mm
@@ /// n\ninput other: Nobody = 9mm in 1mm..=5mm\nrequire other < 2mm
nobody=5 @@ require !lid
wall=50mm count=4 @@ require count < 4
"#;
