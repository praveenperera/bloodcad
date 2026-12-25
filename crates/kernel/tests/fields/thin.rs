//! Parts that are too thin for a grid are refused, and nothing else is

use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, Bounds, Direction, FieldErrorKind, Grid, Implicit, Loop, ORIGIN, Profile, RingOptions,
    RoundOptions, Solid, Tolerance, V2, V3, cone, cylinder, extrude, sphere, trig, v2, v3,
    voxel_cut, voxel_intersect,
};

use super::{
    assert_near, assert_sound, assert_too_thin, boxed, cells, centered, cornered, kind_of, miss,
};

fn prism(outline: &[V2], height: f64) -> Solid {
    let profile = Profile::new(Loop::polygon(outline).unwrap()).unwrap();
    extrude(&profile, height, Tolerance::STANDARD).unwrap()
}

fn ball(radius: f64, at: V3) -> Solid {
    let options = RingOptions {
        at,
        ..RingOptions::default()
    };
    sphere(radius, options).unwrap()
}

fn on_grid(s: &Solid, cell: f64) -> Solid {
    s.to_field(cells(cell)).unwrap().to_solid().unwrap()
}

#[test]
fn thin_walls_keep_their_size_or_are_refused() {
    let wall = cornered(v3(30.0, 0.4, 20.0), ORIGIN);
    let s = on_grid(&wall, 0.2);
    assert_sound(&s);
    assert!(miss(&s, 240.0) < 0.02);
    // cells of 1 mm keep this flat wall if a sample falls in it, and else lose it
    assert!(miss(&on_grid(&wall, 1.0), 240.0) < 0.07);
    let room = Bounds {
        low: v3(0.0, -0.6, 0.0),
        high: v3(30.0, 1.4, 20.0),
    };
    let lost = wall.sampled_on(Grid::over(room, cells(1.0)).unwrap());
    let FieldErrorKind::TooThin(spot) = lost.clone().unwrap_err().kind else {
        panic!("the wall lies between two samples");
    };
    assert_near(spot.thickness.unwrap(), 0.4, 1e-9);
    let place = assert_too_thin(lost, 1.0).unwrap();
    assert_near(place.y, 0.2, 1e-9);
    let cutter = boxed(v3(0.4, 20.0, 5.0), v3(0.13, 0.0, 3.0));
    let slot = centered(20.0, 12.0, 8.0).cut(&cutter).unwrap();
    let place = assert_too_thin(slot.to_field(cells(1.0)), 1.0).unwrap();
    assert_near(place.x, 0.13, 0.21);
    assert!(miss(&on_grid(&slot, 0.2), slot.volume()) < 0.01);
    let sheet = Implicit::block(v3(20.0, 20.0, 0.4)).unwrap();
    assert_too_thin(sheet.to_solid(cells(0.25)), 0.25);
    assert!(miss(&sheet.to_solid(cells(0.2)).unwrap(), 160.0) < 0.02);
}

#[test]
fn parts_and_holes_that_slip_between_all_lines_of_samples_are_refused() {
    let coarse = cells(1.0);
    let part = centered(10.0, 10.0, 10.0);
    // the bar passes between four rows of samples
    let bar = boxed(v3(8.0, 0.2, 0.2), v3(8.0, 0.0, 0.0));
    let all = part.union(&bar).unwrap();
    let place = assert_too_thin(all.to_field(coarse), 1.0).unwrap();
    assert!(place.x > 4.9 && place.y.abs() < 0.11 && place.z.abs() < 0.11);
    let bored = part.cut(&centered(30.0, 0.2, 0.2)).unwrap();
    assert_too_thin(bored.to_field(coarse), 1.0);
    // no two sides of a bar with three sides oppose each other
    let lying = Affine::turn_y(90.0).then(Affine::shift(v3(4.0, 0.0, 0.0)));
    let sliver = prism(&[v2(-0.1, -0.1), v2(0.1, -0.1), v2(0.0, 0.1)], 8.0)
        .moved(lying)
        .unwrap();
    assert_too_thin(part.union(&sliver).unwrap().to_field(coarse), 1.0);
    // the same bar of a mesh with a hole
    let places: Vec<_> = all.places().skip(1).collect();
    let open = feruscad_kernel::Mesh::from_places(&places).unwrap();
    assert_too_thin(open.to_field(coarse), 1.0);
    // cells that fit the bar keep it
    let thick = boxed(v3(8.0, 0.8, 0.8), v3(8.0, 0.0, 0.0));
    let kept = on_grid(&part.union(&thick).unwrap(), 0.4);
    assert_sound(&kept);
    assert_near(kept.bounds().high.x, 12.0, 0.2);
    // points of cones and shallow grooves are no walls
    let pointed = cone(5.0, 0.0, 10.0, RoundOptions::default()).unwrap();
    assert!(miss(&on_grid(&pointed, 1.0), 250.0 / 3.0 * PI) < 0.06);
    let groove = boxed(v3(20.0, 0.4, 1.0), v3(0.0, 0.1, 5.4));
    assert!(miss(&on_grid(&part.cut(&groove).unwrap(), 1.0), 1000.0) < 0.05);
}

