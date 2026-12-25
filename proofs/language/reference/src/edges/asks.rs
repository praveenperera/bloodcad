//! Programs about what must not get lost: failures that are only counted or caught with others, requirements that the design did
//! not get, and values without a name

/// Items and steps, with ` @@ ` between them
pub(super) const STEPS: &str = r#"
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let all = [r(1), r(0)]\n dbg(all.len())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg([r(1), r(0)].len())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg([r(1)].is_empty())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let _all = [r(1), r(0)]\n dbg(_all.len())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = Some(r(1))\n dbg(a.is_some())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(Some(r(1)).is_none())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg([Some(r(1))].len())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg([(r(1), 2)].len())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg([[r(1)]].len())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg([r(1)?].len())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nstruct S { a: Result<Int>, b: Int } @@ let s = [S(a: r(1), b: 2)]\n dbg(s.len())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nstruct S { a: Result<Int>, b: Int } @@ let s = S(a: r(1), b: 2)\n dbg(s.b)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nstruct S { a: Result<Int>, b: Int } @@ let s = S(a: r(1), b: 2)\n dbg(s.a?)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nstruct S { _a: Result<Int>, b: Int } @@ let s = S(_a: r(1), b: 2)\n dbg(s.b)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let all = [r(1), r(0)]\n for one in all { dbg(one?) }
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let all = [r(1), r(0)]\n dbg(all[0]?)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let all = [r(1), r(0)]\n dbg(all.first().ok_or("none")??)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let all = [r(1), r(0)].reversed()\n dbg(all.len())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { Ok(x) => x, _ => 0 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { Ok(x) => x, Err(_) => 0 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { Ok(1) => 1, Err(_) => 0, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { Ok(1) => 1, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { x => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { _x => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { Ok(_) => 1, Err(e) => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { Ok(_) => 1, Err(_e) => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match Some(r(1)) { None => 1, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match Some(r(1)) { None => 1, Some(_) => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match Some(r(1)) { Some(Ok(x)) => x, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match Some(r(1)) { Some(Ok(x)) => x, Some(Err(_)) => 3, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match Some(r(1)) { Some(Err(_)) => 3, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match Some(r(1)) { Some(Ok(x)) => x, Some(_) => 3, None => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nenum E { A(v: Result<Int>), B } @@ dbg(match E.A(r(1)) { .B => 1, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nenum E { A(v: Result<Int>), B } @@ dbg(match E.A(r(1)) { .B => 1, .A(_) => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nenum E { A(v: Result<Int>, w: Int), B } @@ dbg(match E.A(v: r(1), w: 2) { .B => 1, .A(w: w, ..) => w })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nenum E { A(v: Result<Int>), B } @@ dbg(match E.A(r(1)) { .A(Err(_)) => 1, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nenum E { A(v: Result<Int>), B, C } @@ dbg(match E.A(r(1)) { .A(v) => v?, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match Some([r(1)]) { None => 1, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { Ok(1) | Err(_) => 1, _ => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { Ok(1) | _ => 1 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match r(1) { Ok(x) => x, Err(fault) => match fault.code { .Refused => 1, _ => 2 } })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let _ = r(1)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let _a = r(1)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ for _ in [r(1)] { dbg(1) }
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ for a in [r(1)] { dbg(1) }
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let (a, b) = (r(1), 2)\n dbg(b)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let (_, b) = (r(1), 2)\n dbg(b)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let (_a, b) = (r(1), 2)\n dbg(b)
@@ dbg(match Some(3) { Some(_) => _, None => 0 })
@@ dbg(match 3 { _ => _ })
@@ dbg(for v in [7] { _ })
@@ let _ = 5\n dbg(_)
@@ let (_, b) = (1, 2)\n dbg(b)\n dbg(_)
@@ for _ in 0..2 { dbg(_) }
@@ let _a = _.len()
let _ = 5 @@ dbg(_)
fn f(_: Int) -> Int { 1 } @@ dbg(f(1))
fn f(_: Int) -> Int { _ } @@ dbg(f(1))
fn f(a: Result<Int>) -> Int { 1 } @@ dbg(f(Ok(1)))
fn f(_a: Result<Int>) -> Int { 1 } @@ dbg(f(Ok(1)))
fn f(a: List<Result<Int>>) -> Int { a.len() } @@ dbg(f([Ok(1)]))
fn f(a: List<Result<Int>>) -> Int { a.reversed().len() } @@ dbg(f([Ok(1)]))
@@ let _a = circle(radius: 4mm)?.extrude(5mm)?
@@ let _a = extrude(circle(radius: 4mm)?, 5mm)?
@@ dbg(0.ratio)
@@ let count = 2\n dbg(div(7, count))
@@ let count = 2\n dbg(div(count, 7))
@@ let count = 2\n dbg(7.div(count))
@@ let by = 2\n dbg(div(7, by))
@@ let by = 2\n dbg(div(by, 7))
@@ let a = 2\n dbg(max(7, a))
@@ let low = 2\n dbg(clamp(low, 7, 9))
@@ let low = 2\n dbg(clamp(7, low, 9))
@@ let x = 2\n dbg(clamp(1, x, 9))
let a = 2 @@ dbg(min(3mm, 2mm))
fn f(a: Int, b: Length) -> Length { b * a } @@ let a = 2\n dbg(f(3mm, a))
fn f(a: Int, b: Int) -> Int { b - a } @@ let a = 2\n dbg(f(3, a))
fn f(a: Int, b: Int) -> Int { b - a } @@ let b = 2\n dbg(f(b, 3))
fn f(a: Int, b: Int) -> Int { b - a } @@ let a = 2\n dbg(f(a, 3))
fn f(a: Int, b: Int) -> Int { b - a } @@ let a = 2\n dbg(f(b: 3, a))
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ if width > 90mm { dbg(r(0)?) }
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = [r(0), r(1)]\n dbg(a[1]?)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = [r(0), r(1), r(0)]\n dbg(a[1]?)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ for i in 0..3 { let a = [r(-1), r(1)]\n dbg(a[1]?) }
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let _a = r(0)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = [r(0), r(1)]\n for one in a { dbg(match one { Ok(x) => x, Err(_) => 0 }) }
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = r(0)\n if width > 90mm { dbg(a?) }
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = r(0)\n dbg(match a { Ok(x) => x, Err(e) => 7 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = Some(r(0))\n dbg(match a { Some(Ok(x)) => x, Some(Err(_)) => 5, None => 3 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = [None.ok_or("no"), Ok(1)]\n dbg(a[1]?)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = [Err(fault("no")), Ok(1)]\n dbg(a[1]?)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let f = fault("no")\n dbg(f.reason())
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = [ensure(width > 90mm, "no"), ensure(true, "yes")]\n a[1]?
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let a = (r(0), 1)\n let (b, c) = a\n dbg(c)\n if c > 1 { dbg(b?) }
/// n\ninput n: Int = dbg(3) in 1..=9 @@ dbg(n)
/// n\ninput n: Int = 3 in dbg(1)..=9 @@ dbg(n)
fn f() -> Int { dbg(3) }\n/// n\ninput n: Int = f() in 1..=9 @@ dbg(n)
@@ dbg(for i in 0..12 { i })
@@ dbg(for i in 0..13 { i })
@@ dbg([for i in 0..13 { i }])
@@ dbg("{\"abcdefghijklmn\".chars().len()}")
@@ dbg(2.is_some())
@@ dbg((3mm).or(2mm))
@@ dbg(3.len())
@@ dbg(3.first())
@@ dbg("a".sin())
@@ dbg("a".round())
@@ dbg([1].upper())
@@ dbg(cos(0.5turn + 0.1turn) * 1e9)
@@ dbg([5mm].ratio)
@@ dbg(5mm.ratio())
@@ dbg(ratio(5mm))
@@ dbg([5mm].center)
@@ dbg(5mm.volume())
@@ let _a = extrude(5mm, circle(radius: 4mm)?)?
@@ let a = box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?\n let _c = moved((1mm, 0mm, 0mm), a)?
@@ let _a = polar(30deg, 5mm)
@@ let _a = part(box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?, "a")?
@@ let a = part("a", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?\n let _b = volume_at_most(9cm3, a)?
@@ let _a = extrude(5mm, drawing: circle(radius: 4mm)?)?
@@ let _a = circle(4mm)?
@@ let radius = 4mm\n let _a = circle(radius)?
@@ let a = box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?\n let b = box(width: 2mm, depth: 2mm, height: 9mm, center: (0mm, 0mm, 0mm))?\n let _c = cut(a, b)?
@@ let a = box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?\n let b = box(width: 2mm, depth: 2mm, height: 9mm, center: (0mm, 0mm, 0mm))?\n let _c = a.cut(b)?
@@ let a = box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?\n let tool = box(width: 2mm, depth: 2mm, height: 9mm, center: (0mm, 0mm, 0mm))?\n let _c = cut(tool, a)?
@@ let a = box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?\n let _c = a.moved((1mm, 0mm, 0mm))?
@@ let a = box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?\n let _c = a.moved(turn(30deg, around: Z))?
@@ let a = box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?\n let _c = a.moved(turn(30deg, Z))?
@@ let a = box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?\n let _c = a.moved(turn(Z, 30deg))?
@@ let _a = rectangle(20mm, 10mm)?
@@ let _a = rectangle(width: 20mm, 10mm)?
@@ let _a = rounded_rectangle(20mm, 10mm, 2mm)?
@@ let _a = rgb(255, 80, 0)
@@ let _a = rgb(red: 255, 80, 0)
@@ let _a = rgb(green: 255, 80, 0)
@@ let _a = rgb(255, blue: 80, 0)
@@ let _a = regular(6, 7mm)?
@@ let _a = regular(7mm, 6)?
@@ let _a = regular(sides: 6, 7mm)?
@@ let _a = polar(5mm, 30deg)
@@ let _a = polar(0, 5mm)
@@ let _a = polar(5mm, 0)
@@ let _a = polar(0, 0)
@@ let _a = distance_to((0mm, 0mm), (3mm, 4mm))
@@ let _a = (0mm, 0mm).distance_to((3mm, 4mm))
@@ let _a = distance_to((0mm, 0mm, 0mm), (3mm, 4mm, 0mm))
@@ let to = (0mm, 0mm)\n let _a = distance_to(to, (3mm, 4mm))
@@ let _a = part("a", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?
@@ let _a = part("a", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?, 1)?
@@ let _a = part("a", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?, turn(180deg, around: X))?
@@ let a = part("a", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?\n let _b = volume_at_most(a, 9cm3)?
@@ let a = part("a", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?\n let _b = mass_at_most(a, 9g, 1.24g/cm3)?
@@ let a = part("a", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?\n let _b = mass_at_most(a, 1.24g/cm3, 9g)?
@@ let a = part("a", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?\n let _b = mass_at_most(a, 0, 0)?
@@ let _a = shift((1mm, 0mm, 0mm))
@@ let _a = mirror(GROUND)
@@ let _a = X.angle_to(Y)
@@ let _a = angle_to(X, Y)
@@ let _a = cylinder_along((0mm, 0mm, 0mm), (0mm, 0mm, 5mm), 2mm)?
@@ let _a = cylinder_along(from: (0mm, 0mm, 0mm), to: (0mm, 0mm, 5mm), 2mm)?
@@ let _a = circle(radius: 4mm)?.drawing().extrude(5mm, GROUND)?
@@ let _a = circle(radius: 4mm)?.extrude(GROUND, 5mm)?
struct P { a: Number, b: Int } @@ dbg(P(1, 2).b)
struct P { a: Number, b: Int } @@ dbg(P(a: 1, 2).b)
struct P { a: Number, b: Int } @@ dbg(P(1.5, 2).b)
struct P { a: Number, b: Length } @@ dbg(P(1, 0).b)
struct P { a: Option<Length>, b: Length } @@ dbg(P(1mm, 2mm).b)
struct P { a: Option<Length>, b: Length } @@ dbg(P(a: 1mm, 2mm).b)
struct P { a: Option<Length>, b: Length } @@ dbg(P(b: 1mm, 2mm).b)
struct P { a: Int, b: Option<Length>, c: Length } @@ dbg(P(1, 2mm).c)
struct P { a: Int, b: Option<Length>, c: Length } @@ dbg(P(1, 2mm, 3mm).c)
fn f(a: Int, b: Number, c: Length) -> Length { c * b * a } @@ dbg(f(1, 2, 3mm))
fn f(a: Int, b: Number, c: Length) -> Length { c * b * a } @@ dbg(f(1, 2.5, 3mm))
fn f(a: Int, b: Number, c: Length) -> Length { c * b * a } @@ dbg(f(2.5, 1, 3mm))
fn f(a: Int, b: Angle, c: Length) -> Length { c * b.radians() * a } @@ dbg(f(1, 0, 3mm))
fn f(a: Int, b: Angle, c: Length) -> Length { c * b.radians() * a } @@ dbg(f(1, 3mm, 0))
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nenum E { A(v: Result<Int>), B }\nfn look(e: E) -> Int { match e { .A(v) => match v { Ok(n) => n, Err(_) => 3 }, .B => 1 } } @@ dbg(look(E.A(r(1))))\n dbg(match E.A(r(0)) { .B => 1, .A => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nenum E { A(v: Result<Int>), B } @@ dbg(match E.A(r(1)) { .B => 1, .A => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ dbg(match Some(r(1)) { None => 1, Some => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nenum E { A(v: Result<Int>, w: Int), B } @@ dbg(match E.A(v: r(0), w: 2) { .B => 1, .A(v: Err(_), ..) => 3, .A(w: w, ..) => w })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nenum E { A(v: Result<Int>, w: Int), B } @@ dbg(match Some(E.A(v: r(1), w: 2)) { Some(.B) => 1, Some(.A(w: w, ..)) => w, None => 3 })
enum E { A(n: Int, _v: Result<Int>), B } @@ dbg(match E.A(n: 1, _v: Err(fault("x"))) { .A(n, ..) => n, .B => 2 })
enum E { A(n: Int, _v: Result<Int>), B } @@ dbg(match E.A(n: 1, _v: Err(fault("x"))) { .A(n, _v: _) => n, .B => 2 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let _x = r(0)\n dbg(1)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ for _x in [r(0)] { dbg(1) }
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nfn f(_x: Result<Int>) -> Int { 1 } @@ dbg(f(r(0)))
fn f() -> Int { g() }\nfn g() -> Int { dbg(3) }\n/// n\ninput n: Int = f() in 1..=9 @@ dbg(n)
fn f() -> Int { dbg(2) }\n/// n\ninput n: Int = 2 in 1..=f() @@ dbg(n)
fn f(x: Int) -> Int { dbg(x) }\n/// n\ninput n: Int = 2 in 1..=9 @@ dbg(f(n))
fn _() -> Int { 1 } @@ dbg(1)
struct R { _: Int, b: Int } @@ dbg(1)
/// n\ninput _: Int = 3 in 1..=4 @@ dbg(1)
@@ dbg(for v in 0..3 with _ = 2 { v })
@@ dbg([1].Some())
@@ dbg([1].Foo)
@@ dbg(1.dbg)
@@ dbg(rectangle(width: 60mm, height: 40mm)?.extrude_shaped(20mm, back: 1mm)?.has_solid)
@@ let _s = compression_spring(wire: 2mm, coil: 16mm, turns: 5, rise: .Length(40mm))?
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let _ = r(0)\n dbg(1)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let (_, b) = (r(0), 2)\n dbg(b)
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ for _ in [r(0)] { dbg(1) }
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nfn f(_: Result<Int>) -> Int { 1 } @@ dbg(f(r(0)))
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nfn two(x: Int) -> Result<Int> { let all = [r(0), r(1)]\n ensure(x > 5, "less")?\n all[x]? } @@ dbg(match two(1) { Ok(n) => n, Err(_) => 7 })
fn r(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nfn two(x: Int) -> Result<Int> { let all = [r(0), r(1)]\n ensure(x > 0, "less")?\n all[x]? } @@ dbg(match two(1) { Ok(n) => n, Err(_) => 7 })
@@ let _ = ensure(false, "no")
@@ let _fits = ensure(false, "no")
@@ let a = ensure(false, "no")\n a?
@@ for _ in [ensure(false, "no")] { dbg(1) }
@@ let (_, b) = (ensure(false, "no"), 2)\n dbg(b)
@@ let all = [ensure(false, "first"), ensure(true, "second")]\n all[1]?
@@ let all = [ensure(false, "first"), ensure(false, "second"), ensure(true, "third")]\n all[2]?
@@ match ensure(false, "no") { Ok(_) => {}, Err(_) => {} }
@@ match ensure(false, "no") { Ok(_) => {}, Err(_why) => {} }
@@ let all = [ensure(false, "no"), ensure(true, "yes")]\n ensure(false, "end")?\n all[1]?
fn all_of(x: Int) -> Result<()> { ensure(x > 0, "small")?\n ensure(x < 9, "large") } @@ let _ = all_of(0)
fn all_of(x: Int) -> Result<()> { ensure(x > 0, "small")?\n ensure(x < 9, "large") } @@ let _ = all_of(9)
fn all_of(x: Int) -> Result<()> { ensure(x > 0, "small")?\n ensure(x < 9, "large") } @@ let _no = all_of(9)
fn all_of(x: Int) -> Result<()> { ensure(x > 0, "small")?\n ensure(x < 9, "large") } @@ let all = [all_of(0), all_of(1), all_of(9)]\n all[1]?
fn of(x: Int) -> Result<Int> { let _ = ensure(x > 0, "small")\n x } @@ dbg(of(0)?)
fn of(x: Int) -> Result<Int> { let _ = ensure(x > 0, "small")\n ensure(x > 1, "less")?\n x } @@ dbg(match of(0) { Ok(n) => n, Err(_) => 7 })
fn of(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x } @@ let _ = of(0)\n let _ = ensure(false, "no")
fn of(x: Int) -> Result<Int> { ensure(x > 0, "small")?\n x }\nfn check(x: Int) -> Result<()> { let _n = of(x)?\n {} } @@ let _ = check(0)
fn of(x: Int) -> Result<Int> { let all = [ensure(x > 0, "small"), ensure(x > 1, "less")]\n match all[0] { Ok(_) => 1, Err(why) => return Err(why) } } @@ let _ = of(0)
struct S { fits: Result<()>, size: Int } @@ let s = S(fits: ensure(false, "no"), size: 2)\n dbg(s.size)\n if s.size > 3 { s.fits? }
struct S { _fits: Result<()>, size: Int } @@ let s = S(_fits: ensure(false, "no"), size: 2)\n dbg(s.size)
fn f(_: Result<()>) -> Int { 1 } @@ dbg(f(ensure(false, "no")))
fn f(_fits: Result<()>) -> Int { 1 } @@ dbg(f(ensure(false, "no")))
@@ let _ = dbg(ensure(false, "no"))
@@ let v: Volume = dbg(0)\n dbg(v)
@@ let v: Volume = dbg({ 0 })\n dbg(v)
@@ let v: Volume = dbg(if 1 < 2 { 0 } else { 0 })\n dbg(v)
@@ let v: Volume = dbg(match 1 { _ => 0 })\n dbg(v)
@@ let v: Volume = match 1 { _ => dbg(0) }\n dbg(v)
@@ let v: Volume = dbg(dbg(0))\n dbg(v)
@@ let v: Volume = [1mm3, dbg(0)][1]\n dbg(v)
@@ let v: Option<Volume> = dbg(0)\n dbg(v)
@@ let v: Option<Option<Length>> = dbg(0)\n dbg(v)
@@ let v = dbg(0)\n dbg(v)
@@ let v: Option<Int> = dbg(3)\n dbg(v)
@@ let v: Option<Int> = dbg(if 1 < 2 { 3 } else { 4 })\n dbg(v)
@@ let v: Option<Int> = dbg(match 1 { _ => 3 })\n dbg(v)
@@ let v: Option<Int> = dbg(Some(3))\n dbg(v)
@@ let v: Option<Int> = dbg(if 1 < 2 { Some(3) } else { None })\n dbg(v)
fn f(v: Option<Length>) -> Length { v.or(1mm) } @@ dbg(f(dbg(3mm)))
fn f(v: Volume) -> Volume { v } @@ dbg(f(dbg(0)))
fn f() -> Volume { dbg(0) } @@ dbg(f())
@@ let p = (1mm, 2mm)\n dbg(p.width)
@@ let q = circle(radius: 4mm)\n q.nothing_like_it()
@@ let a = .sliding
@@ if width > 90mm { ensure(false, "no")? }\n let _ = ensure(false, "after")\n let _ = ensure(false, "and")
fn two(x: Int) -> Result<Int> { let all = [ensure(false, "a"), Ok(())]\n all[1]?\n x } @@ dbg(two(1)?)
@@ let all = [Err(fault("no")), ensure(true, "yes")]\n all[1]?
@@ let x = 1\n for i in 0..3 { let x = x + i }\n dbg(x)
fn f(x: Int) -> Int { for i in 0..3 { let x = x + i }\n x } @@ dbg(f(1))
@@ let x = 1\n for i in 0..3 { if i > 0 { let x = x + i } }\n dbg(x)
@@ let x = 1\n for i in 0..3 { let x = x + i\n dbg(x) }\n dbg(x)
@@ let x = 1\n for i in 0..3 { let _x = x + i }\n dbg(x)
@@ for i in 0..3 { let y = i + 1 }
@@ let x = 1\n for x in 0..3 { dbg(1) }\n dbg(x)
@@ let x = 1\n let z = for i in 0..3 with x = x { x + i }\n dbg(z)
@@ let x = 1\n for i in 0..3 { let x = i\n dbg(x)\n let x = x + 1 }\n dbg(x)
@@ for i in 0..3 { let width = width + i * 1mm }\n dbg(width)
@@ let x = 1\n for i in { let x = 2\n [0, 1] } { dbg(i) }\n dbg(x)
@@ let x = 1\n let y = for i in 0..2 with w = { let x = 2\n 0 } { w + i }\n dbg(x + y)
"#;

/// Items and the steps of `build`, with the design at their end
pub(super) const BUILDS: &str = r#"
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?, volume_at_least(a, 1mm3)?]\n design(parts: [a], requirements: all)
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?, volume_at_least(a, 1mm3)?]\n design(parts: [a], requirements: [all[0]])
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?, volume_at_least(a, 1mm3)?]\n design(parts: [a], requirements: [all[1]])
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?]\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let _all = [volume_at_most(a, 9cm3)?]\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n volume_at_most(a, 9cm3)?\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let limit = volume_at_most(a, 9cm3)?\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let limit = volume_at_most(a, 9cm3)\n design(parts: [a], requirements: [limit?])
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?]\n dbg(all.len())\n design(parts: [a], requirements: all)
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?]\n dbg(all.is_empty())\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let all = Some(volume_at_most(a, 9cm3)?)\n dbg(all.is_some())\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let one = Some(volume_at_most(a, 9cm3)?)\n design(parts: [a], requirements: match one { Some(own) => [own], None => [] })
@@ let a = part("a", solid(9mm)?)?\n let one = Some(volume_at_most(a, 9cm3)?)\n dbg(match one { None => 1, _ => 2 })\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let one = Some(volume_at_most(a, 9cm3)?)\n dbg(match one { None => 1, Some(_own) => 2 })\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let one = Some(volume_at_most(a, 9cm3)?)\n dbg(match one { None => 1, _own => 2 })\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let one = volume_at_most(a, 9cm3)?\n let two = volume_at_most(a, 8cm3)?\n design(parts: [a], requirements: [if width > 1mm { one } else { two }])
@@ let a = part("a", solid(9mm)?)?\n let one = volume_at_most(a, 9cm3)?\n let two = volume_at_most(a, 8cm3)?\n design(parts: [a], requirements: [if width > 1mm { two } else { one }])
@@ let a = part("a", solid(9mm)?)?\n let one = volume_at_most(a, 9cm3)?\n let two = volume_at_most(a, 9cm3)?\n design(parts: [a], requirements: [if width > 1mm { two } else { one }])
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let all = [volume_at_most(a, 9cm3)?, volume_at_most(b, 9cm3)?]\n design(parts: [a], requirements: [all[0]])
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let all = [volume_at_most(a, 9cm3)?, volume_at_most(b, 9cm3)?]\n design(parts: [a, b], requirements: [all[0]])
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let fits = [clearance(a, b, 0.2mm)?]\n design(parts: [a, b], fits)
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let fits = [clearance(a, b, 0.2mm)?]\n design(parts: [a, b])
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let _fits = [clearance(a, b, 0.2mm)?]\n design(parts: [a, b])
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let fits = [clearance(a, b, 0.2mm)?, clearance(a, b, 0.3mm)?]\n design(parts: [a, b], fits: [fits[0]])
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let fits = [clearance(a, b, 0.2mm)?, clearance(b, a, 0.2mm)?]\n design(parts: [a, b], fits: [fits[0]])
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let fits = [clearance(a, b, 0.2mm)?]\n design(parts: [a], fits: if width > 1mm { [] } else { fits })
struct Lid { part: Part, limits: List<Requirement> }\nfn lid() -> Result<Lid> { let own = part("lid", solid(9mm)?)?\n Lid(part: own, limits: [volume_at_most(own, 9cm3)?]) } @@ let lid = lid()?\n design(parts: [lid.part], requirements: lid.limits)
struct Lid { part: Part, limits: List<Requirement> }\nfn lid() -> Result<Lid> { let own = part("lid", solid(9mm)?)?\n Lid(part: own, limits: [volume_at_most(own, 9cm3)?]) } @@ let lid = lid()?\n design(parts: [lid.part])
struct Lid { part: Part, _limits: List<Requirement> }\nfn lid() -> Result<Lid> { let own = part("lid", solid(9mm)?)?\n Lid(part: own, _limits: [volume_at_most(own, 9cm3)?]) } @@ let lid = lid()?\n design(parts: [lid.part])
struct Lid { part: Part, limits: List<Requirement> }\nfn lid() -> Result<Lid> { let own = part("lid", solid(9mm)?)?\n Lid(part: own, limits: [volume_at_most(own, 9cm3)?]) } @@ let lids = [lid()?, lid()?]\n design(parts: [lids[0].part], requirements: lids[0].limits)
struct Lid { part: Part, limits: List<Requirement> }\nfn lid(size: Length) -> Result<Lid> { let own = part("lid", solid(size)?)?\n Lid(part: own, limits: [volume_at_most(own, 9cm3)?]) } @@ let lids = [lid(9mm)?, lid(8mm)?]\n design(parts: [lids[0].part], requirements: lids[0].limits)
struct Lid { part: Part, limits: List<Requirement> }\nfn lid(size: Length) -> Result<Lid> { let own = part("lid", solid(size)?)?\n Lid(part: own, limits: [volume_at_most(own, 9cm3)?]) } @@ let lids = [lid(9mm)?, lid(8mm)?]\n design(parts: [lids[0].part], requirements: lids[1].limits)
struct Lid { part: Part, limits: List<Requirement> }\nfn lid(size: Length) -> Result<Lid> { let own = part("lid", solid(size)?)?\n Lid(part: own, limits: [volume_at_most(own, 9cm3)?]) } @@ let last = for size in [9mm, 8mm, 7mm] with own = lid(5mm)? { lid(size)? }\n design(parts: [last.part], requirements: last.limits)
fn limits(own: Part) -> Result<List<Requirement>> { [volume_at_most(own, 9cm3)?, volume_at_least(own, 1mm3)?] } @@ let a = part("a", solid(9mm)?)?\n design(parts: [a], requirements: limits(a)?)
fn limits(own: Part) -> Result<List<Requirement>> { [volume_at_most(own, 9cm3)?, volume_at_least(own, 1mm3)?] } @@ let a = part("a", solid(9mm)?)?\n design(parts: [a], requirements: [limits(a)?[0], volume_at_least(a, 1mm3)?])
fn limits(own: Part) -> Result<List<Requirement>> { [volume_at_most(own, 9cm3)?, volume_at_least(own, 1mm3)?] } @@ let a = part("a", solid(9mm)?)?\n design(parts: [a], requirements: [limits(a)?.first().ok_or("none")?])
fn drop(_all: List<Requirement>) -> Int { 1 } @@ let a = part("a", solid(9mm)?)?\n dbg(drop([volume_at_most(a, 9cm3)?]))\n design(parts: [a])
fn drop(all: List<Requirement>) -> Int { 1 } @@ let a = part("a", solid(9mm)?)?\n dbg(drop([volume_at_most(a, 9cm3)?]))\n design(parts: [a])
fn drop(all: List<Requirement>) -> Int { all.len() } @@ let a = part("a", solid(9mm)?)?\n dbg(drop([volume_at_most(a, 9cm3)?]))\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let first = design(parts: [a], requirements: [volume_at_most(a, 9cm3)?])?\n dbg(1)\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let first = design(parts: [a], requirements: [volume_at_most(a, 9cm3)?])\n match first { Ok(own) => own, Err(_) => design(parts: [a])? }
@@ let a = part("a", solid(9mm)?)?\n let first = design(parts: [a, a], requirements: [volume_at_most(a, 9cm3)?])\n match first { Ok(own) => own, Err(_) => design(parts: [a])? }
@@ let a = part("a", solid(9mm)?)?\n let limit = volume_at_most(a, 9cm3)?\n let first = design(parts: [a, a], requirements: [limit])\n match first { Ok(own) => own, Err(_) => design(parts: [a], requirements: [limit])? }
@@ let a = part("a", solid(9mm)?)?\n dbg(volume_at_most(a, 9cm3)?)\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let all = for size in [9cm3, 8cm3] { volume_at_most(a, size)? }\n design(parts: [a], requirements: all)
@@ let a = part("a", solid(9mm)?)?\n for size in [9cm3, 8cm3] { let _one = volume_at_most(a, size)? }\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n for _one in [volume_at_most(a, 9cm3)?] { dbg(1) }\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n for one in [volume_at_most(a, 9cm3)?] { dbg(1) }\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let (_one, two) = (volume_at_most(a, 9cm3)?, 2)\n dbg(two)\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let b = part("a", solid(9mm)?)?\n let all = [volume_at_most(b, 9cm3)?]\n design(parts: [a], requirements: if width > 1mm { [] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let b = part("a", solid(8mm)?)?\n let all = [volume_at_most(b, 9cm3)?]\n design(parts: [a], requirements: if width > 1mm { [] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let all = [mass_at_most(a, 9kg, density: 1.24g/cm3)?, mass_at_most(a, 9kg, density: 1.3g/cm3)?]\n design(parts: [a], requirements: [all[0]])
@@ let a = part("a", solid(9mm)?)?\n let all = [fits_in(a, (99mm, 99mm, 99mm))?, fits_in(a, (98mm, 99mm, 99mm))?]\n design(parts: [a], requirements: [all[0]])
let limits = 9cm3 @@ let a = part("a", solid(9mm)?)?\n design(parts: [a], requirements: [volume_at_most(a, limit: limits)?])
@@ let a = part("a", solid(9mm)?)?\n if width > 90mm { return design(parts: [a], requirements: [volume_at_most(a, 9cm3)?]) }\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?]\n if width > 1mm { return design(parts: [a]) }\n design(parts: [a], requirements: all)
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?, volume_at_most(a, 8cm3)?]\n let _rest = all[1]\n design(parts: [a], requirements: [all[0]])
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?]\n let _again = all\n design(parts: [a], requirements: all)
@@ let a = part("a", solid(9mm)?)?\n let _ = volume_at_most(a, 9cm3)?\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let one = Some(volume_at_most(a, 9cm3)?)\n dbg(match one { None => 1, Some(_) => 2 })\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let (_, two) = (volume_at_most(a, 9cm3)?, 2)\n dbg(two)\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n for _ in [volume_at_most(a, 9cm3)?] { dbg(1) }\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n for _own in [volume_at_most(a, 9cm3)?] { dbg(1) }\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n for (_, n) in [(volume_at_most(a, 9cm3)?, 2)] { dbg(n) }\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n for (_own, n) in [(volume_at_most(a, 9cm3)?, 2)] { dbg(n) }\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n dbg(match Some((volume_at_most(a, 9cm3)?, 2)) { Some((_, n)) => n, None => 1 })\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n dbg(match Some((volume_at_most(a, 9cm3)?, 2)) { Some((_own, n)) => n, None => 1 })\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let _ = volume_at_most(a, 9cm3)?\n design(parts: [a], requirements: [volume_at_most(a, 9cm3)?])
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?]\n let _ = all\n design(parts: [a], requirements: all)
enum Way { Held(light: Requirement, count: Int), Free } @@ let a = part("a", solid(9mm)?)?\n dbg(match Way.Held(light: volume_at_most(a, 9cm3)?, count: 2) { .Held(light: _, count) => count, .Free => 1 })\n design(parts: [a])
enum Way { Held(light: Requirement, count: Int), Free } @@ let a = part("a", solid(9mm)?)?\n dbg(match Way.Held(light: volume_at_most(a, 9cm3)?, count: 2) { .Held(light: _light, ..) => 2, .Free => 1 })\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let all = [volume_at_most(a, 9cm3)?, volume_at_most(b, 9cm3)?]\n design(parts: [a], requirements: all)
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?)?\n let one = design(parts: [a], requirements: [volume_at_most(b, 9cm3)?])\n dbg(match one { Ok(_) => "ok", Err(why) => "{why.code == .UnknownPart}" })\n design(parts: [a])
enum E { A(v: Requirement, w: Int), B } @@ let a = part("a", solid(9mm)?)?\n dbg(match E.A(v: volume_at_most(a, 9cm3)?, w: 2) { .B => 1, .A(w: w, ..) => w })\n design(parts: [a])
enum E { A(v: Requirement, w: Int), B } @@ let a = part("a", solid(9mm)?)?\n dbg(match E.A(v: volume_at_most(a, 9cm3)?, w: 2) { .B => 1, .A(v: _v, ..) => 2 })\n design(parts: [a])
enum E { A(v: Requirement, w: Int), B } @@ let a = part("a", solid(9mm)?)?\n dbg(match E.A(v: volume_at_most(a, 9cm3)?, w: 2) { .B => 1, .A => 2 })\n design(parts: [a])
enum E { A(v: Requirement, w: Int), B } @@ let a = part("a", solid(9mm)?)?\n dbg(match E.A(v: volume_at_most(a, 9cm3)?, w: 2) { .B => 1, _ => 2 })\n design(parts: [a])
enum E { A(v: Requirement), B } @@ let a = part("a", solid(9mm)?)?\n dbg(match E.B { .B => 1, _e => 2 })\n design(parts: [a])
enum E { A(v: Option<Requirement>, w: Int), B } @@ let a = part("a", solid(9mm)?)?\n dbg(match E.A(v: None, w: 1) { .B => 1, .A(v: None, ..) => 2, .A(w: w, ..) => w })\n design(parts: [a])
enum E { A(v: Option<Requirement>, w: Int), B } @@ let a = part("a", solid(9mm)?)?\n dbg(match E.A(v: None, w: 1) { .B => 1, .A(v: Some(_x), ..) => 2, .A(w: w, ..) => w })\n design(parts: [a])
enum E { A(n: Int, _v: Requirement), B } @@ let a = part("a", solid(9mm)?)?\n dbg(match E.A(n: 1, _v: volume_at_most(a, 9cm3)?) { .A(n, ..) => n, .B => 2 })\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n dbg(match Some(volume_at_most(a, 9cm3)?) { None => 1, Some => 2 })\n design(parts: [a])
fn within_limit(a: Part, limit: Volume) -> Result<Design> { let one = volume_at_most(a, limit)?\n ensure(limit > 5cm3, "too small")?\n design(parts: [a], requirements: [one]) } @@ let a = part("a", solid(9mm)?)?\n match within_limit(a, 1cm3) { Ok(own) => own, Err(_) => within_limit(a, 9cm3)? }
fn within_limit(a: Part, limit: Volume) -> Result<Design> { let one = volume_at_most(a, limit)?\n ensure(limit > 5cm3, "too small")?\n design(parts: [a], requirements: [one]) } @@ let a = part("a", solid(9mm)?)?\n let own = volume_at_most(a, 8cm3)?\n match within_limit(a, 1cm3) { Ok(own) => own, Err(_) => design(parts: [a], requirements: if width > 1mm { [] } else { [own] })? }
fn within_limit(a: Part, limit: Volume) -> Result<Design> { let one = volume_at_most(a, limit)?\n ensure(limit > 5cm3, "too small")?\n design(parts: [a], requirements: [one]) } @@ let a = part("a", solid(9mm)?)?\n match within_limit(a, 7cm3) { Ok(_) => within_limit(a, 9cm3)?, Err(_) => within_limit(a, 8cm3)? }
fn made(size: Length) -> Result<Design> { ensure(size > 5mm, "small")?\n design(parts: [part("a", solid(size)?)?]) } @@ let tries = [made(4mm), made(9mm)]\n tries[1]?
enum E { A(v: Requirement, w: Int), B } @@ let a = part("a", solid(9mm)?)?\n let one = volume_at_most(a, 9cm3)?\n dbg(match E.A(v: one, w: 2) { .B => 1, .A(w: w, ..) => w })\n design(parts: [a], requirements: [one])
enum E { A(v: Requirement, w: Int), B } @@ let a = part("a", solid(9mm)?)?\n let one = volume_at_most(a, 9cm3)?\n dbg(match E.A(v: one, w: 2) { .B => 1, .A => 2 })\n design(parts: [a], requirements: [one])
@@ let a = part("a", solid(9mm)?)?\n let all = [volume_at_most(a, 9cm3)?]\n let _ = ensure(false, "no")\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let _ = ensure(false, "no")\n design(parts: [a, a])
@@ let _ = ensure(false, "no")\n Err(fault("end"))
@@ let all = [ensure(false, "first"), None.ok_or("second"), Ok(())]\n all[2]?\n design(parts: [part("a", solid(9mm)?)?])
@@ let all = [ensure(false, "first"), ensure(false, "second")]\n all[1]?\n design(parts: [part("a", solid(9mm)?)?])
fn made(size: Length) -> Result<Design> { let all = [ensure(size > 5mm, "small"), ensure(true, "yes")]\n all[1]?\n design(parts: [part("a", solid(size)?)?]) } @@ match made(4mm) { Ok(own) => own, Err(_) => made(9mm)? }
@@ let a = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n let all = [volume_at_most(early, 9cm3)?]\n design(parts: [a], requirements: if width > 1mm { [volume_at_most(a, 5cm3)?] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n let all = [volume_at_least(early, 1mm3)?]\n design(parts: [a], requirements: if width > 1mm { [volume_at_most(a, 5cm3)?] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n let all = [volume_at_most(early, 9cm3)?, fits_in(early, (90mm, 90mm, 90mm))?]\n design(parts: [a], requirements: if width > 1mm { [volume_at_most(a, 5cm3)?] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n let _limit = volume_at_most(early, 9cm3)?\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n let _ = volume_at_most(early, 9cm3)?\n design(parts: [a])
@@ let a = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n let one = volume_at_most(early, 9cm3)?\n design(parts: [a], requirements: [one])
@@ let a = part("a", solid(9mm)?)?\n let other = part("b", solid(8mm)?)?\n let all = [volume_at_most(other, 9cm3)?]\n design(parts: [a], requirements: if width > 1mm { [] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n let all = [volume_at_most(early, 9cm3)?, volume_at_most(early, 8cm3)?]\n design(parts: [a], requirements: if width > 1mm { [volume_at_most(a, 8cm3)?] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let limits = [volume_at_most(a, 9cm3)?, volume_at_most(a, 8cm3)?]\n design(parts: [a], requirements: [limits[0]])
@@ let sizes = for size in [7mm, 8mm, 9mm] { let own = part("a", solid(size)?)?\n (own, volume_at_most(own, 9cm3)?) }\n let (own, limit) = sizes[2]\n design(parts: [own], requirements: [limit])
@@ let sizes = for size in [7mm, 8mm, 9mm] { let own = part("a", solid(size)?)?\n (own, volume_at_most(own, 9cm3)?) }\n let (own, _) = sizes[2]\n design(parts: [own])
@@ let sizes = for size in [7mm, 8mm, 9mm] { let own = part("a", solid(size)?)?\n (own, if size > 7mm { [volume_at_most(own, 9cm3)?] } else { [volume_at_most(own, 9cm3)?, fits_in(own, (90mm, 90mm, 90mm))?] }) }\n let (own, limits) = sizes[2]\n design(parts: [own], requirements: limits)
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let early = part("a", solid(7mm)?)?\n let all = [clearance(early, b, gap: 1mm)?]\n design(parts: [a, b], fits: if width > 1mm { [clearance(a, b, gap: 2mm)?] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let early = part("a", solid(7mm)?)?\n let all = [clearance(early, b, gap: 1mm)?]\n design(parts: [a, b], fits: if width > 1mm { [clearance(b, a, gap: 2mm)?] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let early = part("a", solid(7mm)?)?\n let all = [clearance(early, b, gap: 1mm)?]\n design(parts: [a, b], fits: if width > 1mm { [] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let early = part("a", solid(7mm)?)?\n let b = part("b", solid(8mm)?.moved((40mm, 0mm, 0mm))?)?\n let all = [clearance(early, b, gap: 1mm)?]\n design(parts: [a], fits: if width > 1mm { [] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n let first = part("a", solid(7mm)?)?\n let all = [volume_at_most(first, 9cm3)?]\n design(parts: [a], requirements: if width > 1mm { [volume_at_most(early, 5cm3)?] } else { all })
@@ let last = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n design(parts: [last], requirements: [volume_at_most(early, 210mm3)?])
@@ let last = part("a", solid(8mm)?)?\n let early = part("a", solid(9mm)?)?\n design(parts: [last], requirements: [volume_at_most(early, 210mm3)?])
@@ let last = part("a", solid(9mm)?)?\n let early = part("a", solid(8mm)?)?\n design(parts: [last], requirements: [fits_in(early, (8.5mm, 9mm, 9mm))?])
@@ let old_a = part("a", solid(8mm)?)?\n let new_a = part("a", solid(9mm)?)?\n let all = [volume_at_most(old_a, 9cm3)?]\n if width > 25mm { return design(parts: [old_a], requirements: all) }\n design(parts: [new_a])
@@ let old_a = part("a", solid(8mm)?)?\n let new_a = part("a", solid(9mm)?)?\n let all = [volume_at_most(old_a, 9cm3)?]\n if width > 15mm { return design(parts: [old_a], requirements: all) }\n design(parts: [new_a])
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((0mm, 0mm, 5mm))?)?\n let early = part("b", solid(7mm)?.moved((0mm, 0mm, 5mm))?)?\n let all = [rests_on(early, a)?]\n design(parts: [a, b], fits: if width > 1mm { [rests_on(b, a)?] } else { all })
@@ let a = part("a", solid(9mm)?)?\n let b = part("b", solid(8mm)?.moved((0mm, 0mm, 5mm))?)?\n let early = part("b", solid(7mm)?.moved((0mm, 0mm, 5mm))?)?\n let all = [rests_on(early, a)?]\n design(parts: [a, b], fits: if width > 1mm { [rests_on(a, b)?] } else { all })
fn pass() -> Result<()> { let r = ensure(false, "a")\n match r { Ok(_) => Ok(()), Err(_) => r } } @@ let all = [pass(), Ok(())]\n all[1]?\n design(parts: [part("a", solid(9mm)?)?])
fn pass() -> Result<Int> { let r = [ensure(false, "a"), ensure(false, "b")]\n match r[1] { Ok(_) => Ok(0), Err(why) => Err(why) } } @@ let all = [pass(), Ok(1)]\n dbg(all[1]?)\n design(parts: [part("a", solid(9mm)?)?])
"#;

/// Cases that the page leaves open: the reading that the interpreter follows, whether these are items or steps of `build`, and the
/// program. The second evaluator reads the page in another way, so these differ until a sentence in the page decides them
pub(super) const OPEN: &str = r#"
dbg(0) prints 0 when its unit comes from a list neighbor | step | @@ let v: Volume = [dbg(0), 1mm3][0]\n dbg(v)
dbg(0) prints 0 when its unit comes from a binary neighbor | step | @@ let v = dbg(0) + 1mm3\n dbg(v)
"#;

/// A model whose last steps are these
pub(super) fn built(items: &str, steps: &str) -> String {
    format!(
        "//! An example

/// Along x
input width: Length = 20mm in 1mm..=90mm

{items}

fn solid(size: Length) -> Result<Solid> {{
    box(width: size, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))
}}

fn build() -> Result<Design> {{
{steps}
}}
"
    )
}
