//! Parts that come from a grid, judged by the triangles in their files

use feruscad_check::{Limits, Mesh as FiledMesh, read_bytes};
use feruscad_kernel::{
    Affine, Axis, Blend, BoxPosition, FieldErrorKind, FileMesh, Graded, Implicit, LatticeSurface,
    LatticeWall, ORIGIN, Ramp, RingOptions, RoundOptions, Sampling, Solid, V3, block, cone,
    cylinder, sphere, v3,
};
use feruscad_stress::cuts::{cut_judge, large_lattice};
use feruscad_stress::dice::Dice;
use feruscad_stress::grown::{Grown, grown_judge};
use rayon::prelude::*;

/// What a program that prints reads in the file of a solid
fn filed(s: &Solid) -> FiledMesh {
    let file = FileMesh::new([s]).unwrap().to_stl();
    let mut meshes = read_bytes(&file, "part.stl", &Limits::USUAL).unwrap();
    assert_eq!(meshes.len(), 1);
    meshes.remove(0).mesh
}

fn assert_clean(s: &Solid) {
    let report = filed(s).report();
    assert!(report.is_clean(), "{:?}", report.faults());
}

/// The greatest distance between two solids, measured from both sides
fn gap(a: &Solid, b: &Solid, spacing: f64) -> f64 {
    let (a, b) = (filed(a), filed(b));
    let there = a.deviation(&b, spacing).unwrap().largest;
    there.max(b.deviation(&a, spacing).unwrap().largest)
}

fn cells(size: f64) -> Sampling {
    Sampling::cell(size).unwrap()
}

fn centered(size: V3) -> Solid {
    block(size, BoxPosition::Center(ORIGIN)).unwrap()
}

#[test]
fn some_seeds_of_every_family_keep_their_promise() {
    // how many of the parts of the first 6 seeds come out at least. The others are too thin for
    // their cells
    let least = [
        (Grown::Offsets, 20),
        (Grown::Mixes, 16),
        (Grown::Formulas, 8),
        (Grown::Lattices, 14),
        (Grown::Sweeps, 6),
        (Grown::Repairs, 11),
        (Grown::Bars, 8),
        (Grown::Blends, 5),
    ];
    assert_eq!(least.map(|(f, _)| f), Grown::ALL);
    for (family, least) in least {
        let verdicts: Vec<_> = (1..7u64)
            .into_par_iter()
            .filter_map(|seed| grown_judge(family, seed).map(|v| (seed, v)))
            .collect();
        for (seed, v) in &verdicts {
            assert!(
                v.faults.is_empty(),
                "{} {seed} {:?}",
                family.name(),
                v.faults
            );
        }
        let made: usize = verdicts.iter().map(|(_, v)| v.made).sum();
        assert!(made >= least, "{} made only {made}", family.name());
    }
}

#[test]
fn edges_of_any_direction_are_rounded_by_less_than_a_cell() {
    let part = centered(v3(12.0, 10.0, 8.0));
    for cell in [1.0, 0.5, 0.25] {
        for turn in [0.0, 13.0, 30.0, 45.0] {
            let turned = Affine::turn_z(turn).then(Affine::turn_x(0.7 * turn));
            let p = part.moved(turned).unwrap();
            let s = p.to_field(cells(cell)).unwrap().to_solid().unwrap();
            assert_clean(&s);
            let off = gap(&p, &s, 0.1);
            assert!(off < 0.91 * cell, "{off} at {cell} and {turn}");
        }
    }
}

#[test]
fn solids_of_1_and_400_mm_are_clean() {
    for size in [1.0, 400.0] {
        let ball = Implicit::sphere(0.3 * size).unwrap();
        let slab = Implicit::block(v3(size, 0.5 * size, 0.4 * size)).unwrap();
        let slab = slab.moved(Affine::turn_z(31.0)).unwrap();
        let shapes = [
            slab.cut(&ball),
            slab.union(&ball),
            slab.smooth_union(&ball, 0.2 * size).unwrap(),
        ];
        for shape in shapes {
            let s = shape.to_solid(Sampling::across(50).unwrap()).unwrap();
            assert_clean(&s);
            assert!(s.bounds().size().x > 0.9 * size);
        }
    }
}

#[test]
fn random_heaps_of_balls_are_clean() {
    let mut d = Dice::new(17);
    for _ in 0..12 {
        let balls = (0..30).map(|_| {
            let at = v3(
                d.between(0.0, 9.0),
                d.between(0.0, 9.0),
                d.between(0.0, 9.0),
            );
            let ball = Implicit::sphere(d.between(0.9, 1.9)).unwrap();
            ball.moved(Affine::shift(at)).unwrap()
        });
        let heap = balls.reduce(|all, ball| all.union(&ball)).unwrap();
        let s = heap.to_solid(cells(0.45)).unwrap();
        assert_clean(&s);
        assert!(s.volume() > 100.0);
    }
}

