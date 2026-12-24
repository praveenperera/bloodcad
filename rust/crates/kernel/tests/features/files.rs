use bloodcad_kernel::{
    Affine, FeatureKind, HoleEnd, Loop, Path, Profile, Solid, Surface, Tolerance, revolve, v2, v3,
};

use super::super::support::{around, assert_at, assert_near, raised, shifted, stood};
use super::parts::{any, funnel, pin, told, turned, without};
use crate::files::{each_file, stored, written};

/// A hole of a drill with a cone for a flat head screw
fn countersunk(radius: f64) -> Solid {
    // one tool, whose cone goes on over the top so that no facet of it lies there
    let tool = turned(&[
        [0.0, -1.0],
        [radius, -1.0],
        [radius, 6.0 - radius],
        [2.0 * radius + 1.0, 7.0],
        [0.0, 7.0],
    ]);
    let plate = stood(30.0, 30.0, 6.0);
    plate.cut(&shifted(&tool, 15.0, 15.0, 0.0)).unwrap()
}

#[test]
fn countersunk_holes_show_in_files_with_three_and_four_decimals() {
    for decimals in [3, 4] {
        for radius in [0.6, 1.0, 1.5, 2.0, 3.0, 5.0] {
            let part = countersunk(radius);
            for degrees in [0.0, 33.0] {
                let turn = Affine::turn_x(degrees);
                let read = written(&part.moved(turn).unwrap(), decimals);
                let read = read.with_surfaces_found(None).unwrap();
                let t = read.topology().unwrap();
                let all = t.features();
                assert_eq!(all.len(), 1, "{decimals} {radius} {degrees}");
                let hole = all.numbered(1).unwrap();
                assert_at(hole.at(), turn.point(v3(15.0, 15.0, 6.0)), 2e-3);
                let FeatureKind::Hole {
                    radius: found,
                    depth,
                    mouth,
                    floor: HoleEnd::Open,
                } = hole.kind()
                else {
                    panic!("{hole}");
                };
                assert_near(found, radius, 1e-3);
                assert_near(depth, 6.0, 2e-3);
                let HoleEnd::Countersink {
                    radius: wide,
                    degrees: lean,
                } = mouth
                else {
                    panic!("{hole}");
                };
                assert_near(wide, 2.0 * radius, 2e-3);
                assert_near(lean, 90.0, 0.05);
            }
            // more slack than needed finds the same hole, and still gives each triangle one face
            let loose = written(&part, decimals);
            let loose = loose.with_surfaces_found(Some(0.002)).unwrap();
            let t = loose.topology().unwrap();
            let is_wall = |s| {
                matches!(s, Surface::Cylinder { radius: r, hollow: true, .. }
                    if (r - radius).abs() < 1e-9)
            };
            let walls = t.faces().iter().filter(|f| is_wall(f.surface()));
            assert_eq!(walls.count(), 1);
            let count: usize = t.faces().iter().map(|f| f.triangles().len()).sum();
            assert_eq!(count, part.triangle_count());
        }
    }
}

#[test]
fn coarse_holes_in_a_turned_plate_are_whole_in_files_with_few_digits() {
    let coarse = Tolerance::new(0.1, 20.0).unwrap();
    let mut part = stood(83.0, 61.0, 12.0);
    let holes = [(20.0, 20.0, 3.3), (50.0, 40.0, 4.7), (70.0, 15.0, 2.1)];
    for (x, y, radius) in holes {
        let tool = raised(Loop::circle(radius).unwrap(), 14.0, coarse);
        part = part.cut(&shifted(&tool, x, y, -1.0)).unwrap();
    }
    let turn = Affine::turn_z(41.0).then(Affine::turn_x(31.0));
    for read in each_file(&part.moved(turn).unwrap()) {
        let t = read.topology().unwrap();
        let all = t.features();
        assert_eq!((t.faces().len(), all.len()), (9, 3));
        for (_, _, radius) in holes {
            all.one(&any().holes().through().with_radius(radius))
                .unwrap();
        }
    }
}

