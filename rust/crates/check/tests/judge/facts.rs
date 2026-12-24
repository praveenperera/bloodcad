//! Facts about one part: what is there holds, and what is not there tells what is

use std::f64::consts::PI;

use crate::asking::{cup, expect_right, expect_told, expect_wrong, lathe, shifted, told, wrongs};
use crate::shapes::{Shape, all, block};

const CUBE: [f64; 3] = [10.0; 3];
const ORIGIN: [f64; 3] = [0.0; 3];

#[test]
fn every_kind_of_fact_about_one_part_holds_where_it_is_true() {
    let lines = "within 0.05
bounds -10 -10 0 to 10 10 12
size 20 20 12
volume pi*(100*12-16*9)
bodies 1
tunnels 0
solid at 0 0 from 0 to 3
solid along x at 0 6 from +-4 to +-10
solid at 0 0 1.5, 7 0 6
air at 0 0 from 3 to out
hole d 8 at 0 0 from 3 to 12 flat
post d 20 at 0 0 from 0 to 12
wall 3 at 0 0 1.5
wall min 2.9
face at 0 0 3 facing z
face at +-10 0 6 facing +-1 0 0
edge sharp at 10 0 12
cut z 6 area pi*84 outlines 1 holes 1 from -10 -10 to 10 10
farthest r 10 at 0 0 from 1 to 11
nearest d 8 at 0 0 from 4 to 11
overhang max 0
bed min 313";
    let said = told(&[("cup", cup())], lines);
    assert!(
        !said.contains("FAIL") && said.ends_with("\nall 22 facts hold\n"),
        "{said}"
    );
    // each answer has a line for what was asked and one for what was found
    for part in [
        "\nok      4 volume pi*(100*12-16*9)\n          3315.154 mm3\nok      5 bodies 1\n          1\n",
        "\nok     15 face at 0 0 3 facing z\n          at 0, 0, 3, facing 0, 0, 1\n",
        "\nok     22 bed min 313\n          313.935 mm2\n",
    ] {
        assert!(said.contains(part), "{said}");
    }
}

