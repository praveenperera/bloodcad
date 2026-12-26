//! All faults, by the place of what they break

use super::By::{Kani, Lean, Test, TestIn, Verus};
use super::Fault;

const UNITS: &str = "feruscad-units";
const KERNEL: &str = "feruscad-kernel";
const CHECK: &str = "feruscad-check";
const FILES: &str = "feruscad-files";
const SDK: &str = "feruscad";
/// The numbers of a running model, in a crate that takes in their file
const REAL: &str = "feruscad-proofs-real";
/// The proofs of Lean about units, and their files
const UNITS_IN_LEAN: &str = "proofs/language/units/lean";
const ALGEBRA: &str = "proofs/language/units/lean/Proofs/Dimension.lean";
const LITERAL: &str = "proofs/language/units/lean/Proofs/Literal.lean";
const LIMIT: &str = "proofs/language/units/lean/Proofs/Bounded.lean";

const fn fault(
    name: &'static str,
    file: &'static str,
    change: (&'static str, &'static str),
    by: super::By,
    says: &'static str,
) -> Fault {
    Fault {
        name,
        file,
        change,
        by,
        says,
    }
}

pub(super) const FAULTS: &[Fault] = &[
    fault(
        "a quotient adds the powers",
        "crates/units/src/dimension.rs",
        ("|a, b| a - b", "|a, b| a + b"),
        Kani(
            UNITS,
            "products_and_quotients_have_the_exact_powers_or_are_refused",
        ),
        "is_exact(a.over(b)",
    ),
    fault(
        "a power adds its exponent",
        "crates/units/src/dimension.rs",
        ("a * i16::from(exponent)", "a + i16::from(exponent)"),
        Kani(UNITS, "whole_powers_are_exact_or_refused"),
        "assertion failed",
    ),
    fault(
        "the least number of 8 bits has no size to compare",
        "crates/units/src/dimension.rs",
        (
            "p.unsigned_abs() <= Self::MOST_POWER.unsigned_abs()",
            "p.abs() <= Self::MOST_POWER",
        ),
        Kani(UNITS, "whole_powers_are_exact_or_refused"),
        "attempt to negate with overflow",
    ),
    fault(
        "a root keeps the power of time",
        "crates/units/src/dimension.rs",
        ("self.time / 2", "self.time"),
        Kani(UNITS, "a_root_squared_is_the_dimension_itself"),
        "assertion failed",
    ),
    fault(
        "a sum takes any two quantities",
        "crates/units/src/quantity.rs",
        (
            "self.value + other.expect(self.dimension)?",
            "self.value + other.value",
        ),
        Kani(UNITS, "a_sum_takes_like_quantities_and_no_others"),
        "is_like",
    ),
    fault(
        "a quantity may be infinite",
        "crates/units/src/quantity.rs",
        ("if value.is_finite()", "if !value.is_nan()"),
        Kani(UNITS, "a_sum_takes_like_quantities_and_no_others"),
        "is_like",
    ),
    fault(
        "a difference is the other way round",
        "crates/units/src/quantity.rs",
        (
            "self.value - other.expect(self.dimension)?",
            "other.expect(self.dimension)? - self.value",
        ),
        Kani(UNITS, "a_difference_takes_like_quantities_and_no_others"),
        "is_like",
    ),
    fault(
        "quantities of any kind have an order",
        "crates/units/src/quantity.rs",
        (
            "partial_cmp(&other.expect(self.dimension)?)",
            "partial_cmp(&other.value)",
        ),
        Kani(UNITS, "only_like_quantities_have_an_order"),
        "a.dimension == b.dimension",
    ),
    fault(
        "a quotient has the dimension of a product",
        "crates/units/src/quantity.rs",
        (
            "self.dimension.over(other.dimension)?",
            "self.dimension.times(other.dimension)?",
        ),
        Kani(UNITS, "a_product_and_a_quotient_carry_their_dimension"),
        "is_of(a.over(b)",
    ),
    fault(
        "a quantity becomes any type",
        "crates/units/src/quantity.rs",
        (
            "if self.dimension == expected {",
            "if self.dimension == expected || expected == Dimension::ANGLE {",
        ),
        Kani(UNITS, "a_quantity_becomes_only_the_type_that_it_is"),
        "assertion failed",
    ),
    fault(
        "the smaller one is the larger one",
        "crates/units/src/kinds.rs",
        ("self.0.min(other.0)", "self.0.max(other.0)"),
        Kani(UNITS, "the_smaller_and_the_larger_one_are_one_of_both"),
        "small <= a",
    ),
    fault(
        "a size keeps its sign",
        "crates/units/src/kinds.rs",
        ("Self(self.0.abs())", "Self(self.0)"),
        Kani(UNITS, "a_sign_changes_nothing_else"),
        "a.abs() >= Length::ZERO",
    ),
    fault(
        "a running sum forgets what it had",
        "crates/units/src/kinds.rs",
        ("self.0 += other.0", "self.0 = other.0"),
        Kani(UNITS, "sums_are_those_of_the_stored_numbers"),
        "assertion failed",
    ),
    fault(
        "a running difference adds",
        "crates/units/src/kinds.rs",
        ("self.0 -= other.0", "self.0 += other.0"),
        Kani(UNITS, "differences_are_those_of_the_stored_numbers"),
        "assertion failed",
    ),
    fault(
        "a degree is half a degree",
        "crates/units/src/unit.rs",
        (
            r#""degrees", Dimension::ANGLE, decimal(1, 0)"#,
            r#""degrees", Dimension::ANGLE, decimal(5, 1)"#,
        ),
        Kani(UNITS, "the_stored_units_change_nothing"),
        "assertion failed",
    ),
    fault(
        "a literal is rounded before its unit",
        "crates/units/src/unit.rs",
        (
            "=> count.nearest(digits, places),",
            "=> self.store(count.nearest(1, 0)),",
        ),
        TestIn(
            UNITS,
            "sizes",
            "a_literal_is_the_nearest_number_to_what_it_says",
        ),
        "a_literal_is_the_nearest_number_to_what_it_says",
    ),
    fault(
        "a count is scaled in two steps",
        "crates/units/src/unit.rs",
        (
            "=> scaled(count, digits.into(), ten_to(places)),",
            "=> count * f64::from(digits) / ten_to(places) as f64,",
        ),
        TestIn(UNITS, "sizes", "a_count_is_scaled_with_one_rounding"),
        "assertion",
    ),
    fault(
        "a scaled count is cut off",
        "crates/units/src/unit.rs",
        ("(kept + u128::from(is_up)) as u64", "kept as u64"),
        TestIn(UNITS, "sizes", "a_count_is_scaled_with_one_rounding"),
        "panicked at crates/units/tests/sizes.rs",
    ),
    fault(
        "a tie always goes up",
        "crates/units/src/unit.rs",
        ("(rest == half && kept % 2 == 1)", "rest == half"),
        TestIn(UNITS, "sizes", "a_count_is_scaled_with_one_rounding"),
        "assertion",
    ),
    fault(
        "a whole number on a half goes up",
        "crates/units/src/unit.rs",
        ("(rest == half && kept % 2 == 1)", "rest == half"),
        Kani(UNITS, "a_whole_number_is_rounded_to_the_nearest"),
        "kept % 2 == 0",
    ),
    fault(
        "the point of a unit moves to the right",
        LITERAL,
        (
            "w.exponent - w.behind - s.places",
            "w.exponent - w.behind + s.places",
        ),
        Lean(UNITS_IN_LEAN, "Proofs/Literal.lean"),
        "error",
    ),
    fault(
        "a small power is not cut",
        LITERAL,
        ("max (-(far : Int)) (min t.power far)", "min t.power far"),
        Lean(UNITS_IN_LEAN, "Proofs/Literal.lean"),
        "error",
    ),
    fault(
        "a power is cut where there still are numbers",
        "crates/units/src/text.rs",
        ("FAR: i64 = 1000", "FAR: i64 = 300"),
        TestIn(
            UNITS,
            "sizes",
            "the_ends_of_the_numbers_are_read_as_they_stand",
        ),
        "assertion",
    ),
    fault(
        "zeros in front of a number count",
        "crates/units/src/text.rs",
        (
            "while digits.last() == Some(&b'0') {",
            "while digits.is_empty() {",
        ),
        TestIn(
            UNITS,
            "sizes",
            "the_ends_of_the_numbers_are_read_as_they_stand",
        ),
        "assertion",
    ),
    fault(
        "a quotient has no bit for its rest",
        LITERAL,
        (
            "above / down ||| (if above % down = 0 then 0 else 1)",
            "above / down",
        ),
        Lean(UNITS_IN_LEAN, "Proofs/Literal.lean"),
        "error",
    ),
    fault(
        "the rest of a quotient is forgotten",
        "crates/units/src/unit.rs",
        (" | u128::from(product % down != 0)", ""),
        Test(UNITS, "a_rest_far_behind_a_half_still_rounds_up"),
        "assertion",
    ),
    fault(
        "a printed mass is a power of ten off",
        "crates/units/src/quantity.rs",
        (
            "exponent + i32::from(places)",
            "exponent + i32::from(places.max(4))",
        ),
        TestIn(
            UNITS,
            "quantities",
            "printing_gives_a_literal_that_reads_back",
        ),
        "assertion",
    ),
    fault(
        "a step of a model may give an infinite number",
        "crates/lang/src/machine/real.rs",
        ("value.is_finite().then_some", "(!value.is_nan()).then_some"),
        Kani(REAL, "a_step_gives_a_finite_number_or_ends_the_run"),
        "x.is_finite()",
    ),
    fault(
        "a number of a model may be infinite",
        "crates/lang/src/machine/real.rs",
        ("value.is_finite().then_some", "(!value.is_nan()).then_some"),
        Kani(REAL, "a_written_number_is_finite"),
        "assertion failed",
    ),
    fault(
        "a whole number goes through single precision",
        "crates/lang/src/machine/real.rs",
        ("Self(whole as f64)", "Self(f64::from(whole as f32))"),
        Kani(REAL, "a_whole_number_of_a_model_stays_exact_as_a_fraction"),
        "assertion failed",
    ),
    fault(
        "a zero of a model keeps its sign",
        "crates/lang/src/machine/real.rs",
        ("Self(value + 0.0)", "Self(value)"),
        Kani(REAL, "a_step_gives_a_finite_number_or_ends_the_run"),
        "is_same(own, x)",
    ),
    fault(
        "a sign in front of zero stays",
        "crates/lang/src/machine/real.rs",
        ("Self(0.0 - self.0)", "Self(-self.0)"),
        Kani(REAL, "a_written_number_is_finite"),
        "is_sound(-own)",
    ),
    fault(
        "a tiny rest gives the size itself",
        "crates/lang/src/machine/real.rs",
        ("if above < size { above } else { 0.0 }", "above"),
        Kani(REAL, "a_rest_is_at_least_zero_and_below_the_size"),
        "found.get() < size",
    ),
    fault(
        "a rest of no size is zero",
        "crates/lang/src/machine/real.rs",
        (
            "    if rest < 0.0 {",
            "    if rest.is_nan() {\n        0.0\n    } else if rest < 0.0 {",
        ),
        Kani(REAL, "a_rest_of_no_size_ends_the_run"),
        "assertion failed",
    ),
    fault(
        "zero counts as positive",
        "crates/units/src/bounded.rs",
        ("stored > 0.0", "stored >= 0.0"),
        Kani(UNITS, "only_finite_values_above_zero_are_positive"),
        "is_good",
    ),
    fault(
        "the side before the first is the second",
        "crates/kernel/src/ids.rs",
        ("Self(self.0 + 2)", "Self(self.0 + 1)"),
        Kani(KERNEL, "sides_go_around_their_triangle"),
        "assertion failed",
    ),
    fault(
        "two sides of a triangle trade places",
        "crates/kernel/src/ids.rs",
        (
            "$side(first + 1), $side(first + 2)",
            "$side(first + 2), $side(first + 1)",
        ),
        Kani(KERNEL, "a_triangle_has_its_three_sides_and_no_others"),
        "assertion failed",
    ),
    fault(
        "numbers below zero sort backwards",
        "crates/kernel/src/tree.rs",
        ("        !bits\n", "        bits\n"),
        Kani(KERNEL, "ranks_sort_as_numbers_do"),
        "assertion failed",
    ),
    fault(
        "a mask loses a bit",
        "crates/kernel/src/tree.rs",
        ("0x10c3_0c30_c30c_30c3", "0x10c3_0c30_c30c_30c1"),
        Kani(KERNEL, "each_bit_goes_to_the_third_place_of_it"),
        "assertion failed",
    ),
    fault(
        "a joined box ends where the second one does",
        "crates/kernel/src/bounds.rs",
        (
            "high: self.high.high(b.high),\n        }\n    }\n\n    /// Whether all of `b`",
            "high: b.high,\n        }\n    }\n\n    /// Whether all of `b`",
        ),
        Kani(
            KERNEL,
            "a_joined_box_holds_both_and_meets_what_either_meets",
        ),
        "assertion failed",
    ),
    fault(
        "a sign takes the next answer when it has one",
        "crates/kernel/src/exact.rs",
        (
            "if self == Self::Zero { next() }",
            "if self == Self::Plus { next() }",
        ),
        Kani(KERNEL, "signs_keep_their_first_answer"),
        "assertion failed",
    ),
    fault(
        "a sign has the wrong direction",
        "crates/kernel/src/exact.rs",
        (
            "} else if x < 0.0 {\n            Self::Minus",
            "} else if x < 0.0 {\n            Self::Plus",
        ),
        Kani(KERNEL, "a_sign_is_that_of_its_number"),
        "assertion failed",
    ),
    fault(
        "a part may start in its table and end behind it",
        "crates/kernel/src/font/data.rs",
        ("if length > tail.len() {", "if length > self.len() {"),
        Kani(KERNEL, "a_part_of_a_part_lies_in_the_file_or_is_refused"),
        "assertion failed",
    ),
    fault(
        "a search gives the first entry of equal ones",
        "crates/kernel/src/font/data.rs",
        ("if key <= wanted {", "if key < wanted {"),
        Kani(KERNEL, "a_search_finds_the_last_entry_up_to_the_wanted_one"),
        "assertion failed",
    ),
    fault(
        "the checker reads the corners two bytes late",
        "crates/check/src/read/stl.rs",
        ("let at = 12 + 4 * k;", "let at = 14 + 4 * k;"),
        Kani(CHECK, "a_file_is_read_as_it_stands_or_refused"),
        "assertion failed",
    ),
    fault(
        "a sum forgets what it lost of the second number",
        "crates/kernel/src/exact.rs",
        ("(a - (x - v)) + (b - v)", "a - (x - v)"),
        Kani(KERNEL, "a_sum_and_its_rest_are_exact"),
        "assertion failed",
    ),
    fault(
        "corners of one solid forget their pushes",
        "crates/kernel/src/exact.rs",
        (
            "a.push.x != b.push.x",
            "a.moves != b.moves && a.push.x != b.push.x",
        ),
        Kani(KERNEL, "corners_have_one_order_along_x"),
        "assertion failed",
    ),
    fault(
        "a tie is settled by the places again",
        "crates/kernel/src/exact.rs",
        ("a.push.x < b.push.x", "a.at.x < b.at.x"),
        Kani(KERNEL, "corners_have_one_order_along_x"),
        "is_before(a, b) || is_before(b, a)",
    ),
    fault(
        "a file keeps two zeros",
        "crates/kernel/src/in_file.rs",
        ("x as f32 + 0.0", "x as f32"),
        Kani(KERNEL, "a_rounded_number_stays_as_it_is"),
        "assertion failed",
    ),
    fault(
        "a turned copy goes the wrong way round",
        "crates/kernel/src/boolean/assembly.rs",
        ("Turn::One => h.after()", "Turn::One => h.before()"),
        Kani(
            KERNEL,
            "a_copy_has_the_sides_of_its_triangle_in_the_same_circle",
        ),
        "assertion failed",
    ),
    fault(
        "as many triangles as allowed are too many",
        "crates/kernel/src/budget.rs",
        ("triangles > most", "triangles >= most"),
        Kani(KERNEL, "too_many_triangles_are_told_and_never_forgotten"),
        "assertion failed",
    ),
    fault(
        "a limit further out is not asked",
        "crates/kernel/src/budget.rs",
        ("w.look_at(triangles)", "w.look_at(0 * triangles)"),
        Kani(KERNEL, "too_many_triangles_are_told_and_never_forgotten"),
        "assertion failed",
    ),
    fault(
        "two edges share a row",
        "crates/kernel/src/clip.rs",
        (
            "2 * self.edge() + usize::from(self.back)",
            "self.edge() + usize::from(self.back)",
        ),
        Kani(KERNEL, "each_side_of_an_edge_has_a_row_of_its_own"),
        "assertion failed",
    ),
    fault(
        "a bridge leads back to the wrong corner",
        "crates/kernel/src/clip.rs",
        ("self.nodes[b2].prev = nb.prev;", "self.nodes[b2].prev = b;"),
        Kani(KERNEL, "a_bridge_makes_one_loop_of_two_and_keeps_all_edges"),
        "assertion failed",
    ),
    fault(
        "a row is parted at the wrong bit",
        "crates/kernel/src/tree.rs",
        ("k.0 & bit == 0", "k.0 & bit != 0"),
        Kani(KERNEL, "a_row_is_parted_inside_of_itself"),
        "first < middle && middle < end",
    ),
    fault(
        "a mirror keeps the places of the sides",
        "crates/kernel/src/solid.rs",
        (
            "h.triangle().side(2 - h.place())",
            "h.triangle().side(h.place())",
        ),
        Kani(KERNEL, "a_mirror_image_has_its_sides_in_pairs"),
        "is_closed(&mirror.corners, &mirror.pair)",
    ),
    fault(
        "bodies in one place are forgotten when nobody looked",
        "crates/check/src/report.rs",
        ("            .or(why(&self.shared))\n", ""),
        Kani(CHECK, "a_surface_is_clean_only_when_every_question_passed"),
        "assertion failed",
    ),
    fault(
        "a file may be shorter than it says",
        "crates/files/src/glb/chunks.rs",
        ("if whole != data.len()", "if whole < data.len()"),
        Kani(FILES, "chunks_lie_in_the_file_whatever_it_says"),
        "assertion failed",
    ),
    fault(
        "rows may start late and end behind the file",
        "crates/files/src/glb/scene.rs",
        ("+ size > len - skip", "+ size > len"),
        Kani(FILES, "rows_end_before_their_buffer_does"),
        "last + row <= length",
    ),
    fault(
        "a large file has room for one number of three",
        "crates/files/src/glb/scene.rs",
        (
            "let size = width * kind.bytes();",
            "let size = kind.bytes();",
        ),
        Kani(FILES, "rows_end_before_their_buffer_does"),
        "last + row <= length",
    ),
    fault(
        "a row of three numbers has the room of one",
        "crates/files/src/glb/scene.rs",
        (
            "let size = width * kind.bytes();",
            "let size = kind.bytes();",
        ),
        Kani(FILES, "no_row_is_read_from_outside_of_the_file"),
        "index out of bounds",
    ),
    fault(
        "a corner starts in the normal",
        "crates/files/src/stl.rs",
        ("[3, 6, 9].map", "[2, 6, 9].map"),
        Kani(FILES, "corners_come_from_their_places_or_are_refused"),
        "assertion failed",
    ),
    fault(
        "only the axis that is surely the worst is looked at",
        "crates/feruscad/src/verify.rs",
        ("possible[may_be_out] > slack", "possible[is_out] > slack"),
        Kani(SDK, "a_size_holds_when_all_three_axes_surely_fit"),
        "assertion failed",
    ),
    fault(
        "only what a size surely is has to be a number",
        "crates/feruscad/src/verify.rs",
        (
            "sure[axis].is_nan() || possible[axis].is_nan()",
            "sure[axis].is_nan()",
        ),
        Kani(SDK, "a_size_holds_when_all_three_axes_surely_fit"),
        "assertion failed",
    ),
    fault(
        "a mass counts against its density",
        "crates/units/src/kinds.rs",
        (
            "$product(self.0 * other.0)\n            }\n        }\n\n        impl Div",
            "$product(self.0 * -other.0)\n            }\n        }\n\n        impl Div",
        ),
        Kani(SDK, "a_mass_is_never_below_zero"),
        "assertion failed",
    ),
    fault(
        "a density may be negative",
        "crates/kernel/src/mass.rs",
        ("density > 0.0 && density <=", "density <="),
        Kani(SDK, "limits_and_densities_are_finite_and_above_zero"),
        "assertion failed",
    ),
    fault(
        "what is not above the limit is within it",
        "crates/feruscad/src/verify.rs",
        (
            "(high <= limit, low > limit)",
            "(!(high > limit), low > limit)",
        ),
        Kani(SDK, "a_value_that_is_no_number_never_holds"),
        "assertion failed",
    ),
    fault(
        "an error counts only upward",
        "crates/feruscad/src/verify.rs",
        ("(found - error, found + error)", "(found, found + error)"),
        Kani(SDK, "a_verdict_is_about_all_that_a_value_may_be"),
        "least",
    ),
    fault(
        "the most that a value may be has to stay below its limit",
        "crates/feruscad/src/verify.rs",
        (
            "(high <= limit, low > limit)",
            "(high < limit, low > limit)",
        ),
        Kani(SDK, "a_verdict_on_whole_numbers_is_the_exact_one"),
        "assertion failed",
    ),
    fault(
        "a gap goes from far end to far end",
        "crates/feruscad/src/checks.rs",
        ("axis(b.low) - axis(a.high)", "axis(b.high) - axis(a.low)"),
        Kani(SDK, "boxes_with_a_gap_share_no_point"),
        "gap <= 0.0 || p != q",
    ),
    fault(
        "the left edge of the bed is not looked at",
        "crates/feruscad/src/checks/layout.rs",
        (
            "(BedEdge::Left, low.x - b.low.x)",
            "(BedEdge::Left, low.x + b.low.x)",
        ),
        Kani(SDK, "a_box_has_room_exactly_when_it_lies_on_the_bed"),
        "assertion failed",
    ),
    fault(
        "a point that is no number is near",
        "crates/feruscad/src/print/mesh.rs",
        (
            "all(|x| x.abs() <= MOST_DISTANCE)",
            "all(|x| !(x.abs() > MOST_DISTANCE))",
        ),
        Kani(SDK, "a_point_is_rounded_once_or_refused"),
        "assertion failed",
    ),
    fault(
        "places are told apart by half of their bits",
        "crates/kernel/src/in_file/joined.rs",
        ("(x as f32).to_bits()", "x.to_bits() as u32"),
        Kani(KERNEL, "equal_bits_mean_the_same_place"),
        "bits(a) == bits(b)",
    ),
    fault(
        "a search leaves out the first box of each leaf",
        "proofs/code/verus/tree.rs",
        (
            "let mut k = first;\n                    #[cfg_attr(verus_keep_ghost, verus_spec(\n                        invariant",
            "let mut k = first + 1;\n                    #[cfg_attr(verus_keep_ghost, verus_spec(\n                        invariant",
        ),
        Verus("tree"),
        "invariant not satisfied before loop",
    ),
    fault(
        "a node has only the box of its first half",
        "proofs/code/verus/tree.rs",
        ("let bounds = left.join(other);", "let bounds = left;"),
        Verus("tree"),
        "postcondition not satisfied",
    ),
    fault(
        "a fan is walked the wrong way",
        "proofs/code/verus/sides.rs",
        ("k = after(pair[k]);", "k = pair[after(k)];"),
        Verus("sides"),
        "around(pair@, fan.last())",
    ),
    fault(
        "every known point counts as one with a single fan",
        "proofs/code/verus/sides.rs",
        (
            "if old < loose.len() && !loose[old]",
            "if old < loose.len()",
        ),
        Verus("sides"),
        "is_loose(loose@, was[x])",
    ),
    fault(
        "an edge may be used twice in one direction",
        "proofs/code/verus/sides.rs",
        (
            "if side_between(corners, h, from, to).is_some()",
            "if side_between(corners, 0, from, to).is_some()",
        ),
        Verus("sides"),
        "assertion failed",
    ),
    fault(
        "a chain stays on its side of an edge",
        "proofs/code/verus/joins.rs",
        ("at = beyond[beside(row)];", "at = beyond[row];"),
        Verus("joins"),
        "at == seam(joins@, way.last())",
    ),
    fault(
        "the first part loses its place",
        "proofs/code/verus/lists.rs",
        ("let mut at = 0;", "let mut at = 1;"),
        Verus("lists"),
        "invariant not satisfied before loop",
    ),
    fault(
        "every part comes to the first plate",
        "proofs/code/verus/lists.rs",
        ("plates[on].push(piece);", "plates[0].push(piece);"),
        Verus("lists"),
        "assertion failed",
    ),
    fault(
        "a part may change its plate",
        "proofs/code/verus/lists.rs",
        (
            "(before[i].id != now[i].id || before[i].plate != now[i].plate)",
            "(before[i].id != now[i].id)",
        ),
        Verus("lists"),
        "is_same(before[i], now[i])",
    ),
    fault(
        "the code goes to the second half first",
        "crates/kernel/src/tree.rs",
        (
            "TreeKind::Branch { right } => stack.extend([right, i + 1]),\n            }\n        }\n    }\n\n    /// ",
            "TreeKind::Branch { right } => stack.extend([i + 1, right]),\n            }\n        }\n    }\n\n    /// ",
        ),
        Test(
            KERNEL,
            "the_model_for_verus_makes_the_same_tree_and_finds_the_same_boxes",
        ),
        "assertion `left == right` failed",
    ),
    fault(
        "the code gives an old point to every loose fan",
        "crates/kernel/src/solid.rs",
        (
            "if loose.get(old) == Some(&false)",
            "if loose.get(old).is_some()",
        ),
        Test(
            KERNEL,
            "the_model_for_verus_gives_the_same_points_to_the_same_fans",
        ),
        "assertion `left == right` failed",
    ),
    fault(
        "the code takes an edge that three triangles use",
        "crates/kernel/src/solid.rs",
        (
            "if open.insert((from, to), h).is_some() {",
            "if open.insert((from, to), h).is_some() && h.row() % 2 == 0 {",
        ),
        Test(
            KERNEL,
            "the_model_for_verus_pairs_the_same_sides_and_refuses_the_same_surfaces",
        ),
        "assertion `left == right` failed",
    ),
    fault(
        "the code links a side with the near end of its chain",
        "crates/kernel/src/clip.rs",
        (
            "links.push((h, end_of(other)));",
            "links.push((h, end_of(one)));",
        ),
        Test(
            KERNEL,
            "each_side_gets_one_partner_that_leads_back_whatever_lies_between_them",
        ),
        "assertion `left == right` failed",
    ),
    fault(
        "the code forgets a part that is larger than the bed",
        "crates/feruscad/src/plates/pack.rs",
        (
            "stack.found[i] = Some(Found { spot, room: None });\n                plate",
            "plate",
        ),
        Test(
            SDK,
            "every_part_has_one_place_and_the_list_is_that_of_the_model_for_verus",
        ),
        "assertion `left == right` failed",
    ),
    fault(
        "the code lists the parts of a plate backwards",
        "crates/feruscad/src/plates.rs",
        (
            "plates[spot.plate - 1].push(Laid { piece, spot });",
            "plates[spot.plate - 1].insert(0, Laid { piece, spot });",
        ),
        Test(SDK, "plates_hold_the_lists_of_the_model_for_verus"),
        "assertion `left == right` failed",
    ),
    fault(
        "the code forgets a part that a version left out",
        "crates/feruscad/src/plates/order.rs",
        (
            "parts.extend(self.parts.iter().skip(parts.len()).cloned());",
            "parts.extend(self.parts.iter().skip(parts.len() + 1).cloned());",
        ),
        Test(SDK, "orders_follow_each_other_as_in_the_model_for_verus"),
        "assertion `left == right` failed",
    ),
    fault(
        "a product adds one angle more",
        ALGEBRA,
        ("a.angle + b.angle⟩", "a.angle + b.angle + 1⟩"),
        Lean(UNITS_IN_LEAN, "Proofs/Dimension.lean"),
        "omega could not prove the goal",
    ),
    fault(
        "a quotient forgets the angle below the line",
        ALGEBRA,
        ("a.angle - b.angle⟩", "a.angle⟩"),
        Lean(UNITS_IN_LEAN, "Proofs/Dimension.lean"),
        "omega could not prove the goal",
    ),
    fault(
        "a root keeps the power of the angle",
        ALGEBRA,
        ("a.angle / 2⟩", "a.angle⟩"),
        Lean(UNITS_IN_LEAN, "Proofs/Dimension.lean"),
        "omega could not prove the goal",
    ),
    fault(
        "the limit of a power is 13",
        LIMIT,
        ("def most : Int := 12", "def most : Int := 13"),
        Lean(UNITS_IN_LEAN, "Proofs/Bounded.lean"),
        "decide",
    ),
    fault(
        "the limit of a power is 11",
        LIMIT,
        ("def most : Int := 12", "def most : Int := 11"),
        Lean(UNITS_IN_LEAN, "Proofs/Bounded.lean"),
        "omega could not prove the goal",
    ),
    fault(
        "a step past the limit is taken",
        LIMIT,
        (
            "if d.Fits then some d else none",
            "if d.Fits then some d else some d",
        ),
        Lean(UNITS_IN_LEAN, "Proofs/Bounded.lean"),
        "error",
    ),
];