#[test]
fn thin_parts_matter_only_where_the_result_needs_them() {
    let coarse = cells(1.0);
    let part = centered(10.0, 10.0, 10.0);
    // outside of the grid, and in the empty cells around the part
    for x in [20.0, 6.0] {
        let plate = boxed(v3(0.1, 10.0, 10.0), v3(x, 0.0, 0.0));
        assert!(miss(&voxel_cut(&part, &plate, coarse).unwrap(), 1000.0) < 0.05);
        let more = plate.union(&centered(4.0, 4.0, 4.0)).unwrap();
        assert!(miss(&voxel_intersect(&part, &more, coarse).unwrap(), 64.0) < 0.15);
        let room = centered(8.0, 8.0, 8.0);
        assert!(miss(&voxel_intersect(&more, &room, coarse).unwrap(), 64.0) < 0.15);
    }
    let inside = boxed(v3(0.1, 10.0, 10.0), v3(2.2, 0.0, 0.0));
    assert_too_thin(voxel_cut(&part, &inside, coarse), 1.0);
}

#[test]
fn sharp_edges_and_gaps_are_rounded_off_and_not_refused() {
    for angle in [12.0, 20.0, 24.0, 40.0] {
        let half = 20.0 * trig::tan(angle * PI / 360.0);
        let wedge = prism(&[v2(0.0, 0.0), v2(20.0, -half), v2(20.0, half)], 6.0);
        for turn in [0.0, 17.0, 45.0] {
            let part = wedge
                .moved(Affine::turn_z(turn).then(Affine::turn_x(turn)))
                .unwrap();
            for cell in [0.8, 0.5, 0.3] {
                let s = on_grid(&part, cell);
                assert_sound(&s);
                assert!(miss(&s, part.volume()) < 0.12 * cell);
            }
        }
    }
}

#[test]
fn thin_rims_and_narrow_gaps_beside_a_rod_are_rounded_off() {
    let lens = ball(40.0, v3(0.0, 0.0, -39.0))
        .intersect(&ball(40.0, v3(0.0, 0.0, 39.0)))
        .unwrap();
    for cell in [0.5, 0.2] {
        assert!(miss(&on_grid(&lens, cell), lens.volume()) < 0.15 * cell);
    }
    // a rod sunk a little into a plate leaves a narrow gap on both sides
    let lying = RoundOptions {
        at: v3(0.0, 0.0, 6.9),
        axis: Direction::X,
        centered: true,
        ..RoundOptions::default()
    };
    let rod = centered(16.0, 16.0, 4.0)
        .union(&cylinder(5.0, 10.0, lying).unwrap())
        .unwrap();
    for cell in [0.8, 0.5, 0.25] {
        let grown = rod.voxel_offset(1.0, cells(cell)).unwrap();
        assert_sound(&grown);
        assert_near(grown.bounds().high.z, 12.9, 0.05);
    }
    // faces that hardly meet at an angle are a wall
    let blade = prism(&[v2(0.0, 0.0), v2(20.0, -0.4), v2(20.0, 0.4)], 12.0);
    assert_too_thin(blade.to_field(cells(0.5)), 0.5);
}