#[test]
fn a_wrong_fact_tells_what_is_there_instead() {
    // one line for each kind of mistake, and what the judge says to it
    expect_wrong(
        &[("cup", cup())],
        &[
            (
                "bounds -10 -10 0 to 10 10 14",
                "-10, -10, 0 to 10, 10, 12|its highest z is 12, not 14",
            ),
            ("size 20 21 12", "20, 20, 12|it is 20 mm along y, not 21"),
            ("volume 4000", "3315.154 mm3"),
            ("volume 3300 within 0.1%", "3315.154 mm3"),
            ("bodies 2", "1"),
            ("tunnels 1", "0"),
            (
                "solid at 0 0 from 0 to 4",
                "on the line at 0, 0, material does not go from 0 to 4. The nearest material goes from 0 to 3",
            ),
            (
                "air along x at 0 6 from -4 to 5",
                "on the line at 0, 6, air does not go from -4 to 5. The nearest air goes from -4 to 4, and all material on this line from -10 to -4, 4 to 10",
            ),
            (
                "air at 0 0 1",
                "there is material at 0, 0, 1. The surface is 1 mm away, at 0, 0, 0",
            ),
            (
                "solid at 0 0 1, 0 0 4",
                "there is air at 0, 0, 4. The surface is 1 mm away, at 0, 0, 3|1 of 2 are right",
            ),
            (
                "hole d 8.8 at 0 0 from 3 to 12",
                "no such hole at 0, 0 in the middle of 3 to 12. There is one of d 8 at 0, 0",
            ),
            (
                "hole d 8 at 2 0 from 3 to 12",
                "no such hole at 2, 0 in the middle of 3 to 12. There is one of d 7.997 at 0, 0",
            ),
            (
                "hole d 8 at 0 0 from 2 to 12",
                "hole at 0, 0: its wall goes from 3 to 12, not from 2 to 12. (With `out` as an end, any end is right)",
            ),
            (
                "hole d 8 at 0 0 from 3 to 12 through",
                "the hole at 0, 0 does not go through, there is material at 0, 0, 1.5",
            ),
            (
                "hole hex 8 at 0 0 from 3 to 12",
                "no such hole at 0, 0 in the middle of 3 to 12. The nearest there is d 7.998 at 0, 0",
            ),
            (
                "wall 4 at 0 0 1.5",
                "the wall is 3 mm at 0, 0, 1.5, from 0, 0, 0 to 0, 0, 3",
            ),
            (
                "wall min 3.5",
                "a wall is only 3 mm thick at 0.267, -0.156, 1.5",
            ),
            (
                "face at 0 0 4 facing z",
                "no surface at 0, 0, 4. The nearest is 1 mm away, at 0, 0, 3",
            ),
            (
                "face at 0 0 3 facing -z",
                "the surface at 0, 0, 3 faces 0, 0, 1, which is 180 degrees off",
            ),
            ("edge round 2 at 10 0 12", "the edge at 10, 0, 12 is sharp"),
            (
                "cut z 6 area 300 holes 0",
                "263.705 mm2, 1 outline, 1 hole, from -10, -10 to 10, 10|its holes: d 7.998 at 0, 0",
            ),
            (
                "cut z 20 outlines 1",
                "the cut goes through nothing. The part reaches from z 0 to 12",
            ),
            (
                "teeth 12 d 18 wide 2 at 0 0 from 1 to 11",
                "at r 9 around 0, 0 are 0 teeth at 1.5 along the axis, not 12",
            ),
            (
                "thread r 9 rise 2 wide 1 at 0 0 from 1 to 11",
                "at r 9 around 0, 0 no ridge is 1 mm wide. The one nearest to the middle is 10 mm wide",
            ),
            (
                "overhang max 0 up -z",
                "50.23 mm2, the largest piece at 2.63, 0.434, 3",
            ),
            ("bed min 400", "313.935 mm2"),
        ],
    );
}

#[test]
fn widening_holes_roundings_and_slanted_lines() {
    // a disk with a countersink of 90 degrees, a bevel of 1 mm below and a rounding of 2 mm above
    let mut outline = vec![(2.0, 0.0), (9.0, 0.0), (10.0, 1.0), (10.0, 6.0)];
    outline.extend((1..=12).map(|k| {
        let (s, c) = (f64::from(k) * PI / 24.0).sin_cos();
        (8.0 + 2.0 * c, 6.0 + 2.0 * s)
    }));
    outline.extend([(4.0, 8.0), (2.0, 6.0)]);
    let disk = [("disk", lathe(&outline))];
    expect_right(
        &disk,
        "tunnels 1
hole d 4 at 0 0 from 0 to 6 through
hole d 4 to 8 at 0 0 from 6 to 8
hole d 8 to 4 at 0 0 from 8 to 6
post d 18 to 20 at 0 0 from 0 to 1
edge bevel 1 at 10 0 0
edge round 2 at 10 0 8
face at 3 0 7 facing -1 0 1
solid from 5 0 -1 to 5 0 9 within 1.01
hole d 4 at 0 0 0 along 0 0 1 from 0 to 6",
    );
    expect_wrong(
        &disk,
        &[
            (
                "hole d 4 to 9 at 0 0 from 6 to 8",
                "no such hole at 0, 0 from 6 to 8. At 6.2 it should be d 4.5, and there is d 4.399 at 0, 0. At 7.8 it should be d 8.5, and there is d 7.6 at 0, 0",
            ),
            (
                "edge bevel 2 at 10 0 0",
                "the edge at 10, 0, 0 has its surface 0.707 mm away, as with a radius of 1.707 or a bevel of 1",
            ),
            (
                "edge round 3 at 10 0 8",
                "the edge at 10, 0, 8 has its surface 0.828 mm away, as with a radius of 2 or a bevel of 1.172",
            ),
            (
                "edge sharp at 10 0 8",
                "the edge at 10, 0, 8 has its surface 0.828 mm away, as with a radius of 2 or a bevel of 1.172",
            ),
            (
                "face at 3 0 7 facing z",
                "the surface at 3, 0, 7 faces -0.707, 0.023, 0.707, which is 45.015 degrees off",
            ),
            (
                "hole d 4 at 0 0 from 0 to 6 flat",
                "hole at 0, 0: no end is flat all over. it is open at 0, and it is open at 6",
            ),
        ],
    );
}

