//! Programs at the ends of what is allowed, written by hand

mod asks;
mod rules;

use crate::answer::Case;
use crate::sources::{Found, around};

/// Steps of a function that can fail. A line is a program
const STEPS: &str = r#"
let _a = ceil(false)
let _a = sin("a")
let _a = if 1 > 2 { (1, 2) } else { (1, None) }
let _a = if 1 > 2 { (1, Some(2)) } else { (1, None) }
let _a = if 1 > 2 { (1, 2) } else { (1.5, 2) }
let _a = if 1 > 2 { (1, None) } else { (1, Some(2)) }
let _a = match 2 { 1 => (1, Some(2)), 3 => (1, None), _ => (1.5, None) }
let _a = [None, None, Some(1.5)]
let _a = [[], [None], [Some(1)]]
let _a = (1, [])
let _a = [Some(None), Some(Some(1))]
let _a = [Some(1), 2]
let _a = [2, Some(1)]
let _a = [2, None]
let _a = [(0, 0), (1mm, 1mm)]
let _a = [(1mm, 1mm), (0, 0)]
let _a = [Some(0), Some(1mm)]
let _a = [[0], [1mm]]
let _a = [[1], [1.5]]
let _a = [Some(1), Some(1.5)]
let _a = [(1, 2.5), (1.5, 2.5)]
let _a = match 1 { }
let _a: List<Int> = [1, 7 / 2]
let _a: List<Int> = [7 / 2]
let _a: List<Length> = [1mm, 2]
let _a: List<Length> = [1mm, 2kg]
let _a: List<Length> = [2kg, 1mm]
let _a: List<Length> = [2kg, 1kg]
let _a: List<Length> = for i in 0..3 { i * 1kg }
let _a: Option<Length> = Some(1kg)
let _a: (Int, Length) = (1.5, 1mm)
let _a: Length = if 1 > 2 { 1kg } else { 1mm }
let _a: Length = if 1 > 2 { 1kg } else { 2kg }
let _a: Length = match 1 { 1 => 1kg, _ => 2kg }
let _a: List<List<Int>> = [[1.5]]
let _a: Length = { let b = 2kg\n b }
let _a: List<Length> = [if 1 > 2 { 1kg } else { 2kg }]
dbg(1e306t)
dbg(1e303kg)
dbg(1e305g)
for i in 0..=3 { i * i }
let _a = dbg([ensure(true, "no")])
dbg([ensure(true, "no")])
let count = 3\n dbg(1.div(count))\n dbg(div(1, count))\n dbg(div(count, 1))\n dbg(count.div(2))
 let by = 3\n dbg(1.div(by))\n dbg(div(7, by))\n dbg(div(by, 7))