/// Joins random bars to a block or cuts them out of it. Returns how many a grid kept and refused
///
/// They are a tenth of a cell to three cells wide, and some have one side much wider than the
/// other. Every bar that is kept has to stay in one piece and within 1.6 cells of the real one. One
/// that ends early would be off by more
fn bars(is_round: bool, is_hole: bool, seed: u64) -> (usize, usize) {
    let cell = 0.8;
    let mut d = Dice::new(seed);
    let cases: Vec<(f64, f64, Affine)> = (0..48)
        .map(|n| {
            let wide = cell * d.between(0.1, 3.0);
            let high = cell * d.between(0.1, 3.0);
            let high = if n % 3 == 0 && !is_round { high } else { wide };
            let lean = Affine::turn_y(d.between(0.0, 90.0));
            let turn = Affine::turn_z(d.between(0.0, 360.0));
            let shift = Affine::shift(v3(d.between(0.0, 1.0), d.between(0.0, 1.0), 0.0));
            (wide, high, lean.then(turn).then(shift))
        })
        .collect();
    let kept: Vec<bool> = cases
        .into_par_iter()
        .map(|(wide, high, turn)| {
            let straight = if is_round {
                cylinder(wide / 2.0, 13.0, RoundOptions::default())
            } else {
                let corner = v3(-wide / 2.0, -high / 2.0, 0.0);
                block(v3(wide, high, 13.0), BoxPosition::Corner(corner))
            };
            let bar = straight.unwrap().moved(turn).unwrap();
            let body = centered(v3(9.0, 9.0, 9.0));
            let part = if is_hole {
                body.cut(&bar).unwrap()
            } else {
                body.union(&bar).unwrap()
            };
            match part.to_field(cells(cell)) {
                Ok(field) => {
                    let s = field.to_solid().unwrap();
                    assert_eq!(s.shell_count(), part.shell_count());
                    let off = gap(&part, &s, 0.2);
                    assert!(off < 1.6 * cell, "{off} for a bar of {wide} by {high}");
                    true
                }
                Err(e) => {
                    assert!(matches!(e.kind, FieldErrorKind::TooThin(_)), "{e}");
                    assert!(wide.min(high) < 2.0 * cell, "bars of two cells always fit");
                    false
                }
            }
        })
        .collect();
    let count = kept.iter().filter(|&&k| k).count();
    (count, kept.len() - count)
}

#[test]
fn bars_and_holes_in_any_direction_stay_whole_or_are_refused() {
    for (is_round, is_hole, seed) in [
        (false, false, 5),
        (true, false, 6),
        (false, true, 7),
        (true, true, 8),
    ] {
        let (kept, refused) = bars(is_round, is_hole, seed);
        assert!(kept >= 8 && refused >= 6, "{kept} kept, {refused} refused");
    }
}

#[test]
fn short_pins_in_any_direction_lose_at_most_a_cell_or_are_refused() {
    let mut d = Dice::new(11);
    let (mut kept, mut refused) = (0, 0);
    for _ in 0..60 {
        // sticks out by up to three cells
        let (wide, high) = (d.between(0.1, 2.5), d.between(0.1, 2.5));
        let out = d.between(0.2, 3.0);
        let pin = block(
            v3(wide, high, 3.0 + out),
            BoxPosition::Corner(v3(0.0, 0.0, 1.0)),
        );
        let turn = Affine::shift(v3(d.between(0.0, 1.0), d.between(0.0, 1.0), 0.0))
            .then(Affine::turn_y(d.between(0.0, 90.0)))
            .then(Affine::turn_z(d.between(0.0, 360.0)));
        let body = centered(v3(8.0, 8.0, 8.0));
        let part = body.union(&pin.unwrap()).unwrap().moved(turn).unwrap();
        match part.to_field(cells(1.0)) {
            Ok(field) => {
                kept += 1;
                let off = gap(&part, &field.to_solid().unwrap(), 0.2);
                assert!(off < 1.1, "{off} for a pin of {wide} by {high}");
            }
            Err(e) => {
                refused += 1;
                assert!(matches!(e.kind, FieldErrorKind::TooThin(_)), "{e}");
                assert!(wide.min(high) < 2.0, "pins of two cells always fit");
            }
        }
    }
    assert!(
        kept >= 15 && refused >= 15,
        "{kept} kept, {refused} refused"
    );
}