#[test]
fn a_wide_bore_narrows_to_the_hole_and_not_to_its_far_mouth() {
    let part = without(
        &stood(40.0, 40.0, 10.0),
        &[
            pin(2.0, 12.0, v3(20.05, 20.0, -1.0)),
            funnel(7.0, 2.0, 5.0, v3(20.05, 20.0, -1.0)),
            pin(5.5, 4.0, v3(20.0, 20.0, 7.0)),
        ],
    );
    for s in [stored(&part), part] {
        let t = s.topology().unwrap();
        let all = t.features();
        let bore = all.one(&any().holes().with_radius(5.5)).unwrap();
        let FeatureKind::Hole {
            floor: HoleEnd::Narrower { radius, .. },
            ..
        } = bore.kind()
        else {
            panic!("{bore}");
        };
        assert_near(radius, 2.0, 1e-3);
    }
}

#[test]
fn the_steps_of_a_coarse_arc_are_no_cones() {
    let mut side = Path::start(v2(25.0, 0.0)).unwrap();
    side.line_to(v2(30.0, 0.0)).unwrap();
    side.arc_through(v2(33.0, 15.0), v2(30.0, 30.0)).unwrap();
    side.line_to(v2(25.0, 30.0)).unwrap();
    let side = Profile::new(side.close().unwrap()).unwrap();
    for degrees in [5.0, 8.0, 12.0] {
        let coarse = Tolerance::new(0.5, degrees).unwrap();
        let mut ring = revolve(&side, 360.0, coarse).unwrap();
        let groove = around(14.0, 1.6, 19.0, v3(33.0, 0.0, 15.0));
        for i in 0..36 {
            let turn = Affine::turn_z(10.0 * f64::from(i));
            ring = ring.cut(&groove.moved(turn).unwrap()).unwrap();
        }
        let read = stored(&ring);
        let t = read.topology().unwrap();
        let cones = t
            .features()
            .iter()
            .filter(|f| matches!(f.kind(), FeatureKind::Cone { .. }))
            .count();
        assert_eq!(cones, 0, "{:?}", told(&read));
    }
}

#[test]
fn a_short_step_belongs_to_its_hole_far_from_the_origin() {
    // the axis of a wall of a few hundredths of a millimeter leans in a file, which is much at the origin
    let steps = [(1.5, 0.7), (2.6, 0.22), (2.1, 0.08)];
    let sleeve = turned(&[
        [1.5, 0.0],
        [9.0, 0.0],
        [9.0, 1.0],
        [2.1, 1.0],
        [2.1, 0.92],
        [2.6, 0.92],
        [2.6, 0.7],
        [1.5, 0.7],
    ]);
    for degrees in (0..12).map(|i| 30.0 * f64::from(i) + 10.0) {
        let place = Affine::turn_x(degrees)
            .then(Affine::turn_z(41.0))
            .then(Affine::shift(v3(75.0, -72.0, 66.0)));
        let read = stored(&sleeve.moved(place).unwrap());
        let read = read.with_surfaces_found(None).unwrap();
        let t = read.topology().unwrap();
        let all = t.features();
        let rows = all.iter().filter_map(|f| f.row()).filter(|r| r.hollow);
        let rows: Vec<_> = rows.collect();
        assert_eq!(rows.len(), 3);
        // each step tells the whole hole
        for row in rows {
            let row = if (row.steps[0].from - 1.5).abs() < 0.01 {
                row.clone()
            } else {
                row.clone().turned()
            };
            assert_eq!(row.steps.len(), 3, "{degrees}: {}", told(&read).join("; "));
            for (step, (radius, length)) in row.steps.iter().zip(steps) {
                assert_near(step.from, radius, 1e-3);
                assert_near(step.length, length, 1e-3);
            }
        }
    }
}
