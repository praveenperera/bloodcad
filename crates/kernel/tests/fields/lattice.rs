//! Lattices, alone and in a part

use std::f64::consts::PI;

use feruscad_kernel::{
    Axis, Bounds, Direction, FieldErrorKind, Graded, Implicit, LatticeSurface, LatticeWall, Mesh,
    ORIGIN, Ramp, ThinParts, v3,
};

use super::{assert_near, assert_sound, assert_too_thin, cells, centered, kind_of, miss};

fn level(value: f64) -> Graded {
    Graded::constant(value).unwrap()
}

fn walls(surface: LatticeSurface, period: f64, wall: f64) -> Implicit {
    let wall = LatticeWall::mm(wall).unwrap();
    Implicit::lattice(surface, &level(period), &wall).unwrap()
}

/// The part of space that a lattice fills
fn share(l: &Implicit, period: f64) -> f64 {
    let n = 60;
    let place = |k: i32| (f64::from(k) + 0.5) * (period / f64::from(n));
    let full = (0..n * n * n).filter(|&k| {
        let p = v3(place(k % n), place(k / n % n), place(k / n / n));
        l.at(p) < 0.0
    });
    full.count() as f64 / f64::from(n * n * n)
}

#[test]
fn lattice_walls_have_the_thickness_asked_for() {
    // the area of each surface in a unit cell to four digits, and its Euler number
    for (surface, area, euler) in [
        (LatticeSurface::Gyroid, 3.0915, -8.0),
        (LatticeSurface::SchwarzP, 2.3451, -4.0),
        (LatticeSurface::Diamond, 3.8378, -16.0),
    ] {
        for wall in [0.4, 0.8, 1.2, 2.0] {
            let t: f64 = wall / 10.0;
            // Steiner's formula for a wall along a surface whose two curvatures cancel out
            let real = area * t + PI * euler * t * t * t / 6.0;
            assert_near(share(&walls(surface, 10.0, wall), 10.0), real, 0.03 * real);
        }
    }
}

#[test]
fn a_strut_lattice_has_round_bars_at_every_period() {
    let l = Implicit::struts(10.0, &level(1.0)).unwrap();
    assert_near(l.at(ORIGIN), -1.0, 1e-12);
    assert_near(l.at(v3(5.0, 10.0, 0.0)), -1.0, 1e-12);
    assert_near(l.at(v3(5.0, 5.0, 5.0)), 50f64.sqrt() - 1.0, 1e-12);
    // two crossing cylinders share 16 r^3 / 3, and three share 8 (2 - sqrt 2) r^3
    let bars = 30.0 * PI - 16.0 + 8.0 * (2.0 - 2f64.sqrt());
    assert_near(share(&l, 10.0), bars / 1000.0, 0.001);
}

#[test]
fn a_lattice_takes_the_outline_of_a_solid() {
    let part = centered(24.0, 24.0, 16.0);
    let gyroid = walls(LatticeSurface::Gyroid, 8.0, 0.8);
    let bare = part.latticed(&gyroid, cells(0.25)).unwrap();
    assert_sound(&bare);
    assert_near(bare.volume() / part.volume(), 0.305, 0.006);
}

#[test]
fn a_solid_is_filled_with_a_lattice_inside_a_wall() {
    let fine = cells(0.25);
    let part = centered(16.0, 16.0, 16.0);
    let gyroid = walls(LatticeSurface::Gyroid, 8.0, 0.8);
    let filled = part.infilled(&gyroid, 1.2, fine).unwrap();
    assert_sound(&filled);
    // no tiny pocket is left where the lattice meets the wall
    for body in filled.bodies().unwrap() {
        assert!(body.volume() >= 0.5 * 0.25 * 0.25 * 0.25);
    }
    // the outside stays where it was, and the wall is whole
    assert_near(filled.bounds().size().x, 16.0, 0.01);
    let hollow = part.voxel_shell(1.2, fine).unwrap();
    assert!(filled.volume() > hollow.volume() && filled.volume() < part.volume());
    assert_too_thin(part.infilled(&gyroid, 0.3, fine), 0.25);
    assert_too_thin(part.infilled(&gyroid, 1.2, cells(0.5)), 0.5);
}