#[test]
fn a_radius_counts_on_all_of_the_surface_between_two_heights() {
    // a thin shoulder near the lower end, a taper and a pin with a disk on its end
    let shoulder = [(
        "a",
        lathe(&[
            (0.0, 0.0),
            (5.0, 0.0),
            (5.0, 0.2),
            (15.0, 0.2),
            (15.0, 0.4),
            (5.0, 0.4),
            (5.0, 10.0),
            (0.0, 10.0),
        ]),
    )];
    expect_wrong(
        &shoulder,
        &[(
            "farthest r 5 at 0 0 from 0 to 10",
            "the farthest surface is r 15 at 13.858, 5.74, 0.2, not at r 5",
        )],
    );
    expect_right(
        &shoulder,
        "farthest r 15 at 0 0 from 0 to 10\nfarthest r 5 at 0 0 from 0.4 to 10\nnearest r 5 at 0 0 from 0.4 to 10",
    );
    expect_right(
        &[(
            "a",
            lathe(&[(0.0, 0.0), (5.0, 0.0), (15.0, 10.0), (0.0, 10.0)]),
        )],
        "farthest r 15 at 0 0 from 0 to 10\nnearest r 5 at 0 0 from 0 to 10",
    );
    // the top lies 0.04 mm low, which is within the tolerance
    expect_right(
        &[(
            "a",
            lathe(&[(0.0, 0.0), (5.0, 0.0), (5.0, 9.96), (0.0, 9.96)]),
        )],
        "nearest r 5 at 0 0 from 0 to 10",
    );
    // a floor in between is the nearest surface
    expect_wrong(
        &[("cup", cup())],
        &[(
            "nearest d 8 at 0 0 from 2 to 11",
            "the nearest surface is r 0 at 0, 0, 3, not at r 4",
        )],
    );
}

#[test]
fn a_hole_with_something_in_it_is_none() {
    let core = [(
        "a",
        lathe(&[
            (0.0, 0.0),
            (8.0, 0.0),
            (8.0, 8.0),
            (5.0, 8.0),
            (5.0, 3.0),
            (4.5, 3.0),
            (4.5, 8.0),
            (0.0, 8.0),
        ]),
    )];
    let why = "the hole at 0, 0 is not empty, there is material at 0, 0, 5.5. (A groove around something is a `ring`)";
    expect_wrong(
        &core,
        &[
            ("hole d 10 at 0 0 from 3 to 8", why),
            ("hole d 10 at 0 0 from 3 to 8 flat", why),
        ],
    );
    expect_right(
        &core,
        "hole d 10 at 0 0 from 3 to 8 ring\npost d 9 at 0 0 from 3 to 8",
    );
    // the ends of a hole that widens may come in any order
    let cone = [(
        "a",
        lathe(&[(2.0, 0.0), (8.0, 0.0), (8.0, 3.0), (4.0, 3.0)]),
    )];
    expect_right(
        &cone,
        "hole d 4 to 8 at 0 0 from 0 to 3 through\nhole d 8 to 4 at 0 0 from 3 to 0 through",
    );
}