#[test]
fn a_part_filled_along_its_height_is_clean() {
    let bore = RoundOptions {
        centered: true,
        ..RoundOptions::default()
    };
    let part = centered(v3(20.0, 16.0, 12.0))
        .cut(&cylinder(4.0, 30.0, bore).unwrap())
        .unwrap();
    let ramp = Ramp {
        from: -6.0,
        to: 6.0,
        first: 0.8,
        last: 1.6,
    };
    let wall = LatticeWall::Thick(Graded::along(Axis::default(), ramp).unwrap());
    for surface in [LatticeSurface::Gyroid, LatticeSurface::Diamond] {
        let walls = Implicit::lattice(surface, &Graded::constant(8.0).unwrap(), &wall).unwrap();
        let s = part.infilled(&walls, 1.0, cells(0.4)).unwrap();
        assert_clean(&s);
        assert!(s.volume() < 0.8 * part.volume());
        assert!((filed(&s).report().sum - s.volume()).abs() < 1e-3 * s.volume());
    }
}

#[test]
fn pits_in_a_lattice_come_out_the_same_when_nothing_is_left_out() {
    // with fewer triangles the walls are thinner than two cells
    let part = large_lattice(540_000.0).unwrap();
    let v = cut_judge(&part, 4).unwrap();
    assert_eq!(v.faults, [""; 0]);
    assert_eq!((v.steps, v.kept), (4, 4));
}

/// A box, cylinder, ball or cone of random size around the origin
fn blend_shape(d: &mut Dice, is_turned: bool) -> Solid {
    let sizes = [
        d.between(4.0, 14.0),
        d.between(4.0, 14.0),
        d.between(4.0, 20.0),
    ];
    // whole sizes and steps let some faces lie in one plane
    let [a, b, c] = sizes.map(|x| {
        if is_turned {
            x
        } else {
            2.0 * (x / 2.0).round()
        }
    });
    let upright = RoundOptions {
        centered: true,
        ..RoundOptions::default()
    };
    match d.pick(4) {
        0 => centered(v3(a, b, c)),
        1 => cylinder(a / 2.0, c, upright).unwrap(),
        2 => sphere(a / 2.0 + 1.0, RingOptions::default()).unwrap(),
        _ => cone(a / 2.0 + 1.0, b / 4.0, c, upright).unwrap(),
    }
}

/// Blends random pairs, of which at least `least` have to meet
#[track_caller]
fn check_blends(seed: u64, pairs: usize, is_turned: bool, least: usize) {
    let mut d = Dice::new(seed);
    let mut made = 0;
    for i in 0..pairs {
        let mut p = blend_shape(&mut d, is_turned);
        let mut q = blend_shape(&mut d, is_turned);
        let mut at = d.shift(6.0);
        if is_turned {
            p = p.moved(d.turn()).unwrap();
            q = q.moved(d.turn()).unwrap();
        } else {
            at = v3(at.x.round(), at.y.round(), 0.0);
        }
        let q = q.moved(Affine::shift(at)).unwrap();
        // every other one gets an inner corner
        if i % 2 == 1 {
            let aside = Affine::shift(v3(at.y, -at.x, 0.0));
            let more = blend_shape(&mut d, is_turned).moved(aside).unwrap();
            p = p.union(&more).unwrap();
        }
        let radius = d.between(1.5, 4.0);
        let how = Blend {
            cell: Some(radius / 5.0),
            ..Blend::of(radius)
        };
        let s = match p.blend(&q, how) {
            Ok(s) => s,
            Err(e) => {
                assert_eq!(e.kind, FieldErrorKind::Apart, "pair {i} of {seed}");
                continue;
            }
        };
        let whole = p.union(&q).unwrap();
        let (a, b) = (s.bounds(), whole.bounds());
        assert!((a.low - b.low).len() < 1e-9 && (a.high - b.high).len() < 1e-9);
        assert_eq!(s.shell_count(), whole.shell_count(), "pair {i} of {seed}");
        assert!(s.volume() >= whole.volume());
        assert_clean(&s);
        made += 1;
    }
    assert!(made >= least, "only {made} were made");
}

#[test]
fn blends_of_random_turned_solids_stay_closed_and_within_their_bounds() {
    check_blends(1, 3, true, 2);
    check_blends(3, 3, true, 2);
}

#[test]
fn blends_of_random_upright_solids_stay_closed_and_within_their_bounds() {
    check_blends(2, 8, false, 6);
}
