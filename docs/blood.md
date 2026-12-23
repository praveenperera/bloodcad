# Traps of Blood

What stopped people who wrote their first parts in Blood 0.0.19. `blood guide language` has the rest.

| You see or want | Write |
| --- | --- |
| `untyped_literal: the float literal has no type` | A bare number needs its type: `let width = 0.0f64`. In a list, the first one is enough: `[(-0.5f64, 1.0f64), (0.5, 2.0)]`, `[-1.0f64, 1.0]` |
| ``expected `cad.Loop.polygon<T0>`, found `[cad.V2]` `` | A list made with `for` cannot stand inside a call. Name it first: `let points: Vec<cad.V2> = [cad.v2(x, y) for (x, y) in corners]`, then `polygon(points)` |
| `no method .push on [cad.Solid; 1]` | A list keeps the length that it starts with. Give one that grows a type: `let parts: Vec<cad.Solid> = [first]` |
| `no method .iter` | `for x in list`, or `list.map({ x => ... })` and `list.any({ x => ... })` right on the list |
| A list in order of a decimal number | `sizes.sort()` for a list of `f64`, `parts.sort_by({ a, b => a.volume().cmp(b.volume()) })` for others. There is no `total_cmp` |
| A closure in an `if` | In parentheses: `if walls.any({ w => w > 1.0 })` works, and `if walls.any { w => w > 1.0 }` does not |
| A closure in a variable | It cannot be stored. Write a named `fn`, or put the closure right into the call |
| `use of moved value` | A solid that goes into a list, or into a call that keeps it, is gone afterwards. Give a copy: `cad.cut_all(block, [first.clone(), second])` |
| `wall.size is not bound` after `is .Some(wall)` | The name holds only in that one expression. For later lines, write `let .Some(wall) = part.thinnest_wall()? else { return }` |
| A value is gone after `dbg` | `dbg` takes lists and structs and gives them back: `let parts = dbg(parts)`. Numbers stay |
| `no impl of std.Show` from `dbg` | Most types of `cad` cannot be shown. Show a field: `dbg(closest.distance)` |
| `rejected view_escapes` | The value in the middle of a chain is gone at its end. Name it first: `let made = kit.make<Sizes>([])?`, then `made.checks()` |
| `a place this arm binds is used as a value but never raised` | `catch { e => ... }` works only when the step fails with one type of error. For several, name them as `soft_box` in [agents.md](agents.md#way-of-working) does |
| `no method` on a method that you wrote for `cad.Solid` | A type gets methods only in its own package. Write a function: `fn hollowed(part: cad.Solid)` |
| `duplicate_definition` for a test | A test and a function cannot have the same name |
| `blood lint` advises against `@derive(Copy)` | `Sizes` is larger than 64 bytes, about 8 numbers. Remove it there. The rest of the program stays as it is |

Points are not added with `+`: write `a.plus(b)`, `a.minus(b)`, `a.times(2.0)`, `a.dot(b)`, `a.cross(b)`, `a.len()`, `a.unit()` and `a.distance_to(b)`.
