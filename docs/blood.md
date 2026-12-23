# Traps of Blood

What tripped up people writing their first parts in Blood 0.0.19. `blood guide language` has the rest.

| You see or want | Write |
| --- | --- |
| `untyped_literal: the float literal has no type` | A bare float needs a type suffix: `let width = 0.0f64`. In a list, annotating the first element is enough: `[(-0.5f64, 1.0f64), (0.5, 2.0)]`, `[-1.0f64, 1.0]` |
| ``expected `cad.Loop.polygon<T0>`, found `[cad.V2]` `` | A list comprehension cannot appear directly inside a call. Bind it first: `let points: Vec<cad.V2> = [cad.v2(x, y) for (x, y) in corners]`, then `polygon(points)` |
| `no method .push on [cad.Solid; 1]` | An array literal has fixed length. Give a growing list a `Vec` type: `let parts: Vec<cad.Solid> = [first]` |
| `no method .iter` | `for x in list`, or `list.map({ x => ... })` and `list.any({ x => ... })` directly on the list |
| A list in order of a decimal number | `sizes.sort()` for a list of `f64`, `parts.sort_by({ a, b => a.volume().cmp(b.volume()) })` for other types. There is no `total_cmp` |
| A closure in an `if` | Put it in parentheses: `if walls.any({ w => w > 1.0 })` works, while `if walls.any { w => w > 1.0 }` does not |
| A closure in a variable | Closures cannot be stored in variables. Write a named `fn`, or pass the closure directly to the call |
| `use of moved value` | A solid passed into a list or a consuming call is moved. Pass a clone instead: `cad.cut_all(block, [first.clone(), second])` |
| `wall.size is not bound` after `is .Some(wall)` | The binding lives only in that expression. For later lines, write `let .Some(wall) = part.thinnest_wall()? else { return }` |
| A value is gone after `dbg` | `dbg` moves lists and structs and returns them: `let parts = dbg(parts)`. Numbers are copied |
| `no impl of std.Show` from `dbg` | `Solid`, `Mesh` and other whole shapes cannot be shown, nor can results that hold one. Print a field: `dbg(repaired.report)` |
| `rejected view_escapes` | A temporary value in the middle of a chain is dropped at its end. Bind it first: `let made = kit.make<Sizes>([])?`, then `made.checks()` |
| `a place this arm binds is used as a value but never raised` | `catch { e => ... }` works only when the step fails with one error type. For several, match them by type as `soft_box` in [agents.md](agents.md#way-of-working) does |
| `no method` on a method that you wrote for `cad.Solid` | Methods can only be added in the type's own package. Write a free function: `fn hollowed(part: cad.Solid)` |
| `duplicate_definition` for a test | A test and a function cannot share the same name |
| `blood lint` advises against `@derive(Copy)` | `Sizes` is larger than 64 bytes (about 8 numbers). Remove `@derive(Copy)` there; the rest of the program stays the same |

Points are not added with `+`: write `a.plus(b)`, `a.minus(b)`, `a.times(2.0)`, `a.dot(b)`, `a.cross(b)`, `a.len()`, `a.unit()` and `a.distance_to(b)`.
