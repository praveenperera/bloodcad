//! Features on parts from 1 mm to 400 mm, judged by their files and by the volume they change

use std::f64::consts::PI;
use std::fmt::Display;

use bloodcad_check::{Limits, read_bytes};
use bloodcad_kernel::{
    Affine, Axis, BoxPosition, ChamferSize, ChosenEdges, CopyCircle, CopyRow, Direction, DrillHead,
    DrillOptions, ExtrudeOptions, FaceReach, FileMesh, Hand, LoftOptions, Loop, ORIGIN, Plane,
    PlaneName, Profile, RingOptions, RoundOptions, Section, Solid, SweepOptions, SweepSize,
    SweepTwist, Tolerance, TurnOptions, V3, Wire, block, cylinder, extrude_shaped, loft_shaped,
    sphere, sweep, v2, v3,
};
use rayon::prelude::*;

const STANDARD: Tolerance = Tolerance::STANDARD;

const SIZES: [f64; 6] = [1.0, 3.3, 10.0, 47.0, 150.0, 400.0];

/// Everything that is wrong with the parts of one size
struct Judge {
    size: f64,
    faults: Vec<String>,
}

impl Judge {
    fn wrong(&mut self, name: &str, why: impl Display) {
        self.faults.push(format!("{name} at {}: {why}", self.size));
    }

    /// Looks at the file of a part, which has to be clean and to hold all of its volume
    fn part<E: Display>(&mut self, name: &str, made: Result<Solid, E>) -> Option<Solid> {
        let s = match made {
            Ok(s) => s,
            Err(e) => {
                self.wrong(name, e);
                return None;
            }
        };
        // 32-bit numbers are finest near zero
        let near = s.moved(Affine::shift(-s.bounds().center())).unwrap();
        let file = match FileMesh::new([&near]) {
            Ok(file) => file.to_stl(),
            Err(e) => {
                self.wrong(name, e);
                return None;
            }
        };
        let meshes = read_bytes(&file, "part.stl", &Limits::USUAL).unwrap();
        assert_eq!(meshes.len(), 1);
        let report = meshes[0].mesh.report();
        if !report.is_clean() {
            self.wrong(name, format!("{:?}", report.faults()));
        }
        if (report.sum - s.volume()).abs() > 1e-4 * s.volume() {
            self.wrong(
                name,
                format!("{} in the file of {}", report.sum, s.volume()),
            );
        }
        Some(s)
    }

    /// The same, where the volume of the part lies between two others
    fn between<E: Display>(&mut self, name: &str, [low, high]: [f64; 2], made: Result<Solid, E>) {
        if let Some(s) = self.part(name, made)
            && !(low..=high).contains(&s.volume())
        {
            self.wrong(name, format!("{} and not {low} to {high}", s.volume()));
        }
    }

    /// The same, where work on a part changes its volume by an amount, within this share of it
    fn change<E: Display>(
        &mut self,
        name: &str,
        before: &Solid,
        [change, share]: [f64; 2],
        made: Result<Solid, E>,
    ) {
        let (middle, off) = (before.volume() + change, share * change.abs());
        self.between(name, [middle - off, middle + off], made);
    }

    /// The same, where the part is as large as this along the axes
    fn reach<E: Display>(&mut self, name: &str, size: V3, off: f64, made: Result<Solid, E>) {
        if let Some(s) = self.part(name, made) {
            let is = s.bounds().size();
            if (is - size).len() > off {
                self.wrong(name, format!("{is:?} and not {size:?}"));
            }
        }
    }
}

/// Judges the parts of all sizes at once, none of which may have a fault
#[track_caller]
fn assert_right(sizes: &[f64], look: impl Fn(f64, &mut Judge) + Sync) {
    let faults: Vec<String> = sizes
        .par_iter()
        .flat_map(|&size| {
            let mut judge = Judge {
                size,
                faults: Vec::new(),
            };
            look(size, &mut judge);
            judge.faults
        })
        .collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

fn stood(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(ORIGIN)).unwrap()
}

