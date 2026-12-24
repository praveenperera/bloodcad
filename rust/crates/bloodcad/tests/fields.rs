//! Steps on a grid, and what checks make of their error

use bloodcad::{
    Axis, Blend, Direction, FaultCode, FaultPlace, Graded, Implicit, LatticeSurface, Length, Move,
    PathEnds, Plane, Point3, Ramp, Result, Sampling, Solid, ThinParts, degrees, faces, mm,
};

fn block(x: f64, y: f64, z: f64) -> Solid {
    Solid::block(mm(x), mm(y), mm(z), Point3::ORIGIN).unwrap()
}

fn cells(size: f64) -> Sampling {
    Sampling::cell(mm(size)).unwrap()
}

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn code<T: std::fmt::Debug>(made: Result<T>) -> FaultCode {
    made.unwrap_err().code
}

fn gyroid(period: f64, wall: f64) -> Implicit {
    Implicit::lattice(LatticeSurface::Gyroid, mm(period), mm(wall)).unwrap()
}

fn assert_near(found: f64, wanted: f64, by: f64) {
    assert!((found - wanted).abs() <= by, "{found} instead of {wanted}");
}

#[test]
fn a_part_is_filled_with_a_lattice_inside_a_wall() {
    let part = block(20.0, 16.0, 12.0);
    let filled = part
        .infilled(&gyroid(8.0, 1.0), mm(1.2), cells(0.4))
        .unwrap();
    let open = part.latticed(&gyroid(8.0, 1.0), cells(0.4)).unwrap();
    assert!(open.volume() < filled.volume() && filled.volume() < part.volume() * 0.7);
    // a grid moves a point by up to the diagonal of a cell
    assert_near(filled.grid_error().in_mm(), 0.4 * 3f64.sqrt(), 1e-9);
    assert_eq!(part.grid_error(), Length::ZERO);
    assert_near(filled.bounds().size().x.in_mm(), 20.0, 0.02);
}

#[test]
fn steps_on_a_grid_match_the_exact_ones() {
    let (a, b) = (block(12.0, 10.0, 8.0), block(8.0, 14.0, 4.0));
    let fine = cells(0.25);
    for (rough, exact) in [
        (a.voxel_join(&b, fine), a.join(&b)),
        (a.voxel_cut(&b, fine), a.cut(&b)),
        (a.voxel_common(&b, fine), a.common(&b)),
    ] {
        let (rough, exact) = (rough.unwrap().volume(), exact.unwrap().volume());
        assert_near(rough / exact, 1.0, 0.01);
    }
    let grown = a.voxel_offset(mm(1.0), fine).unwrap();
    assert_near(grown.bounds().size().z.in_mm(), 10.0, 0.02);
    let hollow = a.voxel_shell(mm(1.5), fine).unwrap();
    assert_eq!(hollow.surface_count(), 2);
    let cavity = 9.0 * 7.0 * 5.0;
    assert_near(
        (a.volume() - hollow.volume()).in_mm3(),
        cavity,
        0.02 * cavity,
    );
}

#[test]
fn a_blend_fills_the_seam_around_a_post_and_leaves_a_chosen_top_free() {
    let plate = block(30.0, 30.0, 4.0);
    let post = Solid::cylinder(mm(5.0), mm(10.0), Point3::ORIGIN).unwrap();
    let sharp = plate.join(&post).unwrap();
    let made = plate.blend(&post, &Blend::of(mm(2.0))).unwrap();
    // the ring under a quarter round of 2 mm, by the way of its centroid
    let ring = (4.0 - std::f64::consts::PI) * std::f64::consts::TAU * (5.0 + 2.0 * 0.2234);
    let filled = (made.volume() - sharp.volume()).in_mm3();
    assert_near(filled, ring, 0.05 * ring);
    assert_eq!(made.bounds(), sharp.bounds());

    let wall = Solid::block(mm(4.0), mm(30.0), mm(20.0), at(7.0, 0.0, 8.0)).unwrap();
    let top = post.find_face(&faces().facing(Direction::Z)).unwrap();
    let how = Blend::of(mm(2.0)).on_cells(mm(0.25)).beside(&top);
    let made = post.blend(&wall, &how).unwrap();
    assert!(made.volume() > post.join(&wall).unwrap().volume());

    let far = post.moved((mm(100.0), mm(0.0), mm(0.0))).unwrap();
    assert_eq!(
        code(plate.blend(&far, &Blend::of(mm(2.0)))),
        FaultCode::NoSeam
    );
    let coarse = Blend::of(mm(2.0)).on_cells(mm(1.0));
    assert_eq!(code(plate.blend(&post, &coarse)), FaultCode::BadCells);
}

