//! Surfaces through and near points, and walls, blocks and closed solids from them

use std::f64::consts::PI;

use feruscad_kernel::{
    Direction, END_FACE, FreeSurface,
    FreeformErrorKind::{
        BadSize, BelowFloor, Crosses, Doubled, NotClosed, Overhang, Overlaps, Pinched, Shape,
        TooThick, Uneven,
    },
    LineEnds, ORIGIN, Plane, PlaneName, START_FACE,
    ShapeErrorKind::OutOfReach,
    Solid, Surface, SurfaceOptions, Tolerance, V3, WallSide,
    trig::{hypot, sin, sin_cos_degrees},
    v3,
};

use super::{
    RINGS, assert_near, assert_sound, ball, coarse, face, gap_to_all, kind_of, middle, refusal,
    saddle, shell_count, wall_between,
};

const OPEN: SurfaceOptions = SurfaceOptions {
    rows: LineEnds::Open,
    columns: LineEnds::Open,
};

fn torus(count: usize, ring: f64, tube: f64) -> FreeSurface {
    let ends = SurfaceOptions {
        rows: LineEnds::Ring,
        columns: LineEnds::Ring,
    };
    FreeSurface::along(count, 2 * count, ends, |u, v| {
        let (s, c) = sin_cos_degrees(360.0 * u);
        let (h, w) = sin_cos_degrees(360.0 * v);
        let r = ring + tube * w;
        v3(r * c, r * s, tube * h)
    })
    .unwrap()
}