let high = 3\n dbg(clamp(1, 2, high))\n dbg(clamp(high, 1, 5))
dbg(9007199254740992)
dbg(9007199254740993)
dbg(-9007199254740992)
dbg(9007199254740991 + 1)
dbg(9007199254740992 + 1)
dbg(-9007199254740992 - 1)
dbg(-(-9007199254740992))
dbg(94906265 * 94906265)
dbg(94906266 * 94906267)
dbg(3037000500 * 3037000500 * 4)
dbg(9007199254740992 * 9007199254740992 * 9007199254740992)
dbg(-9007199254740992 * 9007199254740992)
dbg([9007199254740992, 1].sum())
dbg([9007199254740992, 1, -1].sum())
dbg(floor(9007199254740992.0))
dbg(floor(9007199254740994.0))
dbg(round(-9007199254740994.0))
dbg(ceil(1e308))
dbg(9007199254740992 + 0.0 == 9007199254740992.0)
dbg(9007199254740992 / 3)
dbg(abs(-9007199254740992))
dbg(9007199254740992.squared())
dbg(1 / 0)
dbg(1.0 / 0.0)
dbg(0 / 0)
dbg(0mm / 0mm)
dbg(1mm / 0)
dbg(1mm / 0mm)
dbg((1mm, 2mm) / 0)
dbg((0mm, 0mm) / 0)
dbg(1 % 0)
dbg(1.5 % 0.0)
dbg(1mm % 0mm)
dbg(1.div(0))
dbg((-7).div(2))
dbg((-7).div(-2))
dbg(7.div(-2))
dbg(-7 % 2)
dbg(-7 % -2)
dbg(7 % -2)
dbg(-7.5 % 2)
dbg(-7.5mm % 2mm)
dbg(-1e-300 % 1.0)
dbg(-1e-300 % 1.0 == 1.0)
dbg((-9007199254740992).div(-1))
dbg(1e308 * 10)
dbg(1e308 + 1e308)
dbg(1e308mm * 10)
dbg(1e200mm * 1e200mm)
dbg(1e-200 * 1e-200 == 0)
dbg((1e308mm, 0mm) * 10)
dbg((1e308mm, 0mm) + (1e308mm, 0mm))
dbg(1e308)
dbg(1e309)
dbg(1e-400 == 0)
dbg(5e-324 == 0)
dbg(5e-324 / 2 == 0)
dbg(2.2250738585072014e-308 / 2 * 2 == 2.2250738585072014e-308)
dbg(0.1 + 0.2 == 0.3)
dbg(0.1 + 0.2 - 0.3 == 5.551115123125783e-17)
dbg((0.1 + 0.2) + 0.3 == 0.1 + (0.2 + 0.3))
dbg([0.1, 0.2, 0.3].sum() == 0.1 + 0.2 + 0.3)
dbg([0.1, 0.2, 0.3].sum() == 0.1 + (0.2 + 0.3))
dbg(0.1cm == 1mm)
dbg(0.3cm == 3mm)
dbg(1in == 25.4mm)
dbg(1.1in == 27.94mm)
dbg(3um == 0.003mm)
dbg(7um == 0.007mm)
dbg(1.24g/cm3 * 1cm3 == 1.24g)
dbg(1kg/m3 == 0.001g/cm3)
dbg(1Nm == 1000Nmm)
dbg(1N * 1m == 1Nm)
dbg(1N / 1mm2 == 1MPa)
dbg(1GPa == 1000MPa)
dbg(1ksi > 6MPa)
dbg(1000psi < 7MPa)
dbg(1kPa == 0.001MPa)
dbg(1turn == 360deg)
dbg(3.141592653589793rad == 180deg)
dbg(1h == 60min)
dbg(1min == 60s)
dbg(1500ms == 1.5s)
dbg(1l == 1000ml)
dbg(1ml == 1cm3)
dbg(1ft == 12in)
dbg(1kg * 1m / 1s / 1s == 1N)
dbg(sin(0deg))
dbg(sin(30deg) == 0.5)
dbg(sin(90deg) == 1)
dbg(sin(180deg) == 0)
dbg(sin(360deg) == 0)
dbg(sin(450deg) == 1)
dbg(sin(-90deg) == -1)
dbg(cos(60deg) == 0.5)
dbg(cos(90deg) == 0)
dbg(cos(-270deg) == 0)
dbg(cos(180deg) == -1)
dbg(tan(45deg) == 1)
dbg(tan(90deg))
dbg(tan(270deg))
dbg(tan(180deg) == 0)
dbg(sin(1e300deg))
dbg(asin(1) == 90deg)
dbg(asin(1.0000000000000002))
dbg(acos(-1) == 180deg)
dbg(acos(2))
dbg(atan(1) == 45deg)
dbg(atan2(1mm, 1mm) == 45deg)
dbg(atan2(0mm, -1mm))
dbg(atan2(0mm, 0mm))
dbg(atan2(-1mm, 0mm))
dbg(radians(180deg) == 3.141592653589793)
dbg(sqrt(2) * sqrt(2) == 2)
dbg(sqrt(-1))
dbg(sqrt(-1mm2))
dbg(sqrt(0mm2))
dbg(sqrt(1mm))
dbg(sqrt(1mm3))
dbg(ln(0))
dbg(ln(-1))
dbg(exp(710))
dbg(exp(-800) == 0)
dbg(pow(0, 0))
dbg(pow(0, -1))
dbg(pow(-8, 1 / 3))
dbg(pow(-2, 3))
dbg(pow(2, 0.5) == sqrt(2))
dbg(pow(2, 1024))
dbg(hypot(3mm, 4mm))
dbg(hypot(1e200, 1e200) > 1e200)
dbg(hypot(1e308, 1e308))
dbg(1e200mm.squared())
dbg(1e200mm.cubed())
dbg(1mm.squared().squared().squared().squared())
dbg(1mm.cubed().cubed())
dbg(1mm.cubed().squared().squared())
dbg(1mm.cubed().squared().squared() * 1mm)
dbg(1 / (1mm.cubed().squared().squared()))
dbg(1mm2.sqrt().sqrt())
dbg(round(0.5))
dbg(round(1.5))
dbg(round(2.5))
dbg(round(-0.5))
dbg(round(-2.5))
dbg(round(0.49999999999999994))
dbg(round(4503599627370497.5))
dbg(floor(-0.5))
dbg(ceil(-0.5))
dbg(floor(-1e-300))
dbg(clamp(5, 3, 1))
dbg(clamp(0, 3, 1))
dbg(clamp(2mm, 1mm, 3mm))
dbg(min(0, 1mm))
dbg(max(0, -1mm))
dbg(min(1, 1.5))
dbg(max(1, 1.0))
dbg(min(-0.0, 0.0))
dbg(1 / min(0.0, -0.0))
dbg(-0.0 == 0.0)
dbg(-0.0 < 0.0)
dbg(abs(-0.0))
dbg([].len())
let xs: List<Int> = []\n dbg(xs.len())\n dbg(xs.first())\n dbg(xs.last())\n dbg(xs.sum())\n dbg(xs.reversed())\n dbg(xs.is_empty())
let xs: List<Int> = []\n dbg(xs[0])
let xs: List<Length> = []\n dbg(xs.sum())
let xs: List<List<Int>> = []\n dbg(xs.flat())
let xs: List<List<Int>> = [[], [1], [], [2, 3]]\n dbg(xs.flat())
let xs = [1, 2, 3]\n dbg(xs[2])\n dbg(xs[3])
let xs = [1, 2, 3]\n dbg(xs[-1])
let xs = [1, 2, 3]\n dbg(xs[1.0])
let xs = [1, 2, 3]\n dbg(xs[xs.len()])
let xs = [1, 2, 3]\n dbg(xs[xs.len() - 1])
let xs: List<Int> = []\n dbg(for x in xs with s = 7 { s + x })
let xs: List<Int> = []\n dbg(for x in xs { x + 1 })
dbg(for i in 0..0 { i })
dbg(for i in 0..=0 { i })
dbg(for i in 0..=-1 { i })
dbg(for i in 5..2 { i })
dbg(for i in 5..=5 { i })
dbg(for i in -3..3 { i })
dbg(for i in 0..5 if i > 9 { i })
dbg(for i in 9007199254740990..=9007199254740992 { i })
dbg(for i in 9007199254740991..9007199254740992 { i })
dbg(for i in 9007199254740992..=9007199254740992 { i })
dbg(for i in 0..3 with s = 0 { s + i })
dbg(for i in 0..5 if i % 2 == 0 with s = 0 { s + i })
dbg(for i in 0..5 if i % 2 == 0 with s = 0 { dbg(s) + dbg(i) })
dbg(for i in 0..dbg(2) with s = dbg(5) { dbg(s) })
dbg(for i in dbg(0)..dbg(2) if dbg(i) >= 0 with s = dbg(5) { s })
dbg(for i in 0.5..2 { i })
dbg(for i in 0mm..2mm { i })
dbg(for (a, b) in [(1, true), (2, false)] { if b { a } else { -a } })
dbg(for (x, y) in [(1mm, 2mm), (3mm, 4mm)] { x + y })
dbg(for (x, y, z) in [(1mm, 2mm)] { x })
dbg(for p in [(1mm, 2mm)] { p.y })
dbg(for _ in 0..3 { 1 })
dbg(for i in 0..3 { for j in 0..i { j } })
dbg(for i in 0..3 { for j in 0..i { j } }.flat())
dbg("".len())
dbg("äöü€".len())
dbg("äß€".upper())
dbg("ÄSS".lower())
dbg("ab".chars())
dbg("".chars())
dbg("a" == "a")
dbg("a" < "b")
dbg("{1}{2mm}{true}{"a"}")
dbg("{1 + 1}")
dbg("{(1mm, 2mm)}")
dbg("{[1]}")
dbg("{Some(1)}")
dbg("{1 / 3}")
dbg("{0.1 + 0.2}")
dbg("{1e-7}")
dbg("{1e15} {1e16} {123456789012345.6}")
dbg("a\{b\}")
dbg("a\nb")
dbg("tab\tend")
dbg("back\\slash")
dbg("quote\"d")
dbg("odd\qescape")
dbg("open
dbg("{")
dbg("}")
dbg("{}")
dbg(1.5t)\n dbg(1.5kg)\n dbg(1.5g)\n dbg(999.9g)\n dbg(1000g)\n dbg(-2g)\n dbg(0kg)
dbg(1mm * 1mm * 1mm * 1mm)
dbg(1mm / 1s)
dbg(1 / 1mm)
dbg(1 / 1mm / 1s)
dbg(1mm * 1deg)
dbg(1K * 1mm2)
dbg(1.24g/cm3)
dbg(5N)\n dbg(5MPa)\n dbg(5Nm)\n dbg(5K)\n dbg(5min)
dbg(1e14mm)\n dbg(1e15mm)\n dbg(999999999999999mm)\n dbg(1234567.1234567mm)
dbg(0.0000004)\n dbg(0.0000005)\n dbg(0.0000006)\n dbg(0.0000015)\n dbg(0.0000025)
dbg(1mm - 1mm)\n dbg(0mm)\n dbg(-0.0mm)\n dbg(-0.0000001mm)
dbg(1)\n let a = 1\n let a = a + 1\n dbg(a)
let a = 1\n if a == 1 { let a = 5\n dbg(a) }\n dbg(a)
let a = 1\n for a in 0..2 { dbg(a) }\n dbg(a)
let a = 1\n for i in 0..2 with a = a { dbg(a + i) } == 1
let a = 1\n let b = { let a = 2\n a + 1 }\n dbg(a + b)
let a = 1\n let b = match a { 1 => { let a = 7\n a } _ => a }\n dbg(a + b)
let a = Some(1)\n match a { Some(a) => { dbg(a) } None => { dbg(0) } }
let width = 5\n dbg(width)
let (a, b) = (1, 2)\n let (b, a) = (a, b)\n dbg(a)\n dbg(b)
let (a, _) = (1, 2)\n dbg(a)
let (a, a) = (1, 2)\n dbg(a)
let (x, y) = (1mm, 2mm)\n dbg(x + y)
let (x, y, z) = (1mm, 2mm)\n dbg(x + y)
let _ = 1
let _a = 1
let a = 1
let a = ()
let a = { }
dbg(())
dbg(true && dbg(false) && dbg(true))
dbg(true || dbg(false))
dbg(false || dbg(false) || dbg(true))
dbg(1 / 0 > 1 || true)
dbg(true || 1 / 0 > 1)
dbg(false && 1 / 0 > 1)
dbg(1 < 2 == true)
dbg((1 < 2) == true)
dbg(1 + 2 * 3 - 4 / 2 % 3)
dbg(2 - 3 - 4)
dbg(2 / 4 / 2)
dbg(2 * 3 % 4 * 5)
dbg(-2.abs())
dbg(-2 * -3)
dbg(- -2)
dbg(!true || true)
dbg(!(true || true))
dbg(1 + 1 == 2 && 2 + 2 == 4 || false)
dbg(true || false && false)
dbg(Some(1).or(dbg(2)))
let none: Option<Int> = None\n dbg(none.or(dbg(2)))
dbg(Some(1).ok_or(dbg("why"))?)
let none: Option<Int> = None\n dbg(none.ok_or(dbg("why"))?)
ensure(true, dbg("why"))?
ensure(false, dbg("why"))?
ensure(dbg(1) == 2, "a {dbg(2)}")?
dbg(max(dbg(1), dbg(2)) + dbg(3))
dbg([dbg(1), dbg(2)].concat([dbg(3)]))
dbg((dbg(1), dbg(true)))
dbg("{dbg(1)} {dbg(2)}")
dbg([1, 2, 3][dbg(1)])
dbg(clamp(high: dbg(3), low: dbg(1), x: dbg(2)))
return
return Ok(())
return Err(fault("why"))
return\n dbg(1)
if width > 1mm { return Err(fault("early")) }\n dbg(1)
if true { dbg(1) } else { dbg(2) }
if 1 { dbg(1) }
if true { 1 }
if true { 1 } else { 2 }
let a = if true { 1 } else { 2.5 }\n dbg(a)
let a = if true { 1 } else { 2mm }\n dbg(a)
let a = if true { 0 } else { 2mm }\n dbg(a)
let a = if true { 0 }\n dbg(a)
let a = match 3 { 1 => 0, 2 => 5mm, _ => 0 }\n dbg(a)
let a = match 3 { 1 => 0, 2 => 5mm }\n dbg(a)
let a = match true { true => 1, false => 2 }\n dbg(a)
let a = match true { true => 1 }\n dbg(a)
let a = match "a" { "a" => 1, "b" => 2, _ => 3 }\n dbg(a)
let a = match "a" { "a" => 1, "a" => 2, _ => 3 }\n dbg(a)
let a = match 1 { 1 | 2 => 1, _ => 2 }\n dbg(a)
let a = match 1 { _ => 1, 2 => 2 }\n dbg(a)
let a = match 1.5 { _ => 1 }\n dbg(a)
let a = match 1mm { 1mm => 1, _ => 2 }\n dbg(a)
let a = match -1 { -1 => 1, _ => 2 }\n dbg(a)
let a = match Some(Some(1)) { Some(Some(1)) => 1, Some(None) => 2, None => 3 }\n dbg(a)
let a = match Some(Some(1)) { Some(Some(1)) => 1, Some(None) => 2, None => 3, Some(Some(n)) => n }\n dbg(a)
let a = match Some(3) { Some(n) => n, None => 0 }\n dbg(a)
let a = match Some(3) { Some(n) if n > 2 => n, _ => 0 }\n dbg(a)
let a = match Ok(3) { Ok(n) => n, Err(_) => 0 }\n dbg(a)
let a = match ensure(false, "no") { Ok(_) => 1, Err(why) => { dbg(why)\n dbg(why.reason)\n dbg(why.code)\n 2 } }\n dbg(a)
match ensure(false, "no") { Ok(_) => {}, Err(why) => return Err(why) }
let r = ensure(false, "no")
let _r = ensure(false, "no")
ensure(false, "no")
dbg(ensure(false, "no"))
let a = [ensure(false, "no")]
let a = [ensure(true, "no")]\n for r in a { r? }
match box(width: 0mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm)) { Ok(_) => {}, Err(why) => { dbg(why.code) } }
let a = box(width: 1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?\n match a.cut(a) { Ok(_) => {}, Err(why) => { dbg(why.code == .NothingLeft) } }
box(width: 0mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?
let _ = box(width: -1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?
dbg(0 + 1mm)
dbg(0 - 1mm)
dbg(1mm + 0)
dbg(0 * 1mm)
dbg(0 / 1mm)
dbg(0 < 1mm)
dbg(0 == 0mm)
dbg((0) + 1mm)
dbg(-0 + 1mm)
dbg(0.0 + 1mm)
dbg((0 + 0) + 1mm)
let a = 0\n dbg(a + 1mm)
let a: Length = 0\n dbg(a + 1mm)
let a: Number = 0\n dbg(a + 1)
let a: Int = 0.0
let a: Int = 1.0
let a: Number = 1\n dbg(a / 2)
let a: List<Number> = [1, 2]\n dbg(a)
let b = [1, 2]\n let a: List<Number> = b\n dbg(a)
let b = Some(1)\n let a: Option<Number> = b\n dbg(a)
let b = (1, 2)\n let a: (Number, Number) = b\n dbg(a)
let a: (Int, Length) = (0, 0mm)\n dbg(a)
let a = (0, 0mm)\n dbg(a)
let a = (1, 0mm)\n dbg(a)
let a: Point2 = (0, 0)\n dbg(a)
let a = (0, 0)\n dbg(a)
let a: Point3 = (0, 0)\n dbg(a)
let a: Option<Int> = 5\n dbg(a)
let a: Option<Option<Int>> = 5\n dbg(a)
let a: Option<Length> = 0\n dbg(a)
let a: Option<List<Length>> = [0, 1mm]\n dbg(a)
let a = [0, 1mm]\n dbg(a)
let a = [1, 1.5]\n dbg(a)
let a = [1, 1mm]\n dbg(a)
let a = [None, Some(1)]\n dbg(a)
let a = [[], [1]]\n dbg(a)
let a = []
let a = None
let a = [None]
dbg(1mm + 1)
dbg(1mm + 1deg)
dbg(1 + "a")
dbg(1 == "a")
dbg("a" + "b")
dbg(true + 1)
dbg(true < false)
dbg([1] == [1])
dbg(Some(1) == Some(1))
dbg((1mm, 2mm) == (1mm, 2mm))
dbg((1mm, 2mm) * 2)
dbg(2 * (1mm, 2mm))
dbg((1mm, 2mm) * 2mm)
dbg((1mm, 2mm) / 2)
dbg(2 / (1mm, 2mm))
dbg((1mm, 2mm) + (1mm, 2mm, 3mm))
dbg(-(1mm, 2mm))
dbg((1mm, 2mm).z)
dbg((1mm, 2mm, 3mm).z)
dbg((1, 2).x)
dbg(-X)\n dbg((0mm, 0mm, 0mm) + X * 5mm)
dbg(Z * 5mm)\n dbg(5mm * Z)
dbg(5mm * 5)\n dbg(5 * 5mm)
dbg(nobody)
dbg(nobody(1))
dbg(1.nobody)
dbg(1.nobody())
dbg(width(1))
dbg(sqrt)
dbg(sqrt(4, 4))
dbg(sqrt())
dbg(max(1))
dbg(max(1, 2, 3))
dbg(atan2(x: 1mm, y: 0mm))
dbg(5 mm)
dbg(5MM)
dbg(5.)
dbg(.5)
dbg(1_000)
dbg(1__0)
dbg(1_)
dbg(0x10)
dbg(1e)
dbg(1e+3)
dbg(1E3)
dbg(00012)
dbg(1.5.5)
dbg(1..2)
dbg(1 = 1)
let mut a = 1
var a = 1
a = 1
let a = 1; dbg(a)
let a = 1 let b = 2
dbg(1) dbg(2)
dbg(1 == 2 == 3)
dbg(a ? 1 : 2)
while true { }
dbg(1,)
dbg([1, 2,])
dbg([1 2])
dbg((1, 2)
dbg(1))
dbg([1, 2)
dbg(1 + )
dbg(+ 1)
dbg(&1)
dbg(1 & 2)
dbg(1 ^ 2)
dbg(1 ** 2)
dbg(1 // 2\n)
dbg(1) // a note
/// a text\n dbg(1)
dbg('a')
#
dbg(ä)
let ä = 1\n dbg(ä)
let if = 1
let fn = 1
let match = 1
let for_ = 1\n dbg(for_)
let printer = 1\n dbg(printer)
let build = 1\n dbg(build)
let sqrt = 4\n dbg(sqrt(sqrt))
let Some = 1
let X = 1\n dbg(X)
dbg(1)\n(2)
dbg([1])\n[2]
dbg(1)\n- 1
dbg(1\n+ 1)
let a = 1\n+ 1\n dbg(a)
let a = 1 +\n 1\n dbg(a)
let a = [1, 2]\n .len()\n dbg(a)
let a = ensure(true, "a")\n ?
"#;

/// Items, `@@`, and the steps that use them
const ITEMS: &str = r#"
enum E { A(Int) } @@ dbg(E.A(2))\n match E.A(value: 3) { .A(x) => dbg(x) }
enum E { A(Int, Int) }
enum E { A(Int), B(value: Int) } @@ match E.A(1) { .A(value: a) => dbg(a), .B(value: a) => dbg(a) }
enum A {F, G}\nenum B { F(x: Int)} @@ let _a = .F
enum A {Flat, G} @@ let _a = .Flat
let a = b + 1\nlet b = 2 @@ dbg(a)
let a = b\nlet b = a @@ dbg(a)
let a = a @@ dbg(a)
let a = f()\nfn f() -> Int { a } @@ dbg(a)
let a = dbg(b) + dbg(c)\nlet b = dbg(1)\nlet c = dbg(2) @@ dbg(a)
let a = f(dbg(1))\nfn f(x: Int) -> Int { x + b }\nlet b = dbg(5) @@ dbg(a)
let a = 1 / 0 @@ dbg(1)
let a = 1 / 0 @@ dbg(a)
let a = ensure(false, "top")? @@ dbg(a)
fn g() -> Result<Int> { Err(fault("top")) }\nlet a = g()? @@ dbg(a)
let (a, b) = (1, 2) @@ dbg(a + b)
let (a, b) = (1mm, 2mm) @@ dbg(a + b)
let width = 1 @@ dbg(width)
let a = 1\nlet a = 2 @@ dbg(a)
let a = 1\nfn a() -> Int { 2 } @@ dbg(a)
let a = return 1 @@ dbg(a)
let Big = 1 @@ dbg(Big)
fn f() -> Int { f() } @@ dbg(f())
fn f() -> Int { g() }\nfn g() -> Int { f() } @@ dbg(1)
fn f(x: Int) -> Int { x } @@ dbg(f(1))\n dbg(f(x: 2))\n dbg(3.f())\n dbg(3.f)
fn f(x: Int) -> Int { x } @@ dbg(f())
fn f(x: Int) -> Int { x } @@ dbg(f(1, 2))
fn f(x: Int) -> Int { x } @@ dbg(f(y: 1))
fn f(x: Int) -> Int { x } @@ dbg(f(x: 1, x: 2))
fn f(x: Int) -> Int { x } @@ dbg(f(1.5))
fn f(x: Int) -> Int { x } @@ dbg(f(1mm))
fn f(x: Length) -> Length { x } @@ dbg(f(0))\n dbg(f(1))
fn f(x: Number) -> Number { x / 2 } @@ dbg(f(1))
fn f(a: Int, b: Int) -> Int { a - b } @@ dbg(f(1, 2))
fn f(a: Int, b: Int) -> Int { a - b } @@ dbg(f(1, b: 2))\n dbg(f(b: 1, a: 2))\n dbg(f(b: 1, 2))
fn f(a: Int, b: Int) -> Int { a - b } @@ let a = 5\n let b = 3\n dbg(f(a, b))\n dbg(f(b, a))
fn f(a: Int, b: Int) -> Int { a - b } @@ dbg(f(b: dbg(1), a: dbg(2)))
fn f(a: Int, b: Length) -> Length { b * a } @@ dbg(f(2, 3mm))
fn f(a: Int, b: Length, c: Area) -> Area { c + b * b * a } @@ dbg(f(2, 3mm2, 3mm))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) } @@ dbg(f(1))\n dbg(f(1, 2))\n dbg(f(1, b: 2))\n dbg(f(1, b: None))
fn f(a: Option<Int>) -> Int { a.or(10) } @@ dbg(f())\n dbg(f(1))
fn f(a: List<Length>) -> Length { a.sum() } @@ dbg(f([0, 1mm]))\n dbg(f([]))
fn f() -> Result<Int> { 5 } @@ dbg(f()?)
fn f() -> Result<Int> { Ok(5) } @@ dbg(f()?)
fn f() -> Result<Int> { if true { 5 } else { Ok(6) } } @@ dbg(f()?)
fn f() -> Result<Int> { match 1 { 1 => 5, _ => Err(fault("a")) } } @@ dbg(f()?)
fn f() -> Result<Int> { Err(fault("gone")) } @@ dbg(f()?)
fn f() -> Result<Int> { return 5 } @@ dbg(f()?)
fn f() -> Result<()> { } @@ f()?
fn f() -> Result<()> { dbg(1) } @@ f()?
fn f() -> Result<()> { 1 } @@ f()?
fn f() -> () { dbg(1) } @@ f()
fn f() -> Int { } @@ dbg(f())
fn f() -> Int { let a = 1 } @@ dbg(f())
fn f() -> Int { return 1\n } @@ dbg(f())
fn f() -> Int { if true { return 1 }\n 2 } @@ dbg(f())
fn f() -> Int { for i in 0..5 { if i == 3 { return i } }\n 9 } @@ dbg(f())
fn f() -> Int { ensure(true, "a")?\n 1 } @@ dbg(f())
fn f() -> Option<Int> { 5 } @@ dbg(f())
fn f() -> Option<Int> { Some(5)? } @@ dbg(f())
fn f() -> Number { 1 } @@ dbg(f())
fn f() -> Length { 0 } @@ dbg(f())
fn f() -> Length { 1 } @@ dbg(f())
fn f(x: Result<Int>) -> Int { 1 } @@ dbg(1)
fn f(x: Result<Int>) -> Int { match x { Ok(a) => a, Err(_) => 0 } } @@ dbg(f(Ok(1)))\n dbg(f(Err(fault("a"))))
fn sqrt(x: Int) -> Int { x } @@ dbg(sqrt(4))
fn box(a: Int) -> Int { a } @@ dbg(1)
fn f(x: Int, x: Int) -> Int { x } @@ dbg(1)
fn F() -> Int { 1 } @@ dbg(1)
fn dbg() -> Int { 1 } @@ let a = 1
fn f(X: Int) -> Int { X } @@ dbg(f(1))
struct P { a: Int, b: Length } @@ let p = P(a: 1, b: 2mm)\n dbg(p)\n dbg(p.a)\n dbg(p.b)
struct P { a: Int, b: Length } @@ let p = P(1, 2mm)\n dbg(p)
struct P { a: Int, b: Int } @@ let p = P(1, 2)\n dbg(p)
struct P { a: Int, b: Int } @@ let p = P(b: dbg(1), a: dbg(2))\n dbg(p)
struct P { a: Int, b: Option<Int> } @@ dbg(P(a: 1))\n dbg(P(1, 2))
struct P { a: Int } @@ dbg(P(1).b)
struct P { a: Int } @@ dbg(P(1) == P(1))
struct P { a: Int } @@ dbg(P())
struct P { a: Int } @@ let p = P(1)\n match p { _ => {} }
struct P { a: Int, a: Int } @@ dbg(1)
struct P { a: P } @@ dbg(1)
struct P { a: List<P> } @@ dbg(1)
struct P { a: Q }\nstruct Q { a: Option<P> } @@ dbg(1)
struct p { a: Int } @@ dbg(1)
struct P { A: Int } @@ dbg(1)
struct P { } @@ dbg(P())
struct Length { a: Int } @@ dbg(1)
struct Solid { a: Int } @@ dbg(1)
struct P { a: Result<Int> } @@ let p = P(a: Ok(1))\n dbg(1)
struct P { a: Result<Int> } @@ let p = P(a: Ok(1))\n dbg(p.a?)
struct P { a: Result<Int>, b: Int } @@ let p = P(a: Ok(1), b: 2)\n dbg(p.b)
struct P { a: Nobody } @@ dbg(1)
enum E { A, B } @@ let e: E = .A\n dbg(e)\n dbg(e == .B)\n dbg(E.A == e)
enum E { A, B } @@ let e = .A\n dbg(e)
enum E { A, B } @@ let e = E.A\n dbg(match e { .A => 1, .B => 2 })
enum E { A, B } @@ let e = E.A\n dbg(match e { .A => 1 })
enum E { A, B } @@ let e = E.A\n dbg(match e { .A => 1, .A => 2, .B => 3 })
enum E { A, B } @@ let e = E.A\n dbg(match e { E.A => 1, _ => 3 })
enum E { A, B } @@ let e = E.A\n dbg(match e { .A | .B => 1 })
enum E { A, B } @@ let e = E.A\n dbg(match e { .A | .B => 1, _ => 2 })
enum E { A, B } @@ let e = E.A\n dbg(match e { .C => 1, _ => 2 })
enum E { A, B } @@ let e = E.C
enum E { A(r: Int), B } @@ let e = E.A(r: 4)\n dbg(e)\n dbg(match e { .A(r) => r, .B => 0 })
enum E { A(r: Int), B } @@ let e = E.A(4)\n dbg(match e { .A(x) => x, .B => 0 })
enum E { A(r: Int), B } @@ let e = E.A(4)\n dbg(match e { .A(4) => 1, .A(_) => 2, .B => 0 })
enum E { A(r: Int), B } @@ let e = E.A(4)\n dbg(match e { .A(4) => 1, .B => 0 })
enum E { A(r: Int), B } @@ let e = E.A(4)\n dbg(match e { .A => 1, .B => 0 })
enum E { A(r: Int, s: Int), B } @@ let e = E.A(s: 1, r: 4)\n dbg(match e { .A(r, s) => r - s, .B => 0 })
enum E { A(r: Int, s: Int), B } @@ let e = E.A(s: 1, r: 4)\n dbg(match e { .A(r, ..) => r, .B => 0 })
enum E { A(r: Int, s: Int), B } @@ let e = E.A(s: 1, r: 4)\n dbg(match e { .A(r) => r, .B => 0 })
enum E { A(r: Int, s: Int), B } @@ let e = E.A(s: 1, r: 4)\n dbg(match e { .A(r: a, s: b) => a - b, .B => 0 })
enum E { A(r: Int, s: Int), B } @@ let e = E.A(s: 1, r: 4)\n dbg(match e { .A(a, b) => a - b, .B => 0 })
enum E { A(r: Int), B } @@ dbg(E.A(1) == E.B)
enum E { A(r: Int), B } @@ let e = E.A
enum E { A, A } @@ dbg(1)
enum E { } @@ dbg(1)
enum E { a } @@ dbg(1)
enum E { A(e: E), B } @@ dbg(1)
enum E { A }\nenum F { A } @@ let e = .A
enum E { A }\nenum F { A } @@ let e: F = .A\n dbg(e)
enum Fit { A } @@ dbg(1)
/// n\ninput n: Int = 3 in 1..=9 @@ dbg(n)
/// n\ninput n: Int = 9 in 1..=9 @@ dbg(n)
/// n\ninput n: Int = 1 in 1..=9 @@ dbg(n)
/// n\ninput n: Int = 10 in 1..=9 @@ dbg(n)
/// n\ninput n: Int = 0 in 1..=9 @@ dbg(n)
/// n\ninput n: Int = 1 in 9..=1 @@ dbg(n)
/// n\ninput n: Int = 1 in 1..=1 @@ dbg(n)
/// n\ninput n: Int = 1 in 1..5 @@ dbg(n)
/// n\ninput n: Int = 1 @@ dbg(n)
input n: Int = 1 in 1..=2 @@ dbg(n)
/// n\ninput n: Length = 0 in 0..=2mm @@ dbg(n)
/// n\ninput n: Length = 1 in 0..=2mm @@ dbg(n)
/// n\ninput n: Length = 1mm in 0..=2deg @@ dbg(n)
/// n\ninput n: Number = 1 in 0..=2 @@ dbg(n / 2)
/// n\ninput n: Bool = true @@ dbg(n)
/// n\ninput n: Bool = true in false..=true @@ dbg(n)
/// n\ninput n: Text = "abc" in 1..=3 @@ dbg(n)
/// n\ninput n: Text = "abcd" in 1..=3 @@ dbg(n)
/// n\ninput n: Text = "äöü" in 1..=3 @@ dbg(n)
/// n\ninput n: Point2 = (1mm, 1mm) @@ dbg(n)
/// n\ninput n: List<Int> = [1] @@ dbg(n)
/// n\ninput n: Option<Int> = 1 @@ dbg(n)
/// n\ninput n: Fit = .Snug @@ dbg(n)
/// n\ninput n: Int = width in 1..=2 @@ dbg(n)
/// n\ninput n: Length = width in 1mm..=200mm @@ dbg(n)
/// n\ninput n: Length = a in 1mm..=200mm\nlet a = 5mm @@ dbg(n)
/// n\ninput n: Length = a in 1mm..=200mm\nlet a = width @@ dbg(n)
/// n\ninput n: Length = printer.hole(4mm) in 1mm..=200mm @@ dbg(n)
/// n\ninput n: Length = 1mm / 0 in 1mm..=200mm @@ dbg(n)
enum E { A, B }\n/// n\ninput n: E = .A @@ dbg(n)
enum E { A(r: Int), B }\n/// n\ninput n: E = .B @@ dbg(1)
fn f() -> Length^4 { 1mm * 1mm * 1mm * 1mm } @@ dbg(f())
fn f() -> Length * Mass { 1mm * 1kg } @@ dbg(f())
fn f() -> Length / Time { 1mm / 1s } @@ dbg(f())
fn f() -> Length^12 { 0 } @@ dbg(f())
fn f() -> Length^13 { 0 } @@ dbg(f())
fn f() -> Int^2 { 1 } @@ dbg(f())
fn f() -> Number * Length { 1mm } @@ dbg(f())
fn f() -> List { [] } @@ dbg(1)
fn f() -> List<Int, Int> { [] } @@ dbg(1)
fn f() -> Int<Int> { 1 } @@ dbg(1)
fn f() -> (Int, Int, Int, Int) { (1, 2, 3, 4) } @@ dbg(f())
fn f() -> (Int) { 1 } @@ dbg(f())
fn f() -> Fault { fault("a") } @@ dbg(f())\n dbg(f().reason)
fn f() -> List<Result<Int>> { [Ok(1)] } @@ for r in f() { dbg(r?) }
fn f() -> List<Result<Int>> { [Ok(1)] } @@ for r in f() { dbg(1) }
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(f(1,2))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(1.f(2))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(1.g(2,3))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(1.g(2,c: 3))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(1.g(c: 3, 2))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(g(1,2,c: 3))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(g(1, b: 2,3))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(1mm.h(2,3))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(h(1mm,2,3))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(1.k(2mm,3))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(1.k(3,2mm))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(k(1,3,2mm))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ dbg(k(2mm,1,3))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ let a = 5\ndbg(f(1, a))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ let b = 5\ndbg(f(b, 1))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ let b = 5\ndbg(1.f(b))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ let a = 5\ndbg(1.f(a))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ let a = 5\ndbg(g(a, 1, 2))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ let c = 5\ndbg(g(1, c, 2))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ let c = 5\ndbg(g(1, 2, c))
fn f(a: Int, b: Int) -> Int { a - b }\nfn g(a: Int, b: Int, c: Int) -> Int { a - b - c }\nfn h(a: Length, b: Int, c: Int) -> Length { a*b-a*c }\nfn k(a: Int, b: Length, c: Int) -> Int { a - c } @@ let c = 5\ndbg(1.g(c, 2))
fn f() -> Int { for i in 0..5 { if i == 3 { return i } }\n 9 } @@ dbg(1)
fn f() -> Int { for i in 0..5 { return i }\n 9 } @@ dbg(1)
fn f() -> Int { for i in 0..5 { if i == 3 { return i } else { dbg(i) }\n dbg(1) }\n 9 } @@ dbg(1)
fn f() -> Int { let _a = for i in 0..5 { if i == 3 { return i }\n i }\n 9 } @@ dbg(1)
fn f() -> Int { let _a = for i in 0..5 with b = 1 { if i == 3 { return b }\n i }\n 9 } @@ dbg(1)
fn f() -> Int { if true { return 3 }\n 9 } @@ dbg(1)
fn f() -> Int { let a = if true { return 3 } else { 1 }\n a } @@ dbg(1)
fn f() -> Int { let a = { return 3 }\n a } @@ dbg(1)
fn f() -> Int { let a = [return 3]\n a } @@ dbg(1)
fn f() -> Int { dbg(return 3) } @@ dbg(1)
fn f() -> Int { return 3 + 1 } @@ dbg(1)
fn f() -> Int { 1 + return 3 } @@ dbg(1)
fn f() -> Int { match 1 { 1 => return 3, _ => { return 4 } } } @@ dbg(1)
fn f() -> Int { return return 3 } @@ dbg(1)
fn f() -> Int { return if true { return 3 } else { 4 } } @@ dbg(1)
fn f() -> Int { { return 3 } } @@ dbg(1)
fn f() -> Int { let b = 1 + { return 3 }\n b } @@ dbg(1)
fn f() -> Int { let b = 1 + if true { return 3 } else { 1 }\n b } @@ dbg(1)
fn f() -> Int { for i in 0..5 { match i { 3 => return i, _ => {} } }\n 9 } @@ dbg(1)
fn f() -> Int { if { return 3 } { 1 } else { 2 } } @@ dbg(1)
let a = b\nlet b = a @@ dbg(1)
let a = b\nlet b = c\nlet c = a @@ dbg(1)
let c = a\nlet a = b\nlet b = a @@ dbg(1)
let a = f()\nfn f() -> Int { a } @@ dbg(1)
let a = a @@ dbg(1)
fn f() -> Int { a }\nlet a = f() @@ dbg(1)
fn f() -> Int { f() } @@ dbg(1)
fn f() -> Int { g() }\nfn g() -> Int { f() } @@ dbg(1)
/// n\ninput n: Int = m in 1..=2\n/// m\ninput m: Int = 1 in 1..=2 @@ dbg(1)
/// n\ninput n: Length = a in 1mm..=2mm\nlet a = 1mm @@ dbg(1)
/// n\ninput n: Length = f() in 1mm..=2mm\nfn f() -> Length { 1mm } @@ dbg(1)
/// n\ninput n: Length = f() in 1mm..=2mm\nfn f() -> Length { printer.hole(2mm) } @@ dbg(1)
/// n\ninput n: Length = printer.hole(2mm) in 1mm..=2mm @@ dbg(1)
/// n\ninput n: Int = nobody in 1..=2 @@ dbg(1)
/// n\ninput n: Int = 1 in 1..=m\n/// m\ninput m: Int = 1 in 1..=2 @@ dbg(1)
let (a, b) = (1, 2) @@ dbg(1)
let a: Int = 1\nfn a() -> Int { a } @@ dbg(1)
struct a { x: Int } @@ dbg(1)
enum E { a } @@ dbg(1)
struct A { X: Int } @@ dbg(1)
fn f(X: Int) -> Int { X } @@ dbg(1)
let A = 1 @@ dbg(1)
struct A { x: Int }\nenum A { P } @@ dbg(1)
struct A { x: Int }\nfn A() -> Int { 1 } @@ dbg(1)
struct A { x: Int }\nlet A = 1 @@ dbg(1)
enum A { P, P } @@ dbg(1)
fn f(a: Int, a: Int) -> Int { a } @@ dbg(1)
fn box(a: Int) -> Int { a }\nfn g() -> Int { box(1) } @@ dbg(1)
fn abs(a: Int) -> Int { a }\nfn g() -> Int { abs(-1) } @@ dbg(1)
struct Solid { a: Int } @@ dbg(1)
let printer = 1 @@ dbg(1)
let Z = 1 @@ dbg(1)
let length = 1\nfn length() -> Int { 2 } @@ dbg(1)
fn f() -> Result<Int> { let a = if true { return Err(fault("x")) } else { 1 }\n a } @@ dbg(1)
fn f() -> Result<Int> { let a = if true { return Ok(1) } else { 1 }\n a } @@ dbg(1)
fn f(r: Result<Int>) -> Result<Int> { let a = if true { return r } else { 1 }\n a } @@ dbg(1)
fn f() -> Result<Int> { for i in 0..5 { if i == 3 { return Err(fault("x")) } }\n 9 } @@ dbg(1)
fn f() -> Result<Int> { dbg(return Err(fault("x"))) } @@ dbg(1)
fn f() -> Result<Int> { 1 + return Err(fault("x")) } @@ dbg(1)
fn f() -> Result<Int> { let e: Result<Int> = Err(fault("x"))\n let a = if true { return e } else { 1 }\n a } @@ dbg(1)
fn f() -> Result<Int> { let a = if true { return (Err(fault("x"))) } else { 1 }\n a } @@ dbg(1)
fn f() -> Result<Int> { let a = if true { return { Err(fault("x")) } } else { 1 }\n a } @@ dbg(1)
fn f() -> Result<Int> { let a = if true { return if true { Err(fault("x")) } else { Err(fault("y")) } } else { 1 }\n a } @@ dbg(1)
fn f() -> Int { if true { dbg(1)\n return 3 }\n 9 } @@ dbg(1)
fn f() -> Int { if true { return 3 }\n if false { return 4 }\n 9 } @@ dbg(1)
fn f() -> Int { if true { if true { return 3 } }\n 9 } @@ dbg(1)
fn f() -> Int { if true { if true { return 3 }\n dbg(1) }\n 9 } @@ dbg(1)
fn f() -> Int { if true { if true { return 3 } else { return 5 } }\n 9 } @@ dbg(1)
fn f() -> Int { if true { return 3 } else { dbg(1) }\n 9 } @@ dbg(1)
fn f() -> Int { if true { dbg(1) } else { return 3 }\n 9 } @@ dbg(1)
fn f() -> Int { match 1 { 1 => return 3, _ => {} }\n 9 } @@ dbg(1)
fn f() -> Int { match 1 { 1 => { return 3 }, _ => { dbg(1) } }\n 9 } @@ dbg(1)
fn f() -> Int { { return 3 }\n 9 } @@ dbg(1)
fn f() -> Int { { if true { return 3 } }\n 9 } @@ dbg(1)
fn f() -> Int { return 3\n 9 } @@ dbg(1)
fn f() -> Int { if true { return 3\n dbg(1) }\n 9 } @@ dbg(1)
fn f() -> Int { let b = { if true { return 3 }\n 4 }\n b } @@ dbg(1)
fn f() -> Int { { if true { return 3 }\n 4 } } @@ dbg(1)
fn f() -> Int { if true { if false { return 3 }\n 4 } else { 5 } } @@ dbg(1)
fn f() -> Int { let _x = 5\n if true { return 3 } else { return 4 } } @@ dbg(1)
fn f() -> Int { if true { return 3 } else { return 4 }\n 9 } @@ dbg(1)
fn f() -> () { return } @@ dbg(1)
fn f() -> () { if true { return }\n dbg(1) } @@ dbg(1)
fn f() -> () { return dbg(1) } @@ dbg(1)
fn f() -> Result<()> { if true { return Ok() }\n Ok() } @@ dbg(1)
fn f() -> Result<()> { if true { return }\n Ok() } @@ dbg(1)
fn f() -> Int { if true { if true { return 3 }\n return 4 }\n 9 } @@ dbg(1)
fn f() -> () { if true { return } else { dbg(1) } } @@ dbg(1)
fn f() -> () { match 1 { 1 => { return }, _ => { dbg(1) } } } @@ dbg(1)
fn f() -> () { if true { if true { return } } } @@ dbg(1)
fn f() -> Result<Int> { let a = for i in 0..5 { return Err(fault("x")) }\n 9 } @@ dbg(1)
fn f() -> Option<Int> { if true { return None }\n 9 } @@ dbg(1)
fn f() -> Int { dbg(match 1 { 1 => return 3, _ => 4 }) } @@ dbg(1)
fn f() -> Result<Int> { return Err(fault("x"))\n 9 } @@ dbg(1)
fn f() -> Result<Int> { if true { return Err(fault("x"))\n dbg(1) }\n 9 } @@ dbg(1)
fn f() -> Result<Int> { return return Err(fault("x")) } @@ dbg(1)
fn f() -> Result<Int> { return Err(return Err(fault("x"))) } @@ dbg(1)
fn f() -> Result<Int> { let a = return Err(fault("x"))\n a } @@ dbg(1)
fn f() -> Int { let a = return Err(fault("x"))\n 1 } @@ dbg(1)
fn f() -> Int { return Err(fault("x")) } @@ dbg(1)
fn f() -> Result<Int> { let e = fault("x")\n let a = if true { return Err(e) } else { 1 }\n a } @@ dbg(1)
fn f() -> Result<Int> { if return Err(fault("x")) { 1 } else { 2 } } @@ dbg(1)
let a = return Err(fault("x")) @@ dbg(1)
let a = if true { return 1 } else { 1 } @@ dbg(1)
/// n\ninput n: Length = f() in 1mm..=2mm\nlet a = 1mm\nfn f() -> Length { a } @@ dbg(1)
/// n\ninput n: Length = f() in 1mm..=2mm\nlet a = printer.hole(1mm)\nfn f() -> Length { a } @@ dbg(1)
/// n\ninput n: Length = f() in 1mm..=2mm\nfn f() -> Length { g() }\nfn g() -> Length { n } @@ dbg(1)
/// n\ninput n: Length = 1mm in 1mm..=f()\nfn f() -> Length { n } @@ dbg(1)
let a = f()\nlet b = 1\nfn f() -> Int { b + a + g() }\nfn g() -> Int { a } @@ dbg(1)
let a = b + b\nlet b = 2 + a + a @@ dbg(1)
fn f() -> Int { g() + h() }\nfn g() -> Int { f() }\nfn h() -> Int { f() } @@ dbg(1)
let a = 1\nlet a = 2\nlet b = dbg(a) @@ dbg(1)
fn f() -> Int { 1 }\nfn f() -> Int { 2 }\nlet b = dbg(f()) @@ dbg(1)
fn f(x: Int) -> Int { let x = x + 1\n x }\nlet b = dbg(f(1)) @@ dbg(1)
fn _f() -> Int { 1 }\nlet b = dbg(_f()) @@ dbg(1)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(f(a = 1))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(f(1))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(f(1, 2))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(g(1, 2))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(1.f(2))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(1.g(2))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(f(Some(1)))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg([9007199254740992, 1].sum())
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg([9007199254740992, 9007199254740992, -9007199254740992].sum())
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(clamp(0mm, 3mm, 1mm))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(clamp(0.5, 3, 1))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(clamp(2, 3, 1))
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ let var = 1
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ var a = 1
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ const a = 1
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ def a = 1
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ let mut a = 1
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ while true { }
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ loop { }
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ class A
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ a += 1
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ a = 1
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ let a = 1; dbg(a)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(1_0)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(1_)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(1_mm)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(1.0_1)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(0x10)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(a ? 1 : 2)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(1 as Number)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(null)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(True)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg("a" + "b")
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ return dbg(1)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(1 = 1)
fn f(a: Int, b: Option<Int>) -> Int { a + b.or(10) }\nfn g(a: Int, b: Option<Int>, c: Option<Int>) -> Int { a + b.or(10) } @@ dbg(1 && true)
struct P { a: Result<Int>, b: Int } @@ let _p = P(a: Ok(1), b: 2)
struct P { a: Result<Int>, b: Int } @@ let p = P(a: Ok(1), b: 2)\n let _q = p
struct P { a: Result<Int>, b: Int } @@ let p = P(a: Ok(1), b: 2)\n dbg(p)
struct P { a: Result<Int>, b: Result<Int> } @@ let p = P(a: Ok(1), b: Ok(2))\n dbg(p.b?)
struct P { a: List<Result<Int>>, b: Int } @@ let p = P(a: [Ok(1)], b: 2)\n dbg(p.b)
struct P { a: Result<Int>, b: Int } @@ let p = P(a: Ok(1), b: 2)\n dbg(p.b)\n dbg(p.a?)
struct P { a: Result<Int>, b: Int }\nstruct Q { p: P, c: Int } @@ let q = Q(p: P(a: Ok(1), b: 2), c: 3)\n dbg(q.c)
struct P { a: Result<Int>, b: Int }\nstruct Q { p: P, c: Int } @@ let q = Q(p: P(a: Ok(1), b: 2), c: 3)\n dbg(q.p.b)
enum E { A(a: Result<Int>, b: Int) } @@ match E.A(a: Ok(1), b: 2) { .A(b: x, ..) => dbg(x) }
enum E { A(a: Result<Int>, b: Int) } @@ match E.A(a: Ok(1), b: 2) { .A(a, b) => dbg(b) }
"#;

/// Whole files
const FILES: [(&str, &str); 16] = [
    ("nothing", ""),
    ("only spaces", "  \n\n"),
    ("only a text", "//! About\n"),
    ("no build", "fn f() -> Int { 1 }\n"),
    (
        "a build that takes something",
        "fn build(a: Int) -> Result<Design> { Err(fault(\"a\")) }\n",
    ),
    (
        "a build that gives something else",
        "fn build() -> Result<Int> { 1 }\n",
    ),
    ("a build without a result", "fn build() -> Design { 1 }\n"),
    (
        "a design without parts",
        "fn build() -> Result<Design> { design(parts: []) }\n",
    ),
    (
        "a fault",
        "fn build() -> Result<Design> { Err(fault(\"no {1 + 1}\")) }\n",
    ),
    (
        "all-reference design",
        r#"//! An assembly with nothing to print
fn build() -> Result<Design> {
    let solid = box(width: 10mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 0mm))?
    let bought = reference("bought", solid)?
    design(parts: [bought])
}
"#,
    ),
    (
        "seat between printed parts",
        r#"//! A seat needs a reference part
fn build() -> Result<Design> {
    let solid = box(width: 10mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 0mm))?
    let base = part("base", solid)?
    let top = part("top", solid.moved((0mm, 0mm, 10mm))?)?
    design(parts: [base, top], fits: [seats(base, top)?])
}
"#,
    ),
    (
        "two builds",
        "fn build() -> Result<Design> { Err(fault(\"a\")) }\nfn build() -> Result<Design> { Err(fault(\"b\")) }\n",
    ),
    (
        "a brace too many",
        "fn build() -> Result<Design> { Err(fault(\"a\")) } }\n",
    ),
    (
        "a brace too few",
        "fn build() -> Result<Design> { Err(fault(\"a\"))\n",
    ),
    (
        "windows lines",
        "//! A\r\n\r\nfn build() -> Result<Design> {\r\n    dbg(1)\r\n    Err(fault(\"a\"))\r\n}\r\n",
    ),
    (
        "a mark at the start",
        "\u{feff}fn build() -> Result<Design> { Err(fault(\"a\")) }\n",
    ),
];

fn lines(text: &str) -> impl Iterator<Item = String> + '_ {
    let lines = text.lines().filter(|own| !own.is_empty());
    // `\n` is a new line, and a text of the language has `\\n` where it wants one
    lines.map(|own| {
        own.replace("\\\\", "\u{1}")
            .replace("\\n", "\n")
            .replace('\u{1}', "\\\\")
    })
}