#[test]
fn shapes_given_by_distances_become_solids() {
    let ball = Implicit::sphere(mm(6.0)).unwrap();
    assert_eq!(ball.distance(at(10.0, 0.0, 0.0)), mm(4.0));
    let slab = Implicit::rounded_block(mm(20.0), mm(8.0), mm(6.0), mm(1.0)).unwrap();
    let both = slab.smooth_join(&ball, mm(2.0)).unwrap();
    let sharp = slab.join(&ball).to_solid(cells(0.5)).unwrap();
    assert!(both.to_solid(cells(0.5)).unwrap().volume() > sharp.volume());
    let less = slab.cut(&ball).to_solid(cells(0.5)).unwrap();
    let shared = slab.common(&ball).to_solid(cells(0.5)).unwrap();
    let whole = slab.to_solid(cells(0.5)).unwrap();
    assert_near(
        (less.volume() + shared.volume()) / whole.volume(),
        1.0,
        0.01,
    );

    let bend = [at(0.0, 0.0, 0.0), at(20.0, 0.0, 0.0), at(20.0, 20.0, 0.0)];
    let bar = Implicit::cylinder(mm(2.0), mm(1.0)).unwrap();
    let pipe = Implicit::sweep(&bend, &bar, PathEnds::Open).unwrap();
    let pipe = pipe.to_solid(cells(0.5)).unwrap();
    assert_near(pipe.bounds().size().z.in_mm(), 4.0, 0.05);

    let shell = ball.wall(mm(0.75)).unwrap().to_solid(cells(0.5)).unwrap();
    assert_eq!(shell.surface_count(), 2);
    let turned = slab.moved(Move::turn(degrees(90.0), Direction::Z)).unwrap();
    let size = turned.to_solid(cells(0.5)).unwrap().bounds().size();
    assert_near(size.y.in_mm(), 20.0, 0.05);
    let half = ball.common(&Implicit::half_space(Plane::ground()));
    let half = half.to_solid(cells(0.25)).unwrap();
    assert_near(half.bounds().high().z.in_mm(), 0.0, 1e-3);
}

#[test]
fn a_wall_gets_thicker_where_a_ramp_says_so() {
    let ramp = Ramp {
        from: mm(-10.0),
        to: mm(10.0),
        first: mm(2.0),
        last: mm(1.0),
    };
    let part = block(20.0, 20.0, 20.0);
    let below = block(20.0, 20.0, 10.0)
        .moved((mm(0.0), mm(0.0), mm(-5.0)))
        .unwrap();
    let ball = Implicit::sphere(mm(2.0)).unwrap();
    let share = |wall: Graded| {
        let walls = Implicit::lattice(LatticeSurface::Gyroid, mm(10.0), wall).unwrap();
        let s = part.latticed(&walls, cells(0.4)).unwrap();
        s.common(&below).unwrap().volume() / s.volume()
    };
    assert!(share(Graded::along(Direction::Z, ramp)) > 0.55);
    assert_near(share(mm(1.5).into()), 0.5, 0.02);
    // the same on both ends if it changes with the distance from the axis or from a ball
    let ramp = Ramp {
        from: mm(1.0),
        ..ramp
    };
    assert_near(
        share(Graded::around(Axis::from(Direction::Z), ramp)),
        0.5,
        0.02,
    );
    assert_near(share(Graded::away_from(&ball, ramp)), 0.5, 0.02);
}

#[test]
fn faults_say_which_size_works() {
    let part = block(200.0, 200.0, 200.0);
    let fault = part.voxel_offset(mm(1.0), cells(0.1)).unwrap_err();
    assert_eq!(fault.code, FaultCode::TooManyCells);
    assert_eq!(fault.measured, Some(mm(0.1).into()));
    let fits: Length = fault.required.unwrap().typed().unwrap();
    assert!(mm(0.3) < fits && fits < mm(0.6), "{fits}");

    let thin = block(20.0, 20.0, 0.5);
    let fault = thin
        .voxel_join(&block(4.0, 4.0, 4.0), cells(0.5))
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::TooThin);
    assert!(matches!(fault.place, Some(FaultPlace::Space(_))));
    assert!(!fault.hints.is_empty());
    let fault = block(20.0, 20.0, 20.0)
        .latticed(&gyroid(8.0, 0.6), cells(0.5))
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::TooThin);
    assert_eq!(fault.measured, Some(mm(0.6).into()));
    assert_eq!(fault.required, Some(mm(1.0).into()));

    assert_eq!(
        code(gyroid(8.0, 1.0).to_solid(cells(0.5))),
        FaultCode::Endless
    );
    assert_eq!(code(Sampling::cell(mm(0.001))), FaultCode::BadCells);
    assert_eq!(code(Sampling::across(0)), FaultCode::BadCells);
    assert_eq!(code(Implicit::sphere(mm(0.0))), FaultCode::BadSize);
    let walls = Implicit::lattice(LatticeSurface::Diamond, mm(8.0), mm(0.0));
    assert_eq!(code(walls), FaultCode::OutOfRange);
    let ball = Implicit::sphere(mm(3.0)).unwrap();
    let path = Implicit::sweep(&[Point3::ORIGIN], &ball, PathEnds::Open);
    assert_eq!(code(path), FaultCode::BadPath);
    let flat = Move::stretch(1.0, 1.0, 2.0, Point3::ORIGIN);
    assert_eq!(code(ball.moved(flat)), FaultCode::Stretched);
    let gone = block(4.0, 4.0, 4.0).voxel_offset(mm(-3.0), cells(0.5));
    assert_eq!(code(gone), FaultCode::NothingLeft);
}

#[test]
fn triangles_with_a_hole_become_a_solid() {
    let part = block(10.0, 10.0, 10.0);
    let places = part.kernel().places().map(|t| t.map(Point3::from));
    let open: Vec<[Point3; 3]> = places.skip(1).collect();
    let made = Solid::voxel_repair(open, cells(0.5), ThinParts::Refuse).unwrap();
    assert_near(made.volume() / part.volume(), 1.0, 0.02);
    let none = Solid::voxel_repair([], cells(0.5), ThinParts::Refuse);
    assert_eq!(code(none), FaultCode::EmptyList);
}