fn rod(radius: f64, height: f64, at: V3, tolerance: Tolerance) -> Solid {
    let options = RoundOptions {
        at,
        tolerance,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// What a round, or a flat, moves at a rim: the area between edge and tool, once around at its
/// middle
///
/// `side` is 1 where that area lies outside of the rim, and -1 inside
fn rim_volume(rim: f64, size: f64, side: f64, is_flat: bool) -> f64 {
    let (area, middle) = if is_flat {
        (0.5, 1.0 / 3.0)
    } else {
        (1.0 - PI / 4.0, (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI))
    };
    2.0 * PI * (rim + side * middle * size) * area * size * size
}

/// All twelve edges of a box from the origin
fn all_edges(s: &Solid) -> ChosenEdges {
    let V3 { x, y, z } = s.bounds().high;
    let (a, b, c) = (0.5 * x, 0.5 * y, 0.5 * z);
    let at = [
        v3(a, 0.0, 0.0),
        v3(a, y, 0.0),
        v3(a, 0.0, z),
        v3(a, y, z),
        v3(0.0, b, 0.0),
        v3(x, b, 0.0),
        v3(0.0, b, z),
        v3(x, b, z),
        v3(0.0, 0.0, c),
        v3(x, 0.0, c),
        v3(0.0, y, c),
        v3(x, y, c),
    ];
    s.edges_at(&at).unwrap()
}

/// Volume of a block with a ball rolled over all of its edges: the block that is smaller by the
/// radius on all sides, and what the ball reaches around it
fn round_block(size: [f64; 3], r: f64) -> f64 {
    let [a, b, c] = size.map(|x| x - 2.0 * r);
    a * b * c
        + 2.0 * r * (a * b + b * c + c * a)
        + PI * r * r * (a + b + c)
        + 4.0 / 3.0 * PI * r * r * r
}

#[test]
fn rounded_and_beveled_blocks_are_sound_at_all_sizes() {
    assert_right(&SIZES, |d, judge| {
        let (x, y, z) = (d, 0.7 * d, 0.5 * d);
        let b = stood(x, y, z);
        let every = all_edges(&b);
        for share in [0.02, 0.11, 0.24] {
            let r = share * d;
            // a prism along each edge between the corners, and a cube less the tetrahedra at each
            let flat = 2.0 * r * r * (x + y + z - 6.0 * r) + 20.0 / 3.0 * r * r * r;
            let soft = b.volume() - round_block([x, y, z], r);
            // facets cut in by up to 0.01 mm, and never as deep as a flat
            let deep = (soft + 0.01 * 1.6 * r * 4.0 * (x + y + z)).min(flat);
            judge.between(
                &format!("round {share}"),
                [b.volume() - deep, b.volume() - 0.999 * soft],
                b.fillet(&every, r, STANDARD),
            );
            judge.change(
                &format!("bevel {share}"),
                &b,
                [-flat, 1e-6],
                b.chamfer(&every, ChamferSize::Even(r), None),
            );
        }
    });
}

/// A plate with a peg and a hole, for outer and inner rims that are all curved
fn pegged_plate(d: f64, t: Tolerance) -> Solid {
    stood(3.0 * d, 2.0 * d, 0.4 * d)
        .union(&rod(0.4 * d, d, v3(d, d, 0.0), t))
        .unwrap()
        .cut(&rod(0.3 * d, d, v3(2.2 * d, d, -0.2 * d), t))
        .unwrap()
}

/// Coarser facets for the largest parts, whose rims have too many of the standard ones for a test
fn facets_for(d: f64) -> Tolerance {
    if d < 400.0 {
        STANDARD
    } else {
        Tolerance::new(0.04, 12.0).unwrap()
    }
}

#[test]
fn a_filled_inner_rim_is_sound_at_all_sizes() {
    assert_right(&SIZES, |d, judge| {
        let t = facets_for(d);
        let part = pegged_plate(d, t);
        let foot = part.edges_at(&[v3(1.4 * d, d, 0.4 * d)]).unwrap();
        let gain = rim_volume(0.4 * d, 0.12 * d, 1.0, false);
        let made = part.fillet(&foot, 0.12 * d, t);
        judge.change("foot", &part, [gain, 0.03], made);
    });
}

#[test]
fn inner_and_outer_rims_rounded_at_once_are_sound_at_all_sizes() {
    assert_right(&SIZES, |d, judge| {
        let t = facets_for(d);
        let part = pegged_plate(d, t);
        let places = [
            v3(1.4 * d, d, 0.4 * d),
            v3(1.4 * d, d, d),
            v3(0.0, d, 0.4 * d),
        ];
        let r = 0.07 * d;
        let change = rim_volume(0.4 * d, r, 1.0, false)
            - rim_volume(0.4 * d, r, -1.0, false)
            - (1.0 - PI / 4.0) * r * r * 2.0 * d;
        let made = part.fillet(&part.edges_at(&places).unwrap(), r, t);
        judge.change("both", &part, [change, 0.03], made);
    });
}

#[test]
fn rounded_and_beveled_outer_rims_are_sound_at_all_sizes() {
    assert_right(&SIZES, |d, judge| {
        let part = pegged_plate(d, STANDARD);
        let places = [
            v3(1.4 * d, d, d),
            v3(2.5 * d, d, 0.4 * d),
            v3(2.5 * d, d, 0.0),
        ];
        let rims = part.edges_at(&places).unwrap();
        let r = 0.09 * d;
        let loss = |is_flat| {
            rim_volume(0.4 * d, r, -1.0, is_flat) + 2.0 * rim_volume(0.3 * d, r, 1.0, is_flat)
        };
        let round = part.fillet(&rims, r, STANDARD);
        judge.change("round rims", &part, [-loss(false), 0.03], round);
        let flat = part.chamfer(&rims, ChamferSize::Even(r), None);
        judge.change("flat rims", &part, [-loss(true), 0.03], flat);
    });
}

#[test]
fn walls_of_0_4_mm_are_sound_at_all_sizes() {
    let wall = 0.4;
    assert_right(&[2.0, 3.3, 10.0, 47.0, 150.0, 400.0], |d, judge| {
        let size = v3(d, 0.7 * d, 0.6 * d);
        let b = stood(size.x, size.y, size.z);
        let soft = b.fillet(&all_edges(&b), 0.1 * d, STANDARD).unwrap();
        let top = [v3(0.5 * d, 0.35 * d, 0.6 * d)];
        let lid = b.faces_at(&top, FaceReach::Smooth).unwrap();
        let inside = (size.x - 2.0 * wall) * (size.y - 2.0 * wall) * (size.z - wall);
        let made = b.shell(&lid, wall, STANDARD);
        judge.change("box", &b, [-inside, 1e-9], made);

        // the space inside has rounds that are smaller by the wall, or none
        let lid = soft.faces_at(&top, FaceReach::Flat).unwrap();
        let [x, y, z] = [size.x, size.y, size.z].map(|a| a - 2.0 * wall);
        let space = round_block([x, y, z], (0.1 * d - wall).max(0.0));
        let made = soft.hollow(wall, STANDARD);
        judge.change("closed", &soft, [-space, 0.01], made);
        // the same space, and what lies between it and the open face. Right under that face the
        // round on its rim may leave more room than the wall is thick
        let whole = soft.volume();
        let over = 0.8 * d * 0.5 * d * wall;
        let made = soft.shell(&lid, wall, STANDARD);
        judge.between(
            "soft box",
            [whole - x * y * z - over, whole - space - 0.5 * over],
            made,
        );

        let (ab, a) = (
            size.x * size.y + size.y * size.z + size.z * size.x,
            size.x + size.y + size.z,
        );
        let more = 2.0 * wall * ab + PI * wall * wall * a + 4.0 / 3.0 * PI * wall * wall * wall;
        let made = b.offset(wall, STANDARD);
        judge.change("skin", &b, [more, 0.03], made);

        let bore = rod(0.3 * d, d, ORIGIN, STANDARD)
            .cut(&rod(0.3 * d - wall, d, ORIGIN, STANDARD))
            .unwrap();
        let lip = bore.edges_at(&[v3(0.3 * d, 0.0, d)]).unwrap();
        let loss = rim_volume(0.3 * d, 0.2, -1.0, false);
        let made = bore.fillet(&lip, 0.2, STANDARD);
        judge.change("lip", &bore, [-loss, 0.03], made);
    });
}

/// Two blocks whose sides are flush
fn step(d: f64) -> Solid {
    stood(d, 0.5 * d, 0.3 * d)
        .union(&stood(0.4 * d, 0.5 * d, 0.7 * d))
        .unwrap()
}

#[test]
fn flush_steps_that_grow_shrink_and_move_are_sound_at_all_sizes() {
    assert_right(&SIZES, |d, judge| {
        let step = step(d);
        let size = v3(d, 0.5 * d, 0.7 * d);
        let wider = |by: f64| size + v3(by, by, by) * 2.0;
        let made = step.offset(0.1 * d, STANDARD);
        judge.reach("grown", wider(0.1 * d), 1e-9 * d, made);
        let made = step.offset(-0.07 * d, STANDARD);
        judge.reach("shrunk", wider(-0.07 * d), 1e-9 * d, made);
        // the side of the step is open, and the wall goes around the rest of its outline
        let side = [v3(0.1 * d, 0.0, 0.1 * d)];
        let side = step.faces_at(&side, FaceReach::Smooth).unwrap();
        let hollow = 0.9 * d * 0.2 * d + 0.3 * d * 0.4 * d;
        let made = step.shell(&side, 0.05 * d, STANDARD);
        judge.change("bath", &step, [-hollow * 0.45 * d, 0.005], made);
        let top = [v3(0.2 * d, 0.25 * d, 0.7 * d)];
        let top = step.faces_at(&top, FaceReach::Smooth).unwrap();
        let more = 0.4 * d * 0.5 * d * 0.2 * d;
        let made = step.move_faces(&top, 0.2 * d, 0.0);
        judge.change("taller", &step, [more, 1e-9], made);
    });
}

#[test]
fn copies_screw_holes_and_sums_of_flush_steps_are_sound_at_all_sizes() {
    assert_right(&SIZES, |d, judge| {
        let step = step(d);
        // blocks that share a face, and blocks that share a corner of it
        let row = step.in_row(CopyRow {
            along: Direction::Y,
            count: 4,
            spacing: 0.5 * d,
        });
        judge.change("row", &step, [3.0 * step.volume(), 1e-9], row);
        let ring = step.in_circle(CopyCircle {
            axis: Axis::default(),
            count: 6,
            degrees: 360.0,
        });
        // each lies over a part of the next one
        let all = 6.0 * step.volume();
        judge.between("ring", [0.5 * all, 0.99 * all], ring);
        let mirrored = step.with_mirror(Plane::named(PlaneName::Yz, 0.0).unwrap());
        judge.change("mirrored", &step, [step.volume(), 1e-9], mirrored);

        let (wide, bore) = (0.1 * d, 0.05 * d);
        let hole = step.drill(&DrillOptions {
            head: DrillHead::Countersink {
                radius: wide,
                degrees: 90.0,
            },
            ..DrillOptions::through(
                v3(0.7 * d, 0.25 * d, 0.3 * d),
                Direction::Z.reversed(),
                bore,
            )
        });
        // the cone is as deep as its radius shrinks
        let deep = wide - bore;
        let cone = PI * deep * (wide * wide + wide * bore + bore * bore) / 3.0;
        let gone = cone + PI * bore * bore * (0.3 * d - deep);
        // a tool may leave a little for its facets, which count much in a hole of 0.1 mm
        judge.change("screw", &step, [-gone, 0.02 + 0.04 / bore * 0.1], hole);

        let ball = sphere(0.05 * d, RingOptions::default()).unwrap();
        let size = step.bounds().size() + ball.bounds().size();
        judge.reach("sum", size, 1e-9 * d, step.minkowski(&ball));
    });
}

fn disc(r: f64) -> Profile {
    Profile::new(Loop::circle(r).unwrap()).unwrap()
}

fn square(r: f64) -> Profile {
    let corners = [v2(-r, -r), v2(r, -r), v2(r, r), v2(-r, r)];
    Profile::new(Loop::polygon(&corners).unwrap()).unwrap()
}

#[test]
fn sweeps_along_paths_are_sound_at_all_sizes() {
    assert_right(&SIZES, |d, judge| {
        let r = 0.1 * d;
        let points = [
            ORIGIN,
            v3(0.3 * d, 0.0, 0.5 * d),
            v3(0.0, 0.4 * d, d),
            v3(0.5 * d, 0.5 * d, 1.6 * d),
        ];
        let path = Wire::through(&points).unwrap();
        // by the rule of Pappus. Facets that stand off by up to 0.01 mm take up to a share of
        // 0.02 / r off the area
        let round = |long: f64| {
            let whole = PI * r * r * long;
            [whole * (1.0 - 0.02 / r - 0.001), whole * 1.001]
        };
        let plain = SweepOptions::default();
        let pipe = sweep(&disc(r), &path, &plain);
        judge.between("pipe", round(path.length()), pipe);
        let options = SweepOptions {
            twist: SweepTwist::Total(90.0),
            size: SweepSize::To(0.5),
            ..SweepOptions::default()
        };
        // the mean square of a size that runs evenly from 1 to 1/2 is 7/12
        let whole = 4.0 * r * r * path.length() * 7.0 / 12.0;
        let bar = sweep(&square(r), &path, &options);
        let slack = 0.01 + 0.02 / r;
        judge.between("bar", [whole * (1.0 - slack), whole * (1.0 + slack)], bar);
        let coil = Wire::helix(0.3 * d, d, 0.5 * d, Hand::Right, TurnOptions::default()).unwrap();
        let pipe = sweep(&disc(r), &coil, &plain);
        judge.between("coil", round(coil.length()), pipe);
    });
}

#[test]
fn bent_and_twisted_bars_tapers_and_lofts_are_sound_at_all_sizes() {
    assert_right(&SIZES, |d, judge| {
        let r = 0.1 * d;
        let area = 4.0 * r * r;
        let near = |volume: f64, share: f64| [volume * (1.0 - share), volume * (1.0 + share)];
        let points = [ORIGIN, v3(0.0, 0.0, d), v3(d, 0.0, d), v3(d, d, d)];
        let path = Wire::lines(&points).unwrap();
        let bent = sweep(&square(r), &path, &SweepOptions::default());
        judge.between("bent", near(3.0 * area * d, 1e-9), bent);
        let twisted = ExtrudeOptions {
            twist: 200.0,
            end_scale: 0.6,
            ..ExtrudeOptions::default()
        };
        // the mean square of a size that runs evenly from 1 to 0.6
        let mean = (1.0 + 0.6 + 0.36) / 3.0;
        let made = extrude_shaped(&square(r), d, &twisted);
        judge.between("twisted", near(area * d * mean, 0.01 + 0.02 / r), made);
        let tapered = ExtrudeOptions {
            taper: 5.0,
            back: 0.2 * d,
            ..ExtrudeOptions::default()
        };
        let tall = 0.7 * d;
        let end = r - tall * bloodcad_kernel::trig::tan(5.0_f64.to_radians());
        let frustum = 4.0 * (r * r + r * end + end * end) * tall / 3.0;
        let made = extrude_shaped(&square(r), 0.5 * d, &tapered);
        judge.between("tapered", near(frustum, 1e-9), made);
        // each slice lies between the disc and the square
        let sections = [
            Section::at_height(square(r), 0.0),
            Section::at_height(disc(r), d),
        ];
        let vase = loft_shaped(&sections, &LoftOptions::default());
        judge.between("vase", [1.05 * PI * r * r * d, 0.95 * area * d], vase);
    });
}