/// Programs about what the page leaves open, each with the reading that the interpreter follows
pub fn open() -> Vec<(String, Found)> {
    let read = |own: String| {
        let (reading, own) = own.split_once(" | ")?;
        let (kind, own) = own.split_once(" | ")?;
        let (items, steps) = own.split_once("@@ ").unwrap_or(("", own));
        let text = match kind {
            "build" => asks::built(items, steps),
            _ => around(items, steps),
        };
        let case = crate::answer::Case {
            text,
            ..Default::default()
        };
        let name = format!("{kind} {own}");
        Some((reading.to_string(), Found { name, case }))
    };
    lines(asks::OPEN).filter_map(read).collect()
}

/// All of them
pub fn all() -> Vec<Found> {
    let mut all = Vec::new();
    let mut add = |name: String, text: String| {
        let case = crate::answer::Case {
            text,
            ..Default::default()
        };
        all.push(Found { name, case });
    };
    for own in lines(STEPS) {
        add(format!("step {own}"), around("", &own));
    }
    for own in lines(ITEMS) {
        let (items, steps) = own.split_once(" @@ ").unwrap_or((&own, ""));
        add(format!("item {own}"), around(items, steps));
    }
    for own in lines(asks::STEPS) {
        let (items, steps) = own.split_once("@@ ").expect("items and steps");
        add(format!("step {own}"), around(items, steps));
    }
    for own in lines(asks::BUILDS) {
        let (items, steps) = own.split_once("@@ ").expect("items and steps");
        add(format!("build {own}"), asks::built(items, steps));
    }
    for (name, text) in FILES {
        add(name.into(), text.into());
    }
    for long in [397, 398, 399, 1997, 1998, 1999, 2000, 2001] {
        let letters = "a".repeat(long);
        add(
            format!("{long} letters"),
            around(&format!("let long = \"{letters}\""), "dbg(long)"),
        );
        add(
            format!("{long} letters in brackets"),
            around("", &format!("dbg(\"{letters}\")")),
        );
    }
    for deep in [5, 30, 60, 100, 200, 300, 1000] {
        let nested =
            |open: &str, close: &str| format!("dbg({}1{})", open.repeat(deep), close.repeat(deep));
        add(format!("{deep} brackets"), around("", &nested("(", ")")));
        add(format!("{deep} signs"), around("", &nested("-", "")));
        add(format!("{deep} lists"), around("", &nested("[", "]")));
        add(format!("{deep} blocks"), around("", &nested("{ ", " }")));
        let sum = vec!["1"; deep].join(" + ");
        add(
            format!("a sum of {deep}"),
            around("", &format!("dbg({sum})")),
        );
        let calls = ".abs()".repeat(deep);
        add(
            format!("{deep} calls"),
            around("", &format!("dbg(1{calls})")),
        );
        let functions: String = (1..deep)
            .map(|own| format!("fn f{own}() -> Int {{ f{}() + 1 }}\n", own - 1))
            .collect();
        let functions = format!("fn f0() -> Int {{ 0 }}\n{functions}");
        let steps = format!("dbg(f{}())", deep - 1);
        add(format!("{deep} functions"), around(&functions, &steps));
        let ifs = "if width > 1mm { ".repeat(deep);
        let steps = format!("{ifs}dbg(1){}", " }".repeat(deep));
        add(format!("{deep} conditions"), around("", &steps));
    }
    for own in lines(rules::RULES) {
        // what the caller says, and the items
        let (sizes, items) = own.split_once("@@ ").expect("sizes and items");
        let steps = "dbg(1)\n dbg(wall)\n dbg(count)\n dbg(lid)\n dbg(word)\n dbg(fit)";
        let inputs = rules::INPUTS;
        let text = around(&format!("{inputs}{items}"), steps);
        let sizes = sizes.split_whitespace().map(String::from).collect();
        let case = Case {
            text,
            sizes,
            ..Case::default()
        };
        let name = format!("rule {own}");
        all.push(Found { name, case });
    }
    all
}
