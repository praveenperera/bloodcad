# Traps of Blood

What tripped up people writing their first parts in Blood 0.0.19. `blood guide language` has the rest.

| You see or want | Write |
| --- | --- |
| `untyped_literal: the float literal has no type` | A bare float needs a type suffix: `let width = 0.0f64`. In a list, annotating the first element is enough: `[(-0.5f64, 1.0f64), (0.5, 2.0)]`, `[-1.0f64, 1.0]` |
| ``expected `cad.Loop.polygon<T0>`, found `[cad.V2]` `` | A list comprehension cannot appear directly inside a call. Bind it first: `let points: Vec<cad.V2> = [cad.v2(x, y) for (x, y) in corners]`, then `polygon(points)` |
| ``expected `]`, found `for` `` | A list comprehension takes one `for`. For pairs, fill a list in two loops: `let holes: Vec<cad.V2> = []`, then `for x in xs { for y in ys { holes.push(cad.v2(x, y)) } }` |
| ``expected `kit.Error<T0, T1>`, found `cad.Solid` `` or ``expected `kit.Chosen<T0, T1>` `` at `kit.step` | It wants the result and not the shape, so `try` goes before the call and `?` only at the end: `kit.step("the bevel", try cad.chamfer(part, edges, .Even(1.0)))?` |
| `no method .push on [...; 1]` | An array literal has fixed length. Give a growing list a `Vec` type: `let parts: Vec<cad.Solid> = [first]` |
| `no method .iter` | `for x in list`, or `list.map({ x => ... })` and `list.any({ x => ... })` directly on the list |
| `` no method `.contains` on `[f64; 2]` `` | A list in place has none: `[1.0f64, 3.0].any({ v => v == x })`. A list with a `Vec` type has it |
| ``a top-level value is a `const` ``, or `unsupported item` | Outside of functions, a value needs `const` and a type: `const WALL: f64 = 2.0` |
| `` `impl` is only for traits ``, or `` `self` is not a name here `` | A method stands alone and names its first argument: `fn Sizes.half(s: Sizes) -> f64 { s.width / 2.0 }`. Call it as `s.half()` |
| A list in order of a decimal number | `sizes.sort()` for a list of `f64`, `parts.sort_by({ a, b => a.volume().cmp(b.volume()) })` for other types. There is no `total_cmp` |
| A closure in an `if`: `trailing brace closure cannot be written` | Put it in parentheses: `if walls.any({ w => w > 1.0 })` works, while `if walls.any { w => w > 1.0 }` does not |
| A closure in a variable | Closures cannot be stored in variables. Write a named `fn`, or pass the closure directly to the call |
| `takes argument 1 by mut, but this argument is view` | A function that changes its argument wants `mut` at the call too: `grow(mut parts)` |
| `no impl of the required trait for std.Vec` at `extend` | It wants an iterator. A list goes onto another with `all.append_copy(more)` for numbers and points, and `all.append_cloned(more)` for solids |
| `a write or mut call needs a place` | Two variables cannot be set at once: write `a = x` and `b = y`, and not `(a, b) = (x, y)`. Only `let (a, b) = ...` takes two |
| ``the operand of `?` is a call that can fail`` | The call cannot fail, so leave out the `?`. Measurements such as `volume()`, `bounds()` and `area()` are of that kind, as are `skips_rest` and `stands` of a movement. `blood show cad.Solid.volume` shows it: a call that can fail has `fails` after its result |
| `rejected extra_struct_field: ...` in a call | Arguments go by their place, never by name. Only an option in `.{ ... }` has a name. To reach a later argument, give those before it: `.None` where the call shows `= .None`, and `cad.Tolerance.standard()` for a tolerance |
| `expected 4 arguments, got 5` or `expected 1 argument, got 2` | Read the two numbers first. If you gave more than expected, one is too many, whatever the rest says. `blood show cad.box` lists them. Most settings belong in the options at the end: `.{ at: ... }` |
| `literal_out_of_range` in `for i in -29..30` | A range counts in `u64`, so it cannot start below zero. Give it a signed type: `for i in -29..30i64` |
| `asin`, `acos`, `atan`, `atan2`, `` no method `.to_degrees` ``, `` no method `.to_radians` `` | `std.f64.asin(x)` and `std.f64.atan2(y, x)` give radians. For degrees, multiply by `180.0 / std.f64.PI`. The other way, `cad.sin_cos_degrees(degrees)` |
| The characters of a string | `for c in text.chars() { ... }`. Compare with `c == '4'`, and get a string back with `std.text.from_scalar(c)` |
| `expected (), found ...` at the end of a test | The last line of a test gives nothing back. Write `let _ = dbg(volume)` |
| A formatter | There is none yet, so `blood fmt` does nothing |
| `expected exactly one build entry: lid/main.blood`, or `cannot derive a default output filename from entry` a file | `blood` takes the name of a program and not its file: `blood build lid.main --dev -o build/lid`, where `lid` is the name in its `package.blood` |

## Values that are gone, and names that are not there

| You see or want | Write |
| --- | --- |
| `use of moved value` | A solid passed into a list or a consuming call is moved. Pass a clone instead: `cad.cut_all(block, [first.clone(), second])` |
| `... is not bound` | There is no such name here. A name that `is .Some(wall)` gives lives only in that expression. For later lines, write `let .Some(wall) = part.thinnest_wall()? else { return }` |
| A value is gone after `dbg` | `dbg` moves lists and structs and returns them: `let parts = dbg(parts)`. Numbers are copied |
| `no impl of std.Show` from `dbg` | `Solid`, `Mesh` and other whole shapes cannot be shown, nor can results that hold one. Print a field: `dbg(repaired.report)`. A list written in place cannot either, and `@derive` does not help there. Put the values into a string: `dbg("$a $b")` |
| `rejected view_escapes` | A temporary value in the middle of a chain is dropped at its end. Bind it first: `let made = kit.make<Sizes>([])?`, then `made.checks()` |
| `a place this arm binds is used as a value but never raised` | `catch { e => ... }` works only when the step fails with one error type. For several, match them by type as `soft_box` in [working.md](working.md#what-costs-the-most-tries) does |
| `no method ... on cad.Solid` | `scripts/guide.sh cad.Solid` lists the methods that exist. You cannot add one: methods can only be added in the type's own package. Write a free function: `fn hollowed(part: cad.Solid)` |
| `println` | It does not exist. `std.sys.Stdio.eprintln(text)` prints a line, in a function with `needs { std.sys.Stdio }` |
| `no method .min on ...`, `no method .max on ...` | Whole numbers have none: `std.num.min(a, b)` and `std.num.max(a, b)` |
| `duplicate_definition` for a test | A test and a function cannot share the same name |
| `blood lint` advises against `@derive(Copy)` | `Sizes` is larger than 64 bytes (about 8 numbers). Remove `@derive(Copy)` there; the rest of the program stays the same |

Points are not added with `+`: write `a.plus(b)`, `a.minus(b)`, `a.times(2.0)`, `a.dot(b)`, `a.cross(b)`, `a.len()`, `a.unit()` and `a.distance_to(b)`.
