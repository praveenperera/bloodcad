//! The mistakes. None of them was ever in the code

use super::{Fault, Finder, Group};

pub(super) const GROUPS: &[Group] = &[
    Group {
        file: "crates/kernel/src/exact.rs",
        finder: Finder::Kernel("every_rounded_step_is_that_of_the_proofs"),
        faults: &[
            Fault {
                name: "a sum loses what rounding left over of its first number",
                right: "(x, (a - (x - v)) + (b - v))",
                wrong: "(x, b - v)",
                says: "left: [4708069025047904256, 0]",
            },
            Fault {
                name: "a product splits its numbers one bit off",
                right: "134_217_729.0",
                wrong: "268_435_457.0",
                says: "left: [9223372036873657387, 0]",
            },
            Fault {
                name: "a product adds one of its halves the wrong way",
                right: "- al * bh) - ah * bl))",
                wrong: "- al * bh) + ah * bl))",
                says: "left: [13745137326182169280, 13627853611491917824]",
            },
            Fault {
                name: "the bound of a quick volume is a tenth less",
                right: "(det, 9e-16 * size)",
                wrong: "(det, 8.1e-16 * size)",
                says: "left: [0, 4390216813320971535]",
            },
            Fault {
                name: "one product is missing in the bound of a quick volume",
                right: "u.z.abs() * ((v.x * w.y).abs() + (v.y * w.x).abs())",
                wrong: "u.z.abs() * (v.x * w.y).abs()",
                says: "left: [4618441417868443648, 4391069579219684730]",
            },
            Fault {
                name: "a corner that moves gets another tinier step",
                right: "0.801_463_9",
                wrong: "0.801_463_8",
                says: "left: [4603018311321197206, 4598388641528737802, 4605394163687338299]",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/exact.rs",
        finder: Finder::Kernel("all_answers_are_true_for_one_and_the_same_moved_solid"),
        faults: &[
            Fault {
                name: "the terms with the tinier step are left out",
                right: "const TERMS: u32 = 7;",
                wrong: "const TERMS: u32 = 4;",
                says: "left: 0\n right: 1",
            },
            Fault {
                name: "the tinier step of the third corner is left out",
                right: "for aside in 0..4 {",
                wrong: "for aside in [0, 1, 3] {",
                says: "left: 0\n right: -1",
            },
            Fault {
                name: "two terms of a volume change places",
                right: "    (0..TERMS)\n        .map(|term|",
                wrong: "    [0, 2, 1, 3, 4, 5, 6]\n        .into_iter()\n        .map(|term|",
                says: "left: -1\n right: 1",
            },
            Fault {
                name: "a tie of a line looks at the tinier step first",
                right: "        .or(|| cross(&u.push, &v.push).sign())\n        .or(|| both(cross(&u.aside, &v.at), cross(&u.at, &v.aside)))",
                wrong: "        .or(|| both(cross(&u.aside, &v.at), cross(&u.at, &v.aside)))\n        .or(|| cross(&u.push, &v.push).sign())",
                says: "left: 1\n right: -1",
            },
            Fault {
                name: "a tie of a line forgets that its end moves too",
                right: "both(cross(&u.push, &v.at), cross(&u.at, &v.push))",
                wrong: "cross(&u.at, &v.push).sign()",
                says: "left: -1\n right: 1",
            },
            Fault {
                name: "ties along x go the other way",
                right: "a.push.x < b.push.x",
                wrong: "a.push.x > b.push.x",
                says: "left: true\n right: false",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/exact.rs",
        finder: Finder::Kernel("quick_and_exact_answers_are_for_the_same_settled_corners"),
        faults: &[
            Fault {
                name: "half of the least number counts in an answer",
                right: "from_bits((1023 - 305) << 52)",
                wrong: "from_bits((1023 - 306) << 52)",
                says: "left: Plus\n right: Minus",
            },
            Fault {
                name: "a corner that moves keeps a push that is too small to count",
                right: "push: settled(push),",
                wrong: "push,",
                says: "left: Minus\n right: Zero",
            },
            Fault {
                name: "a corner keeps a place that is too small to count",
                right: "at: settled(at),",
                wrong: "at,",
                says: "left: Minus\n right: Zero",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/exact.rs",
        finder: Finder::Kani("only_what_is_too_small_to_count_turns_into_zero"),
        faults: &[
            Fault {
                name: "all floats: twice the least number counts as zero",
                right: "from_bits((1023 - 305) << 52)",
                wrong: "from_bits((1023 - 304) << 52)",
                says: "Failed Checks: assertion failed: is_settled(given, settled(given))",
            },
            Fault {
                name: "all floats: a number that counts as zero loses its sign",
                right: "{ 0.0 * x } else",
                wrong: "{ 0.0 } else",
                says: "Failed Checks: assertion failed: is_settled(given, settled(given))",
            },
            Fault {
                name: "all floats: the least number that counts turns into zero",
                right: "if x.abs() < LEAST",
                wrong: "if x.abs() <= LEAST",
                says: "Failed Checks: assertion failed: is_settled(given, settled(given))",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/exact.rs",
        finder: Finder::Kani("a_corner_has_only_numbers_that_the_proofs_allow"),
        faults: &[
            Fault {
                name: "all floats: a push stays as it is given",
                right: "push: settled(push),",
                wrong: "push,",
                says: "Failed Checks: assertion failed: is_settled(at, made.at) && is_settled(push, made.push)",
            },
            Fault {
                name: "all floats: a corner at the end of its reach is refused",
                right: "all(|x| x.abs() <= most)",
                wrong: "all(|x| x.abs() < most)",
                says: "is out of reach",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/boolean/cross.rs",
        finder: Finder::Kernel("a_clear_side_is_that_of_the_proofs"),
        faults: &[Fault {
            name: "a clear side of an edge has no margin",
            right: "1e-14 * (one.abs() + two.abs())",
            wrong: "0.0 * (one.abs() + two.abs())",
            says: "failed: [Nudged {",
        }],
    },
    Group {
        file: "crates/kernel/src/exact.rs",
        finder: Finder::Kernel("corners_that_settle_onto_each_other_contradict_nothing"),
        faults: &[Fault {
            name: "corners of two solids can be level along x",
            right: "a.aside().x < b.aside().x",
            wrong: "false",
            says: "left: 4\n right: 0",
        }],
    },
    Group {
        file: "crates/kernel/src/boolean/cross.rs",
        finder: Finder::Kernel("an_edge_crosses_a_triangle_just_where_five_volumes_say_so"),
        faults: &[
            Fault {
                name: "an edge counts on the wrong side of a point",
                right: "Which::First => side < 0,",
                wrong: "Which::First => side > 0,",
                says: "cross/tests.rs",
            },
            Fault {
                name: "edges cross where the first one is above",
                right: "if side.count() * s < 0 { s } else { 0 }",
                wrong: "if side.count() * s > 0 { s } else { 0 }",
                says: "cross/tests.rs",
            },
            Fault {
                name: "a triangle counts on the wrong side of a point",
                right: "let counts = if is_first { side > 0 } else { side < 0 };",
                wrong: "let counts = if is_first { side < 0 } else { side > 0 };",
                says: "cross/tests.rs",
            },
            Fault {
                name: "both sides of an edge see its ends in another order",
                right: "if a < b { [a, b] } else { [b, a] }",
                wrong: "[a, b]",
                says: "cross/tests.rs",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/boolean.rs",
        finder: Finder::Kernel("a_result_surrounds_a_place_as_often_as_the_proofs_say"),
        faults: &[
            Fault {
                name: "a cut keeps what is outside of both",
                right: "Operation::Cut => (1, 0, -1),",
                wrong: "Operation::Cut => (1, 1, -1),",
                says: "round 0 at",
            },
            Fault {
                name: "an overlap is taken for a union",
                right: "Operation::Intersect => (0, 0, 1),",
                wrong: "Operation::Intersect => (1, 1, -1),",
                says: "round 0 at",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/affine.rs",
        finder: Finder::Kernel("maps_are_those_of_the_proofs"),
        faults: &[
            Fault {
                name: "a turn goes the other way",
                right: "v * c + d.cross(v) * s",
                wrong: "v * c - d.cross(v) * s",
                says: "is not Affine {",
            },
            Fault {
                name: "a mirror goes only as far as its plane",
                right: "v3(0.0, 1.0, 0.0) - n * (2.0 * n.y)",
                wrong: "v3(0.0, 1.0, 0.0) - n * n.y",
                says: "is not Affine {",
            },
            Fault {
                name: "the second of two maps leaves the origin out",
                right: "origin: next.point(self.origin),\n        }\n    }\n\n    /// Whether the map turns a solid inside out",
                wrong: "origin: next.vector(self.origin),\n        }\n    }\n\n    /// Whether the map turns a solid inside out",
                says: "is not Affine {",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/solid.rs",
        finder: Finder::Kernel("sides_mirrored_sides_and_volumes_are_those_of_the_proofs"),
        faults: &[
            Fault {
                name: "a mirrored side has the place of another one",
                right: "h.triangle().side(2 - h.place())",
                wrong: "h.triangle().side((4 - h.place()) % 3)",
                says: "left: [0, 2, 1, 0, 1, 3, 0, 4, 2, 2, 4, 1, 1, 4, 3, 3, 4, 0, 10,",
            },
            Fault {
                name: "a mirrored solid keeps its corners in order",
                right: ".flat_map(|t| [0, 2, 1].map(|k| self.corners[t.side(k)]))",
                wrong: ".flat_map(|t| [0, 1, 2].map(|k| self.corners[t.side(k)]))",
                says: "kind: Singular",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/mesh.rs",
        finder: Finder::Kernel(
            "moves_keep_a_solid_closed_and_scale_its_volume_from_wherever_it_is_measured",
        ),
        faults: &[Fault {
            name: "a volume is measured from two places",
            right: "let [a, b, c] = t.map(|p| p - o);",
            wrong: "let [a, b, c] = [t[0], t[1] - o, t[2] - o];",
            says: "det.abs() * s.volume()",
        }],
    },
    Group {
        file: "crates/kernel/src/field/pattern.rs",
        finder: Finder::Kernel("edges_loops_and_ways_of_every_cell_are_those_of_the_proofs"),
        faults: &[
            Fault {
                name: "full corners across a face are joined",
                right: "while is_full(ring[(k + 3) % 4]) {",
                wrong: "while is_full(ring[(k + 3) % 4]) || is_full(ring[(k + 2) % 4]) && k == i {",
                says: "left: [[0, 9, 5, 1, 10, 4]]",
            },
            Fault {
                name: "a loop is split along a face",
                right: "if k > 1 && shares_a_face(0, k) || k + 1 < last && shares_a_face(k, last) {",
                wrong: "if k > 1 && shares_a_face(0, k) {",
                says: "left: [[0, 5, 9,",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/gap.rs",
        finder: Finder::Kernel("least_distances_are_those_of_the_proofs"),
        faults: &[
            Fault {
                name: "two triangles are compared without their sides",
                right: "best = best.min(segment_gap2([p[i], p[(i + 1) % 3]], [q[j], q[(j + 1) % 3]]));",
                wrong: "let _ = j;",
                says: "gap: 2.4000259603995744 is not",
            },
            Fault {
                name: "a side goes through a triangle only from one direction",
                right: "if (h[i] > 0.0) == (h[j] > 0.0) {",
                wrong: "if h[i] <= 0.0 || h[j] > 0.0 {",
                says: "is not 0",
            },
            Fault {
                name: "the first of two segments may be left at its end",
                right: "((uv * t - uw) / uu).clamp(0.0, 1.0)",
                wrong: "((uv * t - uw) / uu).max(0.0)",
                says: "edges: ",
            },
        ],
    },
    Group {
        file: "crates/kernel/src/nearest.rs",
        finder: Finder::Kernel("least_distances_are_those_of_the_proofs"),
        faults: &[Fault {
            name: "a point beside the last side lies above a triangle",
            right: "\n        && n.dot((a - c).cross(p - c)) >= 0.0",
            wrong: "",
            says: "spot: ",
        }],
    },
    Group {
        file: "crates/kernel/src/tolerance.rs",
        finder: Finder::Kernel("facets_leave_the_round_surface_by_what_the_proofs_say"),
        faults: &[Fault {
            name: "a step of a circle is a tenth too long",
            right: "let by_chord = 2.0 * acos(",
            wrong: "let by_chord = 2.2 * acos(",
            says: " with ",
        }],
    },
    Group {
        file: "crates/kernel/src/in_file.rs",
        finder: Finder::Kernel("files_move_a_point_by_what_the_proofs_say"),
        faults: &[Fault {
            name: "the step of a file is told half as wide",
            right: "const STEPS: f64 = 8_388_608.0;",
            wrong: "const STEPS: f64 = 16_777_216.0;",
            says: "<= steps / 2.0",
        }],
    },
    Group {
        file: "crates/check/src/shared.rs",
        finder: Finder::Check("a_look_tries_the_places_of_the_proofs"),
        faults: &[
            Fault {
                name: "a line has a stop shifted past the gap",
                right: "0.5, 0.212, 0.788, 0.02, 0.98, 0.404, 0.596,",
                wrong: "0.5, 0.212, 0.788, 0.02, 0.98, 0.35, 0.596,",
                says: "stops too far apart",
            },
            Fault {
                name: "APART is widened past a tenth",
                right: "pub(crate) const APART: f64 = 0.1;",
                wrong: "pub(crate) const APART: f64 = 0.2;",
                says: "APART is no longer 0.1",
            },
            Fault {
                name: "a ball beside a line touches one face only",
                right: "(m + n) * (-1.0 / open)",
                wrong: "(m + n) * -1.0",
                says: "a ball does not touch both",
            },
            Fault {
                name: "a line ends where one triangle does",
                right: "(p.low.max(q.low), p.high.min(q.high))",
                wrong: "(p.low.max(q.low), p.high)",
                says: "is_shared(share(1.0))",
            },
            Fault {
                name: "no spot lies in the middle of a face",
                right: "[0.34, 0.33, 0.33]",
                wrong: "[0.6, 0.2, 0.2]",
                says: "the spots leave room for 0.22",
            },
        ],
    },
    Group {
        file: "crates/check/src/shared.rs",
        finder: Finder::Check("a_look_finds_every_ball_of_bite_without_dents"),
        faults: &[Fault {
            name: "widest_near gives up when the room is half wider than asked",
            right: "if room < SNUG * self.radius {",
            wrong: "if room < 1.5 * self.radius {",
            says: "dentless pair with bite ball missed",
        }],
    },
    Group {
        file: "crates/check/src/tree.rs",
        finder: Finder::Check("tree_leaving_and_nearest_separate_as_in_the_proofs"),
        faults: &[Fault {
            name: "leaving accepts a way that enters instead of leaving",
            right: "let is_through = level >= -on && steep > level + on;",
            wrong: "let is_through = level >= -on && steep < level + on;",
            says: "leaving: no face found from inside to outside",
        }],
    },
    Group {
        file: "crates/check/src/pocket.rs",
        finder: Finder::Check("touching_and_shares_are_those_of_the_proofs"),
        faults: &[
            Fault {
                name: "touching leaves out the third plane level",
                right: "(bc[x] * i + ca[x] * j + ab[x] * k) / size",
                wrong: "(bc[x] * i + ca[x] * j) / size",
                says: "touching f64",
            },
            Fault {
                name: "Shares::taken forgets the fourth weight complement",
                right: "[i, j, k, N::from(1.0) - i - j - k]",
                wrong: "[i, j, k, N::from(1.0) - i - j]",
                says: "taken f64",
            },
        ],
    },
    Group {
        file: "crates/check/src/pocket.rs",
        finder: Finder::Check("ends_most_behind_and_pivots_hold_as_in_the_proofs"),
        faults: &[
            Fault {
                name: "ends uses half the distance",
                right: ".map(|[x, y, z]| (Point::new(x, y, z) * part, far))",
                wrong: ".map(|[x, y, z]| (Point::new(x, y, z) * part, 0.5 * far))",
                says: "left: 5.0\n right: 10.0",
            },
            Fault {
                name: "most_behind drops the residual corner factor of three",
                right: "let rest = (dot(rest, rest).near().sqrt() / all.near()) * 3.0 * far;",
                wrong: "let rest = (dot(rest, rest).near().sqrt() / all.near()) * 1.0 * far;",
                says: "fell below feasible radius",
            },
            Fault {
                name: "leaving picks the largest ratio instead of the smallest",
                right: ".reduce(|a, b| if b < a { b } else { a })?;",
                wrong: ".reduce(|a, b| if b > a { b } else { a })?;",
                says: "pivot lost dual feasibility",
            },
        ],
    },
    Group {
        file: "crates/check/src/double.rs",
        finder: Finder::Check("double_sums_agree_bit_for_bit_with_the_proofs"),
        faults: &[
            Fault {
                name: "Double::of drops the rounding error",
                right: "Self(sum, low - (sum - high))",
                wrong: "Self(sum, 0.0)",
                says: "Double::of mismatch",
            },
            Fault {
                name: "Double::sum drops the first term error",
                right: "Self(sum, (a - (sum - other)) + (b - other))",
                wrong: "Self(sum, b - other)",
                says: "Double::sum mismatch",
            },
        ],
    },
    Group {
        file: "crates/check/src/facts/steps.rs",
        finder: Finder::Check("a_look_finds_every_ball_of_bite_without_dents"),
        faults: &[Fault {
            name: "stride forgets the factor of two",
            right: "const STRIDE: f64 = 2.0 * (PROMISED - UNSEEN);",
            wrong: "const STRIDE: f64 = PROMISED - UNSEEN;",
            says: "STRIDE",
        }],
    },
    Group {
        file: "crates/check/src/facts/steps.rs",
        finder: Finder::Check("a_gap_is_there_as_long_as_the_proofs_say"),
        faults: &[
            Fault {
                name: "a gap that closes is told to be there too long",
                right: "2.0 * gap / (root - speed)",
                wrong: "gap / -speed",
                says: "left: 4.0\n right: 2.0",
            },
            Fault {
                name: "a movement is told to take twice its time",
                right: "        2.0 * way / least",
                wrong: "        4.0 * way / least",
                says: "left: 4.0\n right: 2.0",
            },
        ],
    },
    Group {
        file: "crates/check/src/facts/steps.rs",
        finder: Finder::Check("no_place_leaves_its_straight_way_by_more_than_the_bend"),
        faults: &[
            Fault {
                name: "a way seen from a body that turns does not bend",
                right: "+ 2.0 * turning * fast +",
                wrong: "+ 0.0 * turning * fast +",
                says: "facts/steps/proven.rs",
            },
            Fault {
                name: "the second body moves the wrong way",
                right: "slide: p.slide - q.slide -",
                wrong: "slide: p.slide + q.slide -",
                says: "facts/steps/proven.rs",
            },
        ],
    },
    Group {
        file: "crates/check/src/facts/steps.rs",
        finder: Finder::Check("a_box_stays_clear_for_the_time_that_is_told"),
        faults: &[Fault {
            name: "all of a box moves as fast as its middle",
            right: "used_up(below, -way - more, s.bend)",
            wrong: "used_up(below, -way, s.bend)",
            says: "is left",
        }],
    },
    Group {
        file: "crates/check/src/facts/steps.rs",
        finder: Finder::Check("a_gap_is_kept_for_the_time_that_is_told"),
        faults: &[Fault {
            name: "a face counts by the corner that stays longest",
            right: ".fold(f64::INFINITY, f64::min)",
            wrong: ".fold(0.0, f64::max)",
            says: "facts/steps/proven.rs",
        }],
    },
    Group {
        file: "crates/check/src/facts/meet.rs",
        finder: Finder::Check("a_look_finds_a_ball_that_is_wider_by_a_third"),
        faults: &[Fault {
            name: "a look asks for a ball that is half wider",
            right: "const BITE: f64 = 0.01;",
            wrong: "const BITE: f64 = 0.015;",
            says: "facts/steps/proven.rs",
        }],
    },
    Group {
        file: "crates/check/src/facts/meet.rs",
        finder: Finder::Check("distances_are_those_of_the_proofs"),
        faults: &[
            Fault {
                name: "a look leaves out the corners of the second triangle",
                right: "            look((self.nearest(b.at[k]), b.at[k]));\n",
                wrong: "",
                says: "0.7071067811865476 is not 0.457495710997814",
            },
            Fault {
                name: "a plane clears twice as far as it is",
                right: "let gap = low.max(-high);",
                wrong: "let gap = 2.0 * low.max(-high);",
                says: "None and 0.457495710997814",
            },
        ],
    },
    Group {
        file: "crates/check/src/farthest.rs",
        finder: Finder::Check("nothing_is_farther_than_the_proven_distance"),
        faults: &[Fault {
            name: "a piece is as far away as its middle",
            right: ".min(far + round)",
            wrong: ".min(far)",
            says: "0.1799690137777014",
        }],
    },
    Group {
        file: "crates/check/src/mesh.rs",
        finder: Finder::Check("distances_are_those_of_the_proofs"),
        faults: &[
            Fault {
                name: "the end of an edge is taken for its start",
                right: "(((uv - ur) / uu).clamp(0.0, 1.0), 1.0)",
                wrong: "((-ur / uu).clamp(0.0, 1.0), 1.0)",
                says: "facts/meet/proven.rs",
            },
            Fault {
                name: "the nearest place slides along the wrong side",
                right: "return self.at[1].along(ac - ab, (d4 - d3)",
                wrong: "return self.at[1].along(ac, (d4 - d3)",
                says: " is not Point {",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Float/Steps.lean",
        finder: Finder::Lean("Proofs.Float.Steps"),
        faults: &[Fault {
            name: "proof: fast_two_sum subtracts the wrong term",
            right: "  let y ← R (b - v)\n  return (x, y)",
            wrong: "  let y ← R (a - v)\n  return (x, y)",
            says: "breaks run_fast_sum",
        }],
    },
    Group {
        file: "proofs/lean/Proofs/Float/Halves.lean",
        finder: Finder::Lean("Proofs.Float.Halves"),
        faults: &[Fault {
            name: "proof: a product splits its numbers one bit off",
            right: "def split : Int := 134217729",
            wrong: "def split : Int := 268435457",
            says: "breaks Near.split_pos",
        }],
    },
    Group {
        file: "proofs/lean/Proofs/Quick.lean",
        finder: Finder::Lean("Proofs.Quick"),
        faults: &[
            Fault {
                name: "proof: the bound of a quick volume is 8.8e-16",
                right: "big 8 - 1 ≤ 89 / 10 ^ 17",
                wrong: "big 8 - 1 ≤ 88 / 10 ^ 17",
                says: "breaks enough",
            },
            Fault {
                name: "proof: the bound of a quick line is 3.3e-16",
                right: "(big (1 + 1 + 1) - 1) ≤ 34 / 10 ^ 17",
                wrong: "(big (1 + 1 + 1) - 1) ≤ 33 / 10 ^ 17",
                says: "breaks near_line",
            },
            Fault {
                name: "proof: numbers of 1e-85 count as zero too",
                right: "if x.abs < two (-305) then 0 else x",
                wrong: "if x.abs < two (-280) then 0 else x",
                says: "breaks settle_near",
            },
            Fault {
                name: "proof: corners of two solids can be level along x",
                right: "else a.aside.x < b.aside.x",
                wrong: "else false",
                says: "breaks is_before",
            },
            Fault {
                name: "proof: a clear side of an edge has a margin of 3.3e-16",
                right: "theorem clear_side {c : Rat} (fc : Fl c) (c0 : 34",
                wrong: "theorem clear_side {c : Rat} (fc : Fl c) (c0 : 33",
                says: "breaks clear_side",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Program.lean",
        finder: Finder::Lean("Proofs.Program"),
        faults: &[
            Fault {
                name: "proof: every corner has a tinier step of its own",
                right: "if p.moves then ASIDE else",
                wrong: "if p.moves then p.push else",
                says: "breaks Corner.along",
            },
            Fault {
                name: "proof: a push stays as it is given",
                right: "⟨settled p.at_, settled p.push,",
                wrong: "⟨settled p.at_, p.push,",
                says: "breaks Corner.Given.sharp",
            },
            Fault {
                name: "proof: the tinier step has no part along x",
                right: "⟨2421545887960395 / 2 ^ 52,",
                wrong: "⟨0,",
                says: "breaks never_level",
            },
            Fault {
                name: "proof: corners in one place answer alike whatever their pushes are",
                right: "(same : a.nudged = b.nudged)",
                wrong: "(same : a.nudged.at_ = b.nudged.at_)",
                says: "breaks one_corner",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Start.lean",
        finder: Finder::Lean("Proofs.Start"),
        faults: &[
            Fault {
                name: "proof: lines that meet may run side by side",
                right: "(lo = 0 ∨ ∃ b ∈ bs, val b lo = val a lo ∧ b.2 < a.2)",
                wrong: "(lo = 0 ∨ ∃ b ∈ bs, val b lo = val a lo ∧ b.2 ≤ a.2)",
                says: "breaks first_time",
            },
            Fault {
                name: "proof: the shared place may lie on both surfaces",
                right: "theorem always_a_start {as bs : List (V3 Rat × Rat)} {z : V3 Rat} (za : ∀ s ∈ as, s.1.dot z < s.2)",
                wrong: "theorem always_a_start {as bs : List (V3 Rat × Rat)} {z : V3 Rat} (za : ∀ s ∈ as, s.1.dot z ≤ s.2)",
                says: "breaks always_a_start",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Nudge.lean",
        finder: Finder::Lean("Proofs.Ties"),
        faults: &[
            Fault {
                name: "proof: the first corner never takes the tiny step",
                right: "(List.range 8).filterMap",
                wrong: "[0, 2, 4, 6].filterMap",
                says: "breaks volume_arms",
            },
            Fault {
                name: "proof: the tinier step comes before the tiny one",
                right: "(term > 3 : Bool)",
                wrong: "(term < 3 : Bool)",
                says: "breaks volume_arms",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Pieces.lean",
        finder: Finder::Lean("Proofs.Pieces"),
        faults: &[
            Fault {
                name: "proof: a cut keeps what is outside of both",
                right: "| .cut => (1, 0, -1)",
                wrong: "| .cut => (1, 1, -1)",
                says: "breaks kept_pieces",
            },
            Fault {
                name: "proof: an edge counts on the wrong side of a point",
                right: "if (if up then side * s < 0 else side * s > 0) then s else 0\n\ntheorem over_by",
                wrong: "if (if up then side * s > 0 else side * s > 0) then s else 0\n\ntheorem over_by",
                says: "breaks ways_around",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Movement.lean",
        finder: Finder::Lean("Proofs.Movement"),
        faults: &[
            Fault {
                name: "proof: a gap that closes is told to be there too long",
                right: "else 2 * gap / (root - speed)",
                wrong: "else gap / (0 - speed)",
                says: "breaks used_up",
            },
            Fault {
                name: "proof: two looks lie 0.03 mm apart",
                right: "(way : before + after ≤ 2/100)\n    (not_one : ∀ p, ¬ Fits (fun x => A (one.back x)) B p (1/200))",
                wrong: "(way : before + after ≤ 3/100)\n    (not_one : ∀ p, ¬ Fits (fun x => A (one.back x)) B p (1/200))",
                says: "breaks free_if_all_is_seen",
            },
            Fault {
                name: "proof: other places of a box are as fast as its middle",
                right: "(p * v - q * u).abs ≤ p.abs * k + q.abs * h := by",
                wrong: "(p * v - q * u).abs ≤ p.abs * k := by",
                says: "breaks spin_in_box",
            },
            Fault {
                name: "proof: free_with_unseen with a stride of 0.02",
                right: "(way : before + after ≤ 4/225)\n    (not_one : ∀ p, ¬ Fits (fun x => A (one.back x)) B p (1/180))",
                wrong: "(way : before + after ≤ 2/100)\n    (not_one : ∀ p, ¬ Fits (fun x => A (one.back x)) B p (1/180))",
                says: "breaks free_with_unseen",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Edges.lean",
        finder: Finder::Lean("Proofs.Edges"),
        faults: &[Fault {
            name: "proof: a segment may be left at its end",
            right: "def clamp (x : Rat) : Rat := if x < 0 then 0 else if 1 < x then 1 else x",
            wrong: "def clamp (x : Rat) : Rat := if x < 0 then 0 else x",
            says: "breaks segment_gap_least",
        }],
    },
    Group {
        file: "proofs/lean/Proofs/Triangles.lean",
        finder: Finder::Lean("Proofs.Triangles"),
        faults: &[
            Fault {
                name: "proof: one pair of sides is left out",
                right: "pointGap thin f a b c,\n    segmentGap thin b c d e, segmentGap thin b c e f,",
                wrong: "pointGap thin f a b c,\n    segmentGap thin b c d e, segmentGap thin b c d e,",
                says: "breaks gap_is",
            },
            Fault {
                name: "proof: one side never goes through the other triangle",
                right: "  if (pierces a b d e f ∨ pierces b c d e f ∨ pierces c a d e f)",
                wrong: "  if (pierces a b d e f ∨ pierces b c d e f ∨ pierces b c d e f)",
                says: "breaks gap_is",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Spot.lean",
        finder: Finder::Lean("Proofs.Spot"),
        faults: &[Fault {
            name: "proof: a place beside one side is taken for the corner",
            right: "if d1 ≤ 0 ∧ d2 ≤ 0 then some a else",
            wrong: "if d1 ≤ 0 then some a else",
            says: "breaks nearest_is_nearest",
        }],
    },
    Group {
        file: "proofs/lean/Proofs/Judge.lean",
        finder: Finder::Lean("Proofs.Judge"),
        faults: &[Fault {
            name: "proof: a piece is as far away as its middle",
            right: ": Near (at3 p q s t) (at3 a b c u) (far + r) := by",
            wrong: ": Near (at3 p q s t) (at3 a b c u) far := by",
            says: "breaks farthest_from_middle",
        }],
    },
    Group {
        file: "proofs/lean/Proofs/Facets.lean",
        finder: Finder::Lean("Proofs.Facets"),
        faults: &[
            Fault {
                name: "proof: a number in a file is a quarter of a step off",
                right: "(h : InFile step x y) : (y - x).abs ≤ step / 2 := by",
                wrong: "(h : InFile step x y) : (y - x).abs ≤ step / 4 := by",
                says: "breaks in_file_close",
            },
            Fault {
                name: "proof: a file takes nothing from a clearance",
                right: "¬ Near x y (gap - (one + two + 266/10000000)) := by",
                wrong: "¬ Near x y (gap - (one + two)) := by",
                says: "breaks clearance_in_files",
            },
            Fault {
                name: "proof: a ball is off by the tolerance once",
                right: "(turnedPlace radius up u v) (one + two) := by",
                wrong: "(turnedPlace radius up u v) two := by",
                says: "breaks round_twice",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Look.lean",
        finder: Finder::Lean("Proofs.Look"),
        faults: &[
            Fault {
                name: "proof: a stop is as good as the best place of the line",
                right: "    Holds C (spot f way back one ((1 - gap) * radius)) ((1 - gap) * radius)",
                wrong: "    Holds C (spot f way back one radius) radius",
                says: "breaks beside_a_stop",
            },
            Fault {
                name: "proof: the middle spot lies closer to one corner",
                right: "[⟨34/100, 33/100, 33/100⟩,",
                wrong: "[⟨40/100, 30/100, 30/100⟩,",
                says: "breaks below_a_face",
            },
            Fault {
                name: "proof: a third face hides a ball from twice as far",
                right: "(close : high < 3/8 * r)",
                wrong: "(close : high < 3/4 * r)",
                says: "breaks third_face_hides",
            },
            Fault {
                name: "proof: a face may cut off a part of the body",
                right: "∀ x, C x → s.1.dot x ≤ s.2) (none_",
                wrong: "∀ x, C x → s.1.dot x ≤ s.2 + 1) (none_",
                says: "breaks may_give_up",
            },
            Fault {
                name: "proof: four planes on one side hold a ball",
                right: "= ⟨0, 0, 0⟩)\n    (ha",
                wrong: "= ⟨0, 0, 1⟩)\n    (ha",
                says: "breaks four_hold",
            },
            Fault {
                name: "proof: exit_exists without q being outside",
                right: "theorem exit_exists {p q : V3 Rat} : ∀ sides : List (V3 Rat × Rat), Behind sides p → ¬ Behind sides q →",
                wrong: "theorem exit_exists {p q : V3 Rat} : ∀ sides : List (V3 Rat × Rat), Behind sides p → True →",
                says: "breaks exit_exists",
            },
            Fault {
                name: "proof: near_face_cuts with a plane normal of any length",
                right: "(unit : n.dot n = 1) (on_plane : n.dot x = level)",
                wrong: "(unit : 0 ≤ n.dot n) (on_plane : n.dot x = level)",
                says: "breaks near_face_cuts",
            },
            Fault {
                name: "proof: stops11 are at most 0.05 apart",
                right: "stops11[i + 1]! - stops11[i]! ≤ 1/10",
                wrong: "stops11[i + 1]! - stops11[i]! ≤ 1/20",
                says: "breaks stops11_apart",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Pocket.lean",
        finder: Finder::Lean("Proofs.Pocket"),
        faults: &[
            Fault {
                name: "proof: touching drops the third plane term",
                right: "((bc.times i).plus ((ca.times j).plus (ab.times k)))",
                wrong: "((bc.times i).plus (ca.times j))",
                says: "breaks touching_touches",
            },
            Fault {
                name: "proof: ends corners lie twice as far out as its faces",
                right: "p.dot p ≤ (3 * far) * (3 * far) := by",
                wrong: "p.dot p ≤ (2 * far) * (2 * far) := by",
                says: "breaks ends_bound",
            },
            Fault {
                name: "proof: most_behind drops the factor of three",
                right: "+ restLen * (3 * far) := by",
                wrong: "+ restLen * far := by",
                says: "breaks most_behind_bounds",
            },
            Fault {
                name: "proof: pivot keeps dual feasibility without the minimum ratio",
                right: "(min1 : 0 < t1 → u0 / t0 ≤ u1 / t1)",
                wrong: "(min1 : 0 < t1 → u0 / t0 ≤ u1 / t1 + 1)",
                says: "breaks pivot_keeps_dual",
            },
            Fault {
                name: "proof: pivot shrinks the radius even when the new plane does not cut",
                right: "(beyond : 0 < next.dot p + r - lnext)",
                wrong: "(beyond : -1 < next.dot p + r - lnext)",
                says: "breaks pivot_shrinks_radius",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Space.lean",
        finder: Finder::Lean("Proofs.Space"),
        faults: &[
            Fault {
                name: "proof: a turn takes the sine for the cosine once",
                right: "(d.times (d.dot v * (1 - c)))",
                wrong: "(d.times (d.dot v * (1 - s)))",
                says: "breaks turn_rigid",
            },
            Fault {
                name: "proof: a mirror goes only as far as its plane",
                right: "V3.minus ⟨0, 1, 0⟩ (n.times (2 * n.y))",
                wrong: "V3.minus ⟨0, 1, 0⟩ (n.times n.y)",
                says: "breaks mirror_rigid",
            },
        ],
    },
    Group {
        file: "proofs/lean/Proofs/Mesh.lean",
        finder: Finder::Lean("Proofs.Mesh"),
        faults: &[Fault {
            name: "proof: a mirrored side has the place of another one",
            right: "let other := pair (3 * (h / 3) + 2 - h % 3)",
            wrong: "let other := pair (3 * (h / 3) + h % 3)",
            says: "breaks swapped_closed",
        }],
    },
    Group {
        file: "proofs/lean/Proofs/Cells.lean",
        finder: Finder::Lean("Proofs.Cells.Loops"),
        faults: &[Fault {
            name: "proof: a line on a face comes back at the wrong corner",
            right: "let k := runStart pattern r 4 i",
            wrong: "let k := i",
            says: "breaks loops_whole",
        }],
    },
    Group {
        file: "proofs/lean/Proofs/Facets.lean",
        finder: Finder::Lean("Audit"),
        faults: &[
            Fault {
                name: "proof: a gap is left with sorry",
                right: "/-- What `facets` asks for",
                wrong: "theorem open_end : (0 : Nat) = 1 := by sorry\n\n/-- What `facets` asks for",
                says: "declaration uses `sorry`",
            },
            Fault {
                name: "proof: an example is left with sorry",
                right: "/-- What `facets` asks for",
                wrong: "example : (0 : Nat) = 1 := by sorry\n\n/-- What `facets` asks for",
                says: "declaration uses `sorry`",
            },
            Fault {
                name: "proof: a gap is left without a warning",
                right: "/-- What `facets` asks for",
                wrong: "set_option warningAsError false in\ntheorem open_end : (0 : Nat) = 1 := by sorry\n\n/-- What `facets` asks for",
                says: "sorryAx",
            },
            Fault {
                name: "proof: a formula is hidden",
                right: "/-- What `facets` asks for",
                wrong: "opaque hidden : Nat\n\n/-- What `facets` asks for",
                says: "is opaque",
            },
            Fault {
                name: "proof: the compiler is trusted",
                right: "/-- What `facets` asks for",
                wrong: "theorem trusting : 2 + 2 = 4 := by native_decide\n\n/-- What `facets` asks for",
                says: "native_decide",
            },
            Fault {
                name: "proof: something is just assumed",
                right: "/-- What `facets` asks for",
                wrong: "axiom assumed : (0 : Nat) = 1\n\n/-- What `facets` asks for",
                says: "is an axiom",
            },
        ],
    },
];
