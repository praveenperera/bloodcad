use std::f64::consts::PI;

use super::Blend;
use super::lid::shared_lids;
use super::seam::{MOST_AROUND_SEAM, SeamGrid, SeamReach, SeamSurfaces};
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::field::grid::{Grid, Sampling};
use crate::primitive::{BoxPosition, RingOptions, RoundOptions, block, cylinder, sphere};
use crate::solid::Solid;
use crate::test_support::stood;
use crate::vector::{ORIGIN, V3, v3};

fn boxed(x: f64, y: f64, z: f64, center: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(center)).unwrap()
}

fn post(radius: f64, height: f64, foot: f64) -> Solid {
    let options = RoundOptions {
        at: v3(0.0, 0.0, foot),
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

fn ball(radius: f64, at: V3) -> Solid {
    let options = RingOptions {
        at,
        ..RingOptions::default()
    };
    sphere(radius, options).unwrap()
}

fn seam(grid: Grid, p: &Solid, q: &Solid, out: f64, root: f64) -> SeamGrid {
    let whole = p.union(q).unwrap();
    let surfaces = SeamSurfaces {
        p: &p.facets(),
        q: &q.facets(),
        whole: &whole.facets(),
    };
    SeamGrid::near(grid, surfaces, SeamReach { out, root }).unwrap()
}

fn grid_over(room: Bounds, cell: f64) -> Grid {
    Grid::sized(room, Sampling::cell(cell).unwrap(), MOST_AROUND_SEAM).unwrap()
}

#[test]
fn a_blend_ends_flush_where_both_solids_do() {
    // an angle with a rib, once along the grid and once across it
    let foot = stood(20.0, 14.0, 3.0, ORIGIN);
    let wall = stood(20.0, 3.0, 15.0, ORIGIN);
    let across = Affine::turn_z(30.0).then(Affine::turn_x(20.0));
    for m in [Affine::shift(ORIGIN), across] {
        let (p, q) = (foot.moved(m).unwrap(), wall.moved(m).unwrap());
        let made = p.blend(&q, Blend::of(4.0)).unwrap();
        assert_eq!(
            (made.self_crossing().unwrap(), made.shell_count()),
            (None, 1)
        );
        let real = 20.0 * 16.0 * (1.0 - PI / 4.0);
        let added = made.volume() - p.union(&q).unwrap().volume();
        assert!((added / real - 1.0).abs() < 0.02, "{added} is not {real}");
        let lids = shared_lids(&p, &q);
        // both ends, the bottom and the back
        assert_eq!(lids.len(), 4);
        for lid in &lids {
            let most = made.points().iter().map(|&at| lid.plane.height(at));
            assert!(most.fold(f64::NEG_INFINITY, f64::max) < 1e-9);
        }
    }
}

#[test]
fn a_small_round_between_large_parts_needs_few_places() {
    // the box around the seam has 74 million places, and a narrow ring of it is near both
    let plate = boxed(200.0, 200.0, 4.0, v3(0.0, 0.0, -2.0));
    let disk = post(40.0, 9.0, -1.0);
    let grid = grid_over(disk.bounds().grown(1.0), 0.1);
    let seam = seam(grid, &plate, &disk, 1.0, 0.3);
    assert!(grid.samples() > 50_000_000);
    assert!((500_000..3_000_000).contains(&seam.count), "{}", seam.count);
}

#[test]
fn a_cavity_that_a_blend_fills_takes_along_what_is_loose_in_it() {
    // the filling of the post reaches the cavity, which is too small for the ball
    let plate = boxed(30.0, 20.0, 4.0, v3(0.0, 0.0, -2.0));
    let hollow = plate
        .cut(&boxed(8.0, 4.0, 2.0, v3(8.0, 0.0, -2.0)))
        .unwrap();
    let at = v3(11.0, 0.0, -2.0);
    let shell = ball(0.6, at).cut(&ball(0.3, at)).unwrap();
    // the bead in the other cavity has nothing to do with the blend
    let part = hollow
        .cut(&boxed(2.0, 2.0, 2.0, v3(-12.0, -7.0, -2.0)))
        .unwrap();
    let bead = ball(0.5, v3(-12.0, -7.0, -2.0));
    let p = part.union(&shell).unwrap().union(&bead).unwrap();
    assert_eq!(p.shell_count(), 6);
    let how = Blend {
        cell: Some(0.6),
        ..Blend::of(3.0)
    };
    let made = p.blend(&post(3.0, 6.0, -1.0), how).unwrap();
    assert_eq!(
        (made.self_crossing().unwrap(), made.shell_count()),
        (None, 3)
    );
    // once, and not twice where the shell of the loose ball was
    for spot in [
        v3(11.0, 0.0, -2.0),
        v3(11.45, 0.0, -2.0),
        v3(8.0, 0.0, -2.0),
        v3(-12.0, -7.0, -2.0),
    ] {
        assert!((made.winding_at(spot) - 1.0).abs() < 1e-6, "{spot:?}");
    }
    assert!(made.winding_at(v3(-12.7, -7.7, -2.0)).abs() < 1e-6);
}

#[test]
fn faces_that_two_solids_share_take_no_places_away_from_their_rim() {
    let places = |radius: f64, sunk: f64| {
        let wide = 2.0 * radius + 10.0;
        let plate = boxed(wide, wide, 6.0, v3(0.0, 0.0, -3.0));
        let disc = post(radius, 6.0 + sunk, -sunk);
        let room = Bounds {
            low: v3(-radius - 2.0, -radius - 2.0, -2.0),
            high: v3(radius + 2.0, radius + 2.0, 2.0),
        };
        seam(grid_over(room, 0.1), &plate, &disc, 2.3, 0.6).count
    };
    for sunk in [0.0, 1.0] {
        let (small, large) = (places(10.0, sunk), places(20.0, sunk));
        // the seam is twice as long and the shared face four times as large
        assert!(
            small > 100_000 && large < small * 21 / 10,
            "{small} {large}"
        );
    }
}

#[test]
fn a_seam_around_a_wide_face_takes_little_memory() {
    // a field as wide as the seam has 4 million places in each of its layers, of which 25,000 are
    // near it
    let grid = Grid {
        first: v3(-100.0, -100.0, -1.0),
        cell: 0.1,
        count: [2001, 2001, 21],
    };
    let plate = boxed(220.0, 220.0, 4.0, v3(0.0, 0.0, -2.0));
    let post = boxed(190.0, 190.0, 4.0, ORIGIN);
    let seam = seam(grid, &plate, &post, 0.6, 0.6);
    assert!(seam.count < 4_000_000);
    // a square bar along the seam
    let bar = seam.each_run(|run| {
        run.places()
            .map(|x| {
                let p = grid.place([x, run.y, run.z]);
                let far = (p.x.abs().max(p.y.abs()) - 95.0).abs().max(p.z.abs());
                (far - 0.25) as f32
            })
            .collect()
    });
    let made = seam.to_solid(&bar.unwrap()).unwrap();
    assert_eq!(
        (made.self_crossing().unwrap(), made.shell_count()),
        (None, 1)
    );
    // a ring has one hole
    assert_eq!(made.euler(), 0);
    // less what the grid cuts off its four edges
    assert!((made.volume() - 0.25 * 760.0).abs() < 5.0);
}

#[test]
fn the_cell_that_fits_a_seam_is_just_fine_enough() {
    let plate = boxed(60.0, 60.0, 4.0, v3(0.0, 0.0, -2.0));
    let turned = boxed(20.0, 20.0, 9.0, v3(0.0, 0.0, 3.5))
        .moved(Affine::turn_z(25.0))
        .unwrap();
    for other in [post(12.0, 9.0, -1.0), turned] {
        let whole = plate.union(&other).unwrap();
        let count = |cell: f64| {
            let around = super::Around::new([&plate, &other], &whole, 3.0, cell);
            around.unwrap().seam.count
        };
        for most in [300_000, 2_000_000] {
            let fits = plate.cell_that_fits(&other, &whole, 3.0, most).unwrap();
            assert!(count(fits) <= most, "{fits} for {most}");
            assert!(count(0.75 * fits) > most, "{fits} for {most}");
        }
        // cells that show the ball are at most 0.75 mm
        assert_eq!(plate.cell_that_fits(&other, &whole, 3.0, 1000), None);
    }
}