#[test]
fn a_hole_or_a_post_that_leans_tells_how_to_ask_for_it() {
    let socket = [(
        "a",
        lathe(&[(25.0, 0.0), (32.0, 0.0), (30.0, 40.0), (26.0, 40.0)]),
    )];
    let hint = "The wall is a cone there, from d 50 at 0 to d 52 at 40. `hole d 50 to 52` checks that, and `nearest` \
                instead of `hole` checks how narrow it gets";
    for line in [
        "hole d 50 at 0 0 from 0 to 40 through",
        "hole d 51 at 0 0 from 0 to 40",
        "hole r 20 at 0 0 from 0 to 40",
    ] {
        let said = wrongs(&socket, line);
        assert!(said.contains(hint) && !said.contains('|'), "{said}");
    }
    let said = wrongs(&socket, "post d 64 at 0 0 from 40 to 0");
    let hint = "from d 60 at 40 to d 64 at 0. `post d 60 to 64` checks that, and `farthest`";
    assert!(said.contains(hint), "{said}");
    expect_right(
        &socket,
        "hole d 50 to 52 at 0 0 from 0 to 40 through
post d 60 to 64 at 0 0 from 40 to 0
nearest d 50 at 0 0 from 0 to 40
farthest d 64 at 0 0 from 0 to 40",
    );
    // a bell is no cone, and a hole that is just too wide leans nowhere
    let bell = [(
        "a",
        lathe(&[
            (5.0, 0.0),
            (20.0, 0.0),
            (20.0, 20.0),
            (15.0, 20.0),
            (10.0, 15.0),
            (7.0, 10.0),
            (6.0, 5.0),
        ]),
    )];
    let said = wrongs(&bell, "hole d 10 at 0 0 from 0 to 20");
    let hint = "The wall leans there, with d 10.8 near 0 and d 26 near 20. `nearest`";
    assert!(said.contains(hint) && !said.contains("cone"), "{said}");
    let said = wrongs(&[("cup", cup())], "hole d 9 at 0 0 from 3 to 12");
    assert!(
        said.starts_with("no such hole") && !said.contains("wall"),
        "{said}"
    );
}

#[test]
fn a_small_piece_of_an_edge_has_to_be_there() {
    let disk = [(
        "a",
        lathe(&[(0.0, 0.0), (15.0, 0.0), (15.0, 3.0), (0.0, 3.0)]),
    )];
    for line in [
        "hole d 10 at 50 50 1 along 1 0 1 arc 15",
        "post d 30 at 40 0 from 0 to 3 arc 5",
    ] {
        expect_told(&disk, line, &["no such "]);
    }
    expect_right(&disk, "post d 30 at 0 0 from 0 to 3 arc 5");
}

#[test]
fn a_sharp_edge_is_one_where_two_faces_meet() {
    let disk = [(
        "a",
        lathe(&[(0.0, 0.0), (15.0, 0.0), (12.0, 3.0), (0.0, 3.0)]),
    )];
    expect_right(
        &disk,
        "edge sharp at 15 0 0 angle 45\nedge sharp at 12 0 3 angle 135",
    );
    expect_wrong(
        &disk,
        &[
            (
                "edge sharp at 5 5 0",
                "there is no edge at 5, 5, 0, the surface goes on without a corner",
            ),
            (
                "edge sharp at 15 0 0",
                "the faces at 15, 0, 0 meet at 45.015 degrees, not 90",
            ),
        ],
    );
}

#[test]
fn the_area_of_a_cut_has_its_own_tolerance() {
    let cube = [("a", block(CUBE, ORIGIN))];
    expect_right(
        &cube,
        "cut z 5 area 90 within 11\ncut z 5 area 95 within 6%\ncut z 5 area 100 from 0 0 to 10 10.5 within 0.6",
    );
    expect_told(
        &cube,
        "cut z 5 area 95 from 0 0 to 10 10 within 6",
        &["FAIL "],
    );
    for line in [
        "cut z 5 area min 90 within 1%",
        "cut z 5 outlines 1 within 3%",
        "cut z 5 outlines 1 within 1",
        "cut z 5 from 0 0 to 10 10 within 1%",
    ] {
        expect_told(&cube, line, &["`within` finds nothing here"]);
    }
}