fn level(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

/// Shares of the way that hit neither the points nor the middles between them
fn shares() -> impl Iterator<Item = (f64, f64)> {
    (0..37).flat_map(|i| (0..37).map(move |j| (f64::from(i) / 36.5, f64::from(j) / 36.5)))
}

#[track_caller]
fn assert_looks_down(s: &Solid) {
    let Some(Surface::Flat { outward, .. }) = s.surface(START_FACE) else {
        panic!("the start is not flat");
    };
    assert_near(outward.vector().z, -1.0, 1e-12);
}

#[test]
fn a_surface_follows_a_known_shape_between_its_points() {
    let round = ball(13, 24, 25.0, 1.0);
    let donut = torus(24, 30.0, 8.0);
    let bent = saddle(9);
    let off_ball = |s: &FreeSurface| {
        shares().fold(0.0, |off: f64, (u, v)| {
            off.max((s.spot(u, v).unwrap().at.len() - 25.0).abs())
        })
    };
    let (mut off_torus, mut off_saddle, mut turned) = (0f64, 0f64, 0f64);
    for (u, v) in shares() {
        let p = round.spot(u, v).unwrap();
        turned = turned.max((p.front.vector() - p.at.unit()).len());
        let q = donut.spot(u, v).unwrap().at;
        off_torus = off_torus.max((hypot(hypot(q.x, q.y) - 30.0, q.z) - 8.0).abs());
        let r = bent.spot(u, v).unwrap().at;
        off_saddle = off_saddle.max((r.z - (r.x * r.x - r.y * r.y) / 100.0 - 30.0).abs());
    }
    // points 6.5 mm apart on a ball of 25 mm, 8 mm on the torus and 10 mm on the saddle
    let off = off_ball(&round);
    assert!(off < 0.004 && off_torus < 0.008 && off_saddle < 0.01 && turned < 0.004);
    // twice the points come 16 times closer, as with every cubic
    assert!(off_ball(&ball(25, 48, 25.0, 1.0)) < off / 10.0);
    // the points themselves lie on it, and the top looks up
    let first = round.spot(0.0, 0.0).unwrap().at;
    assert_near((first - v3(25.0, 0.0, 0.0)).len(), 0.0, 1e-9);
    let top = round.spot(0.3, 1.0).unwrap().front.vector();
    assert_near((top - Direction::Z.vector()).len(), 0.0, 1e-6);
    // a share is one of the whole way
    assert_eq!(kind_of(round.spot(1.1, 0.5)), BadSize);
    assert_eq!(kind_of(round.spot(0.5, f64::NAN)), BadSize);
}

#[test]
fn facets_keep_to_the_tolerance_on_both_sides_of_a_wall() {
    let shell = ball(25, 48, 25.0, 0.8)
        .with_thickness(3.0, WallSide::Middle, coarse())
        .unwrap();
    for (f, radius) in [(END_FACE, 26.5), (START_FACE, 23.5)] {
        let off = face(&shell, f)
            .into_iter()
            .map(|t| (middle(t).len() - radius).abs())
            .fold(0.0, f64::max);
        assert!(off > 0.0 && off < 0.05, "{off}");
    }
}

#[test]
fn a_wall_has_its_thickness_everywhere_on_the_side_that_was_asked_for() {
    for (side, top) in [
        (WallSide::Front, 33.0),
        (WallSide::Back, 30.0),
        (WallSide::Middle, 31.5),
    ] {
        let plate = saddle(7).with_thickness(3.0, side, coarse()).unwrap();
        let [low, high] = wall_between(&plate, END_FACE, START_FACE);
        assert!(low > 2.94 && high < 3.06, "{low} {high}");
        assert_eq!((shell_count(&plate), plate.euler()), (1, 2));
        assert_sound(&plate);
        let over_middle = plate
            .points()
            .iter()
            .filter(|p| hypot(p.x, p.y) < 1e-6)
            .map(|p| p.z)
            .fold(0.0, f64::max);
        assert_near(over_middle, top, 1e-6);
    }
}

#[test]
fn rings_and_domes_become_walls_and_solids() {
    let t = coarse();
    // 2 pi^2 R r^2, less what the facets cut off
    let donut = torus(16, 30.0, 8.0);
    let full = 2.0 * PI * PI * 30.0 * 64.0;
    let ring = donut.filled(t).unwrap();
    assert!(ring.volume() < full && ring.volume() > 0.985 * full);
    assert_eq!((shell_count(&ring), ring.euler()), (1, 0));
    assert_sound(&ring);
    // a wall around a room without a way in
    let hollow = donut.with_thickness(1.0, WallSide::Back, t).unwrap();
    let wall = full * (1.0 - 49.0 / 64.0);
    assert_eq!(shell_count(&hollow), 2);
    assert_near(hollow.volume(), wall, 0.02 * wall);

    let dome = ball(9, 16, 25.0, 1.0);
    let half = 2.0 / 3.0 * PI * 25.0 * 25.0 * 25.0;
    let solid = dome.filled(t).unwrap();
    assert!(solid.volume() < half && solid.volume() > 0.99 * half);
    assert_sound(&solid);
    assert_looks_down(&solid);
    let cup = dome.with_thickness(2.0, WallSide::Back, t).unwrap();
    let [low, high] = wall_between(&cup, END_FACE, START_FACE);
    assert_eq!((shell_count(&cup), cup.euler()), (1, 2));
    assert!(low > 1.94 && high < 2.06, "{low} {high}");
    // both ends open, so the lids are flat rings
    let barrel = ball(7, 16, 25.0, 0.6).filled(t).unwrap();
    let (s, _) = sin_cos_degrees(54.0);
    let zone = PI * 25.0 * s * (625.0 - 625.0 * s * s / 3.0);
    assert!(barrel.volume() < zone && barrel.volume() > 0.99 * zone);
    assert_eq!(barrel.euler(), 2);
}

#[test]
fn a_block_stands_on_a_plane_under_the_surface() {
    let t = coarse();
    // the saddle rises as much as it falls, so its mean height is that of its middle
    let block = saddle(7).down_to(level(0.0), t).unwrap();
    assert_near(block.volume(), 80.0 * 80.0 * 30.0, 30.0);
    assert_eq!(block.euler(), 2);
    assert_sound(&block);
    let size = block.bounds().size();
    assert_near((size - v3(80.0, 80.0, 46.0)).len(), 0.0, 1e-6);
    assert_looks_down(&block);
    // up to a plane over it, where the surface shows its back
    let above = Plane::facing(v3(0.0, 0.0, 60.0), Direction::Z.reversed()).unwrap();
    let over = saddle(7).down_to(above, t).unwrap();
    assert_near(over.volume(), 80.0 * 80.0 * 30.0, 30.0);
    assert_near(over.bounds().high.z, 60.0, 1e-9);
    // a ring around a hole: a cone from 20 mm at height 10 to 10 mm at height 16
    let cone = FreeSurface::along(2, 24, RINGS, |u, v| {
        let (s, c) = sin_cos_degrees(360.0 * u);
        let r = 20.0 - 10.0 * v;
        v3(r * c, r * s, 10.0 + 6.0 * v)
    });
    let funnel = cone.unwrap().down_to(level(0.0), t).unwrap();
    // the ring of 300 pi mm2 times the height, weighted by radius: 10 and then 6 mm more towards
    // the hole
    let volume = PI * (300.0 * 10.0 + 6.0 / 10.0 * (20.0 * 300.0 - 2.0 / 3.0 * 7000.0));
    assert_near(funnel.volume(), volume, 0.01 * volume);
    assert_eq!(funnel.euler(), 0);
    assert_sound(&funnel);
}

#[test]
fn a_wall_that_a_bend_cannot_take_is_refused_with_its_place() {
    // the front of the saddle bends towards x, with a radius of 50 mm in the middle
    let e = refusal(saddle(17).with_thickness(60.0, WallSide::Front, Tolerance::default()));
    let TooThick { radius } = e.kind else {
        panic!("{e}")
    };
    assert_near((e.place.unwrap() - v3(0.0, 0.0, 30.0)).len(), 0.0, 1e-6);
    assert_near(radius, 50.0, 0.5);
    // half of the wall lies on each side, so twice of that fits nearly
    let thick = saddle(17).with_thickness(90.0, WallSide::Middle, coarse());
    assert_eq!(shell_count(&thick.unwrap()), 1);
    // inside of the ball its radius is the limit, and outside there is none
    let round = ball(13, 24, 10.0, 0.7);
    let e = refusal(round.with_thickness(10.1, WallSide::Back, Tolerance::default()));
    let TooThick { radius } = e.kind else {
        panic!("{e}")
    };
    assert_near(radius, 10.0, 0.1);
    let outside = round.with_thickness(10.1, WallSide::Front, coarse());
    assert!(outside.unwrap().volume() > 0.0);
}

#[test]
fn a_surface_that_runs_into_itself_or_hangs_over_is_refused() {
    let t = coarse();
    // one and a half turns of a roll whose layers lie 1.5 mm apart
    let roll = FreeSurface::along(2, 40, OPEN, |u, v| {
        let (s, c) = sin_cos_degrees(540.0 * u);
        let r = 12.0 + 2.25 * u;
        v3(r * c, r * s, 10.0 * v)
    })
    .unwrap();
    let thin = roll.with_thickness(1.0, WallSide::Middle, t).unwrap();
    assert_eq!(shell_count(&thin), 1);
    let e = refusal(roll.with_thickness(2.0, WallSide::Middle, t));
    assert_eq!(e.kind, Crosses);
    // the layers meet between 12 and 15 mm from the middle
    let p = e.place.unwrap();
    let r = hypot(p.x, p.y);
    assert!((11.0..=15.3).contains(&r), "{r}");
    assert_eq!(kind_of(roll.down_to(level(-5.0), t)), Overhang);
    // a ramp of one and a half turns lies over itself, though it leans nowhere
    let ramp = FreeSurface::along(3, 40, OPEN, |u, v| {
        let (s, c) = sin_cos_degrees(540.0 * u);
        let r = 10.0 + 10.0 * v;
        v3(r * c, r * s, 30.0 * u)
    });
    let e = refusal(ramp.unwrap().down_to(level(-5.0), t));
    assert_eq!(e.kind, Overlaps);
    let p = e.place.unwrap();
    assert_near(p.z, -5.0, 1e-9);
    let e = refusal(saddle(5).down_to(level(20.0), t));
    assert_eq!(e.kind, BelowFloor);
    assert_near(e.place.unwrap().z, 14.0, 1e-9);
    assert_eq!(kind_of(saddle(5).filled(t)), NotClosed);
    // a figure of eight has a flat end that crosses itself
    let eight = FreeSurface::along(2, 24, RINGS, |u, v| {
        let (_, c) = sin_cos_degrees(360.0 * u);
        let (d, _) = sin_cos_degrees(720.0 * u);
        v3(20.0 * c, 10.0 * d, 10.0 * v)
    });
    let e = refusal(eight.unwrap().filled(t));
    assert_eq!(e.kind, Overlaps);
    let p = e.place.unwrap();
    assert_near(hypot(p.x, p.y), 0.0, 1e-6);
}

#[test]
fn grids_that_make_no_surface_are_refused() {
    let low = vec![ORIGIN, v3(1.0, 0.0, 0.0)];
    let p = vec![low.clone(), vec![v3(0.0, 1.0, 0.0), v3(1.0, 1.0, 0.0)]];
    let middle = FreeSurface::through(&p, OPEN).unwrap().spot(0.5, 0.5);
    assert_near((middle.unwrap().at - v3(0.5, 0.5, 0.0)).len(), 0.0, 1e-12);
    let through = |points: &[Vec<V3>], ends| kind_of(FreeSurface::through(points, ends));
    assert_eq!(through(&p[..1], OPEN), Uneven);
    assert_eq!(through(&[low.clone(), vec![ORIGIN]], OPEN), Uneven);
    assert_eq!(through(&p, RINGS), Uneven);
    assert_eq!(through(&[low.clone(), low.clone()], OPEN), Doubled);
    let none = [low, vec![v3(f64::NAN, 0.0, 0.0), ORIGIN]];
    assert_eq!(through(&none, OPEN), Shape(OutOfReach));
    assert_eq!(kind_of(FreeSurface::near_points(&p, -1.0, OPEN)), BadSize);
    // all points on one line have no side
    let line = FreeSurface::along(3, 3, OPEN, |u, v| v3(u + v, 0.0, 0.0)).unwrap();
    let t = Tolerance::default();
    let e = refusal(line.with_thickness(1.0, WallSide::Middle, t));
    assert_eq!(e.kind, Pinched);
    assert!(e.place.is_some());
    let none = saddle(4).with_thickness(0.0, WallSide::Middle, t);
    assert_eq!(kind_of(none), BadSize);
}

/// Points on the saddle, each up to `noise` away from it in height, the same ones for every seed
fn noisy(count: u32, noise: f64, seed: u64) -> Vec<Vec<V3>> {
    let mut state = seed;
    let place = |i: u32| 80.0 * f64::from(i) / f64::from(count - 1) - 40.0;
    let mut one = |r: u32, c: u32| {
        state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
        let (x, y) = (place(c), place(r));
        let shift = noise * (2.0 * state as f64 / 2_147_483_648.0 - 1.0);
        v3(x, y, (x * x - y * y) / 100.0 + 30.0 + shift)
    };
    (0..count)
        .map(|r| (0..count).map(|c| one(r, c)).collect())
        .collect()
}

/// How far a surface is from the saddle at most and in the mean, and how much it leans at most
fn miss(s: &FreeSurface) -> [f64; 3] {
    let (mut off, mut turned, mut squares) = (0f64, 0f64, 0f64);
    for (i, j) in (0..60).flat_map(|i| (0..60).map(move |j| (i, j))) {
        let one = s.spot(f64::from(i) / 59.0, f64::from(j) / 59.0).unwrap();
        let (x, y) = (one.at.x, one.at.y);
        let miss = (one.at.z - (x * x - y * y) / 100.0 - 30.0).abs();
        let front = v3(-x / 50.0, y / 50.0, 1.0).unit();
        off = off.max(miss);
        turned = turned.max((one.front.vector() - front).len());
        squares += miss * miss;
    }
    [off, (squares / 3600.0).sqrt(), turned]
}

#[test]
fn noise_in_measured_points_does_not_get_into_the_surface() {
    let points = noisy(30, 0.2, 7);
    let s = FreeSurface::near_points(&points, 0.25, OPEN).unwrap();
    // the noise is 0.115 mm in the mean. A bent sheet keeps its bend, also at its edges
    let [off, mean, turned] = miss(&s);
    assert!(
        off < 0.14 && mean < 0.03 && turned < 0.05,
        "{off} {mean} {turned}"
    );
    let [off, _, turned] = miss(&FreeSurface::through(&points, OPEN).unwrap());
    assert!(off > 0.19 && turned > 0.15, "{off} {turned}");
    // none of the points is left behind
    let block = s.down_to(level(0.0), coarse()).unwrap();
    let top = face(&block, END_FACE);
    let far = points
        .iter()
        .flatten()
        .map(|&p| gap_to_all(&top, p))
        .fold(0.0, f64::max);
    assert!(far > 0.15 && far < 0.25 + 0.05, "{far}");
    // rings and tips stay closed
    let rough: Vec<Vec<V3>> = (0..9)
        .map(|r| {
            let (h, w) = sin_cos_degrees(90.0 * f64::from(r) / 8.0);
            (0..16)
                .map(|c| {
                    let (s, k) = sin_cos_degrees(360.0 * f64::from(c) / 16.0);
                    let p = v3(25.0 * w * k, 25.0 * w * s, 25.0 * h);
                    p * (1.0 + 0.002 * sin(p.x * 91.0 + p.y * 57.0))
                })
                .collect()
        })
        .collect();
    let dome = FreeSurface::near_points(&rough, 0.1, RINGS).unwrap();
    let dome = dome.filled(coarse()).unwrap();
    assert_eq!(dome.euler(), 2);
    assert_near(dome.volume(), 2.0 / 3.0 * PI * 15625.0, 500.0);
}