/// Fails unless an offset of a part of which 0.2 mm stay is refused, or keeps that whole where it
/// lies along the grid and happens to hold samples
#[track_caller]
fn assert_no_leftover(part: &Solid, by: f64) {
    for turn in [0.0, 25.0, 45.0] {
        let turned = part
            .moved(Affine::turn_z(turn).then(Affine::turn_y(turn)))
            .unwrap();
        for cell in [0.8, 0.5] {
            match turned.voxel_offset(by, cells(cell)) {
                Ok(s) => assert!(turn == 0.0 && s.shell_count() == 1),
                refused => assert!(assert_too_thin(refused, cell).is_some()),
            }
        }
    }
}

/// Two blocks joined by a plate of 3.2 mm
fn thin_waist() -> Solid {
    let end = |x| boxed(v3(8.0, 10.0, 10.0), v3(x, 0.0, 0.0));
    centered(30.0, 10.0, 3.2)
        .union(&end(-14.0).union(&end(14.0)).unwrap())
        .unwrap()
}

/// A block with a slot of 3.2 mm
fn narrow_slot() -> Solid {
    centered(20.0, 12.0, 12.0)
        .cut(&boxed(v3(3.2, 20.0, 8.0), v3(0.0, 0.0, 4.0)))
        .unwrap()
}

#[test]
fn an_offset_refuses_a_wall_gap_or_bar_that_gets_too_thin() {
    assert_no_leftover(&thin_waist(), -1.5);
    assert_no_leftover(&narrow_slot(), 1.5);
    let bar = centered(30.0, 3.2, 3.2)
        .union(&boxed(v3(8.0, 10.0, 10.0), v3(-14.0, 0.0, 0.0)))
        .unwrap();
    assert_no_leftover(&bar, -1.5);
}

#[test]
fn an_offset_keeps_a_wall_of_two_cells_and_what_is_gone_is_no_leftover() {
    let shells = |s: &Solid, by, cell| s.voxel_offset(by, cells(cell)).unwrap().shell_count();
    let turned = centered(8.0, 8.0, 3.2)
        .moved(Affine::turn_z(25.0).then(Affine::turn_y(25.0)))
        .unwrap();
    assert_eq!(shells(&turned, -1.5, 0.1), 1);
    assert_eq!(shells(&thin_waist(), -1.7, 0.5), 2);
    assert_eq!(shells(&narrow_slot(), 1.7, 0.5), 1);
}

#[test]
fn a_shell_refuses_a_cavity_that_is_too_thin_or_missing() {
    let flat = centered(20.0, 20.0, 10.0);
    assert_too_thin(flat.voxel_shell(4.9, cells(0.5)), 0.5);
    assert_eq!(
        kind_of(flat.voxel_shell(6.0, cells(0.5))),
        FieldErrorKind::Nothing
    );
    let hollow = flat.voxel_shell(4.0, cells(0.5)).unwrap();
    assert_eq!(hollow.shell_count(), 2);
}

#[test]
fn closing_a_gap_may_leave_a_groove_that_ends_sharp() {
    for (radius, cell) in [(2.0, 0.4), (5.0, 0.5), (8.0, 0.5)] {
        let block = centered(20.0, 6.0, 16.0)
            .cut(&boxed(v3(1.0, 30.0, 10.0), v3(0.0, 0.0, 6.0)))
            .unwrap();
        let grow = v3(radius, radius, radius);
        let room = Bounds {
            low: block.bounds().low - grow,
            high: block.bounds().high + grow,
        };
        let mut f = block
            .sampled_on(Grid::over(room, cells(cell)).unwrap())
            .unwrap();
        f.offset(radius).unwrap();
        f.offset(-radius).unwrap();
        assert_sound(&f.to_solid().unwrap());
    }
}