#[test]
fn a_triangle_without_area_is_no_fault() {
    // one edge gets a point in its middle on one side, and a triangle without area closes the gap
    let (a, b, middle) = (ORIGIN, [10.0, 0.0, 0.0], [5.0, 0.0, 0.0]);
    let mut solid = block(CUBE, ORIGIN);
    let (at, other) = solid
        .iter()
        .enumerate()
        .find_map(|(i, t)| {
            (0..3)
                .find(|&k| t[k] == a && t[(k + 1) % 3] == b)
                .map(|k| (i, t[(k + 2) % 3]))
        })
        .expect("a side of the cube has this edge");
    solid.splice(
        at..=at,
        [[a, middle, other], [middle, b, other], [a, b, middle]],
    );
    let said = told(&[("a", solid)], "bodies 1\nvolume 1000");
    assert!(
        said.starts_with(
            "ok        a: closed and clean. Triangles without area, which do no harm: 1\n"
        ) && said.ends_with("all 3 facts hold\n"),
        "{said}"
    );
}

#[test]
fn the_bodies_of_one_file_get_names() {
    let both = [("both", all(&[cup(), block([4.0; 3], [-2.0, -2.0, 5.0])]))];
    expect_right(
        &both,
        "bodies 2
body cup at 7 0 6
body core at 0 0 7
gap cup core min 1
free core slide 0 0 20
part core
size 4 4 4",
    );
    expect_wrong(
        &both,
        &[(
            "body cup at 7 0 20\npart cup\nbodies 1",
            "there is no material at 7, 0, 20. The nearest begins 8 mm away, at 7, 0, 12|the body `cup` was not found, \
             so nothing can be said about it",
        )],
    );
}

#[test]
fn what_finds_nothing_to_measure_does_not_hold() {
    expect_wrong(
        &[("cup", cup())],
        &[(
            "wall min 1 from 100 100 100 to 110 110 110",
            "no surface lies from 100, 100, 100 to 110, 110, 110, so there is no wall to measure",
        )],
    );
    let two = [(
        "a",
        all(&[block(CUBE, ORIGIN), block(CUBE, [12.0, 0.0, 0.0])]),
    )];
    expect_right(
        &two,
        "body left at 1 1 1\nbody right at 13 1 1\ngap left right 2\ngap all 2",
    );
}

#[test]
fn calculations_places_and_repeats() {
    // six posts around 5, 0
    let post = lathe(&[(0.0, 0.0), (1.5, 0.0), (1.5, 5.0), (0.0, 5.0)]);
    let posts: Vec<Shape> = (0..6)
        .map(|k| {
            let (s, c) = (f64::from(k) * PI / 3.0).sin_cos();
            shifted(&post, [5.0 + 10.0 * c, 10.0 * s, 0.0])
        })
        .collect();
    let posts = [("posts", all(&posts))];
    let lines = "bodies 6
post d 3 at 5+10 0 from 0 to 10/2 times 6 around 5 0
post d 3 at 5+10*cos(60) +-10*sin(60) from 0 to 5
post d 3 at 15 0 times 3 around 5 0 step 60
post d 3 at 5+10*sqrt(0.75)*tan(30) -10*cos(30) times 2 step 0 2*10*cos(30)
solid at 5+10*sin(asin(0.5)) 10*sin(acos(1/2)) 2.5
solid along x at 0 2 from 13.5 to 16.5, -6.5 to -3.5";
    expect_right(&posts, lines);
    // a repeat that goes one further finds nothing there
    expect_told(
        &posts,
        "post d 3 at 15 0 times 3 step 0 1",
        &["1 of 3 are right"],
    );
}