#[test]
fn a_block_of_lattice_is_closed_at_its_bounds() {
    let fine = cells(0.25);
    let room = |x, y, z| Bounds {
        low: ORIGIN,
        high: v3(x, y, z),
    };
    let made = |l: &Implicit, room| {
        let s = l.to_field_in(room, fine).unwrap().to_solid().unwrap();
        assert_sound(&s);
        s
    };
    let l = walls(LatticeSurface::SchwarzP, 10.0, 1.0);
    let s = made(&l, room(20.0, 20.0, 20.0));
    assert!(miss(&s, 8000.0 * share(&l, 10.0)) < 0.01);
    assert_near(s.bounds().size().z, 20.0, 0.01);
    assert_eq!(kind_of(l.to_solid(fine)), FieldErrorKind::Unbounded);
    // walls that change, and bars
    let up = Axis {
        through: ORIGIN,
        direction: Direction::Z,
    };
    let climb = Ramp {
        from: 0.0,
        to: 20.0,
        first: 0.6,
        last: 1.6,
    };
    let thicker = LatticeWall::Thick(Graded::along(up, climb).unwrap());
    let uneven = Implicit::lattice(LatticeSurface::Gyroid, &level(10.0), &thicker).unwrap();
    let column = room(10.0, 10.0, 20.0);
    let uneven = made(&uneven, column);
    let even = made(&walls(LatticeSurface::Gyroid, 10.0, 1.1), column);
    assert!(miss(&uneven, even.volume()) < 0.02);
    let bars = made(&Implicit::struts(5.0, &level(0.6)).unwrap(), column);
    assert!(bars.volume() > 200.0);
}

#[test]
fn a_lattice_refuses_sizes_that_are_not_above_zero() {
    let lattice = |period, wall| {
        let wall = LatticeWall::mm(wall).unwrap();
        Implicit::lattice(LatticeSurface::Gyroid, &level(period), &wall)
    };
    assert_eq!(kind_of(lattice(0.0, 1.0)), FieldErrorKind::BadRange);
    assert_eq!(kind_of(lattice(5.0, 0.0)), FieldErrorKind::BadRange);
    assert_eq!(
        kind_of(Implicit::struts(0.0, &level(1.0))),
        FieldErrorKind::BadSize
    );
    assert_eq!(
        kind_of(Implicit::struts(5.0, &level(-1.0))),
        FieldErrorKind::BadRange
    );
}

#[test]
fn a_mesh_with_a_hole_is_filled_with_a_lattice() {
    let places: Vec<_> = centered(20.0, 20.0, 20.0).places().skip(1).collect();
    let open = Mesh::from_places(&places).unwrap();
    let l = walls(LatticeSurface::Gyroid, 10.0, 1.0);
    let mut f = open.to_field(cells(0.4)).unwrap();
    f.intersect(&l.sampled_on(f.grid()).unwrap()).unwrap();
    let s = f.to_solid().unwrap();
    assert_sound(&s);
    // two periods fit in each direction, less what the skin over the hole leaves out
    let whole = open.voxel_repair(cells(0.4), ThinParts::Refuse).unwrap();
    assert_near(s.volume() / whole.volume(), share(&l, 10.0), 0.02);
}

#[test]
fn walls_in_mm_keep_their_thickness_where_the_period_changes() {
    let along = Axis {
        through: ORIGIN,
        direction: Direction::X,
    };
    let squeezed = Ramp {
        from: 0.0,
        to: 100.0,
        first: 12.0,
        last: 6.0,
    };
    let period = Graded::along(along, squeezed).unwrap();
    let wall = LatticeWall::mm(0.4).unwrap();
    let l = Implicit::lattice(LatticeSurface::Gyroid, &period, &wall).unwrap();
    // near a wall the value has to change by 1 mm per mm, or the wall gets another thickness
    let h = 1e-4;
    let slopes: Vec<f64> = (0..12000)
        .map(f64::from)
        .map(|t| {
            let (x, y, z) = (t * 0.61803 % 15.0, t * 0.41421 % 14.0, t * 0.73205 % 13.0);
            v3(80.0 + x, y, z)
        })
        .filter(|&p| l.at(p).abs() <= 0.05)
        .map(|p| {
            let change = |d| l.at(p + d) - l.at(p - d);
            let slope = v3(
                change(v3(h, 0.0, 0.0)),
                change(v3(0.0, h, 0.0)),
                change(v3(0.0, 0.0, h)),
            );
            slope.len() / (2.0 * h)
        })
        .collect();
    assert!(slopes.len() > 100);
    let mean = slopes.iter().sum::<f64>() / slopes.len() as f64;
    assert_near(mean, 1.0, 0.03);
    assert!(slopes.iter().all(|&s| s < 1.15));
}