#[test]
fn a_grid_keeps_every_body_or_refuses_it_and_leaves_no_crumbs() {
    let block = centered(8.0, 8.0, 8.0);
    let beside = v3(5.8, 0.1, 0.2);
    // the second ball is less than two cells across
    let with = |radius| block.union(&ball(radius, beside)).unwrap();
    let without = |radius| block.cut(&ball(radius, ORIGIN)).unwrap();
    assert_eq!(on_grid(&with(0.6), 0.5).shell_count(), 2);
    let place = assert_too_thin(with(0.45).to_field(cells(0.5)), 0.5).unwrap();
    assert!((place - beside).len() < 0.01);
    // the same for cavities
    assert_eq!(on_grid(&without(0.6), 0.5).shell_count(), 2);
    assert_too_thin(without(0.45).to_field(cells(0.5)), 0.5);
    // the corners of this bar touch single samples, which came loose
    let turn = Affine::turn_x(274.68)
        .then(Affine::turn_y(68.67))
        .then(Affine::turn_z(318.6));
    let turned = centered(20.0, 4.0244, 4.0244)
        .union(&centered(8.0, 12.0, 12.0))
        .unwrap()
        .moved(turn)
        .unwrap();
    let less = turned.voxel_offset(-1.5, cells(0.5)).unwrap();
    assert_eq!(less.shell_count(), 1);
}

#[test]
fn a_small_tool_that_only_touches_the_part_is_no_lost_body() {
    let part = cornered(v3(8.0, 8.0, 8.0), ORIGIN);
    let small = v3(0.7, 0.7, 0.7);
    let cut = |tool: &Solid| voxel_cut(&part, tool, cells(0.5));
    let touching = cut(&cornered(small, v3(8.0, 4.0, 4.0))).unwrap();
    assert!(miss(&touching, 512.0) < 0.02);
    // it counts as soon as it reaches in
    assert_too_thin(cut(&cornered(small, v3(7.5, 4.0, 4.0))), 0.5);
    // beside an edge the box around a slanted face reaches in, but the face does not
    let turned = |x: f64| {
        let turn = Affine::turn_z(45.0).then(Affine::shift(v3(x, x, 4.0)));
        boxed(small, ORIGIN).moved(turn).unwrap()
    };
    assert!(miss(&cut(&turned(8.3)).unwrap(), 512.0) < 0.02);
    assert_too_thin(cut(&turned(8.2)), 0.5);
}

/// Numbers from 0 to 1 that have nothing to do with each other
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> f64 {
        self.0 = (self.0 * 1_103_515_245 + 12_345) % 2_147_483_648;
        (self.0 / 65_536 % 1000) as f64 / 1000.0
    }

    fn place(&mut self) -> V3 {
        v3(self.next(), self.next(), self.next())
    }

    /// A random tetrahedron of a volume in mm³, or none if it came out flat
    fn tetrahedron(&mut self, volume: f64) -> Option<Solid> {
        let points = [(); 4].map(|()| self.place());
        let [a, b, c] = [1, 2, 3].map(|k| points[k] - points[0]);
        let now = a.dot(b.cross(c)) / 6.0;
        if now.abs() < 0.01 {
            return None;
        }
        let size = trig::pow(volume / now.abs(), 1.0 / 3.0);
        let points = points.map(|p| p * size).to_vec();
        let sides = if now > 0.0 {
            [[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]]
        } else {
            [[0, 1, 2], [0, 3, 1], [1, 3, 2], [0, 2, 3]]
        };
        let mesh = feruscad_kernel::Mesh::new(points, sides.to_vec()).unwrap();
        mesh.to_solid().ok()
    }
}

#[test]
fn a_small_pointed_body_stays_or_is_refused_and_never_vanishes() {
    let mut chance = Chance(5);
    let block = cornered(v3(8.0, 8.0, 8.0), ORIGIN);
    let (mut kept, mut refused) = (0, 0);
    for i in 0..90 {
        let volume = 4.3 + 3.0 * f64::from(i % 9);
        let Some(small) = chance.tetrahedron(volume) else {
            continue;
        };
        // half of them are far from a block and half are beside it
        let gap = if i % 2 == 0 { 4.0 } else { 0.5 };
        let place = v3(8.0 + gap, 2.1, 1.7) - small.bounds().low;
        let part = block
            .union(&small.moved(Affine::shift(place)).unwrap())
            .unwrap();
        match part.to_field(cells(1.0)) {
            Ok(f) => {
                kept += 1;
                // a flat one can come out in several pieces
                assert!(f.to_solid().unwrap().shell_count() >= 2);
            }
            refusal => {
                refused += 1;
                assert_too_thin(refusal, 1.0);
            }
        }
    }
    assert!(kept >= 10 && refused >= 10, "{kept} {refused}");
}
