//! Textures compared with integrals over their free surfaces, which take the lengths along these

use std::f64::consts::{PI, TAU};

use super::*;
use crate::detail::texture::TextureEnd;
use crate::freeform::{ControlOptions, GuidedLoftOptions, LineEnds, SurfaceOptions, WallSide};
use crate::path::{Loop, RectanglePosition};
use crate::plane::{Plane, PlaneName};
use crate::trig::{cos, sin, sin_cos_degrees};

const PLAIN: Tolerance = Tolerance::STANDARD;

const RINGS: SurfaceOptions = SurfaceOptions {
    rows: LineEnds::Ring,
    columns: LineEnds::Open,
};

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

/// Asserts one sound body with as many holes as the part had
#[track_caller]
fn assert_one_body(s: &Solid, part: &Solid) {
    assert_eq!(s.self_crossing(), Ok(None));
    assert_eq!((s.shell_count(), s.euler()), (1, part.euler()));
}

/// A lampshade whose rings turn from round to a clover
fn shade() -> FreeSurface {
    FreeSurface::along(5, 24, RINGS, |u, v| {
        let (s, c) = sin_cos_degrees(360.0 * u);
        let (wave, _) = sin_cos_degrees(360.0 * 3.0 * u);
        let radius = 25.0 - 8.0 * v * v + 2.0 * wave * (1.0 - v);
        v3(radius * c, radius * s, 40.0 * v)
    })
    .unwrap()
}

/// The height of a bump that fits copies of itself on all sides
fn bump(x: f64, y: f64) -> f64 {
    0.5 + 0.25 * cos(TAU * x) + 0.25 * cos(TAU * y)
}

fn map(columns: u32, rows: u32, f: impl Fn(f64, f64) -> f64) -> HeightMap {
    let middle = |i: u32, n: u32| (f64::from(i) + 0.5) / f64::from(n);
    let row = |r: u32| -> Vec<f64> {
        (0..columns)
            .map(|c| f(middle(c, columns), middle(r, rows)))
            .collect()
    };
    HeightMap::new(&(0..rows).map(row).collect::<Vec<_>>()).unwrap()
}

/// Bumps side by side and one over the other
fn bumps(across: u32, up: u32) -> HeightMap {
    map(24 * across, 24 * up, |x, y| {
        bump(f64::from(across) * x, f64::from(up) * y)
    })
}

/// A texture that goes on past both ends
fn open(span: TextureSpan, height: f64, relief: f64, cell: f64) -> TextureOptions {
    TextureOptions {
        relief,
        cell,
        low: TextureEnd::Open,
        high: TextureEnd::Open,
        ..TextureOptions::new(span, height)
    }
}

impl FreeSkin {
    /// The space between two heights in front of the surface, over a map of a size around the place
    ///
    /// Over a point of the surface, a piece at a height has grown or shrunk by both of its bends
    fn space_between(
        &self,
        size: V2,
        from: impl Fn(f64, f64) -> f64,
        to: impl Fn(f64, f64) -> f64,
    ) -> f64 {
        const LINES: u32 = 300;
        let n = &self.surface.net;
        let share = |i: u32| (f64::from(i) + 0.5) / f64::from(LINES);
        let mut sum = 0.0;
        for v in (0..LINES).map(share) {
            let up = spot_at(&n.stops_up, v);
            let line = n.line(&Shares::new(n.degree_up, up.piece, up.way));
            let y = (self.column.length_at(v) - self.place.y) / size.y + 0.5;
            if !(0.0..=1.0).contains(&y) {
                continue;
            }
            for u in (0..LINES).map(share) {
                let x = (self.row.length_at(u) - self.place.x) / size.x + 0.5;
                if !(0.0..=1.0).contains(&x) {
                    continue;
                }
                let along = spot_at(&n.stops_along, u);
                let shares = Shares::new(n.degree_along, along.piece, along.way);
                let l = line.look(n.degree_along, &shares);
                let b = l.bends(l.front().unwrap());
                let wide = n.stops_along[along.piece + 1] - n.stops_along[along.piece];
                let tall = n.stops_up[up.piece + 1] - n.stops_up[up.piece];
                let area = l.along.cross(l.up).len() / (wide * tall);
                let up_to = |h: f64| {
                    h - h * h * (b.least + b.most) / 2.0 + h * h * h * b.least * b.most / 3.0
                };
                sum += area * (up_to(to(x, y)) - up_to(from(x, y)));
            }
        }
        sum / f64::from(LINES * LINES)
    }
}

/// How high a part reaches over a place of the floor
fn top_over(s: &Solid, x: f64, y: f64) -> f64 {
    let at = v2(x, y);
    s.triangles().fold(f64::NEG_INFINITY, |top, t| {
        let corners = s.triangle(t);
        let [p, q, r] = corners.map(|c| v2(c.x, c.y) - at);
        let shares = [q.cross(r), r.cross(p), p.cross(q)];
        let all: f64 = shares.iter().sum();
        if all > 0.0 && shares.iter().all(|&s| s >= 0.0) {
            let height: f64 = corners.iter().zip(shares).map(|(c, s)| c.z * s).sum();
            top.max(height / all)
        } else {
            top
        }
    })
}

#[test]
fn a_texture_takes_what_an_integral_says() {
    let surface = shade();
    let part = surface.with_thickness(3.0, WallSide::Back, PLAIN).unwrap();
    let on = surface.whole_skin(0.0).unwrap();
    let size = on.size();
    let o = open(TextureSpan::Around(4), size.y, 0.8, 0.8);
    let t = part
        .engraved_free_texture(&bumps(1, 3), &on, o, PLAIN)
        .unwrap();
    assert_one_body(&t.solid, &part);
    let gone = on.space_between(
        size,
        |x, y| bump(4.0 * x, 3.0 * y) * (0.8 - t.margin) - 0.8,
        |_, _| 0.0,
    );
    assert_near(
        part.volume() - t.solid.volume(),
        gone,
        0.006 * size.x * size.y,
    );
}

#[test]
fn a_texture_on_the_back_of_a_wall_is_not_mirrored() {
    let surface = shade();
    let part = surface.with_thickness(3.0, WallSide::Back, PLAIN).unwrap();
    let on = surface.whole_skin(-3.0).unwrap();
    let size = v2(30.0, 24.0);
    // higher towards the right, as seen from inside of the shade
    let ramp = map(60, 48, |x, y| x * y);
    let o = TextureOptions {
        relief: 0.8,
        cell: 0.6,
        ..TextureOptions::new(TextureSpan::Width(size.x), size.y)
    };
    let t = part.raised_free_texture(&ramp, &on, o, PLAIN).unwrap();
    assert_eq!(t.solid.self_crossing(), Ok(None));
    // the rows run the other way there, and the rows of the map count from above
    let more = on.space_between(
        size,
        |x, y| -(3.0 + t.margin + (1.0 - x) * (1.0 - y) * (0.8 - t.margin)),
        |_, _| -3.0,
    );
    assert_near(
        t.solid.volume() - part.volume(),
        more,
        0.006 * size.x * size.y,
    );
    // the volume alone does not see the side, so look at two corners of the map
    for x in [0.1, 0.9] {
        let u = on.row.share_at(on.place.x + (0.5 - x) * size.x);
        let v = on.column.share_at(on.place.y + 0.4 * size.y);
        let spot = surface.spot(u, v).unwrap();
        let height = 3.0 + t.margin + x * 0.1 * (0.8 - t.margin);
        let top = spot.at - spot.front.vector() * height;
        assert_near(t.solid.nearest(top).unwrap().distance_to(top), 0.0, 0.012);
    }
}

#[test]
fn a_texture_covers_a_ring_of_rings_without_a_seam() {
    let ends = SurfaceOptions {
        rows: LineEnds::Ring,
        columns: LineEnds::Ring,
    };
    let ring = FreeSurface::along(24, 16, ends, |u, v| {
        let (s, c) = sin_cos_degrees(360.0 * u);
        let (y, x) = sin_cos_degrees(360.0 * v);
        // the pipe of the ring gets thicker and thinner on its way
        let tube = 5.0 + y;
        v3((18.0 + tube * c) * x, (18.0 + tube * c) * y, -tube * s)
    })
    .unwrap();
    let part = ring.filled(PLAIN).unwrap();
    let on = ring.whole_skin(0.0).unwrap();
    let size = on.size();
    let o = TextureOptions {
        cell: 0.9,
        ..TextureOptions::new(TextureSpan::Around(8), size.y)
    };
    let t = part
        .engraved_free_texture(&bumps(1, 1), &on, o, PLAIN)
        .unwrap();
    assert_one_body(&t.solid, &part);
    assert_eq!(part.euler(), 0);
    let gone = on.space_between(
        size,
        |x, y| bump(8.0 * x, y) * (0.6 - t.margin) - 0.6,
        |_, _| 0.0,
    );
    assert_near(
        part.volume() - t.solid.volume(),
        gone,
        0.01 * size.x * size.y,
    );
}

#[test]
fn a_texture_runs_along_a_bent_pipe() {
    // up for 4 mm, then a quarter of a turn with a radius of 10 mm, and on for 12 mm
    let bend = 5.0 * PI;
    let pipe = FreeSurface::along(28, 24, RINGS, |u, v| {
        let way = v * (4.0 + bend + 12.0);
        let turn = ((way - 4.0) / bend).clamp(0.0, 1.0) * 90.0;
        let (s, c) = sin_cos_degrees(turn);
        let past = (way - 4.0 - bend).max(0.0);
        let middle = v3(10.0 - 10.0 * c + past, 0.0, way.min(4.0) + 10.0 * s);
        // the middle of each ring is on the side of the bend
        let (y, x) = sin_cos_degrees(360.0 * u + 90.0);
        // the way out of the pipe at zero is away from the middle of the bend
        middle + v3(-c, 0.0, s) * (5.0 * x) + v3(0.0, -1.0, 0.0) * (5.0 * y)
    })
    .unwrap();
    let part = pipe.with_thickness(1.6, WallSide::Back, PLAIN).unwrap();
    let on = pipe.whole_skin(0.0).unwrap();
    let size = on.size();
    let o = open(TextureSpan::Around(4), size.y, 0.6, 0.6);
    let t = part
        .engraved_free_texture(&bumps(1, 2), &on, o, PLAIN)
        .unwrap();
    assert_one_body(&t.solid, &part);
    let gone = on.space_between(
        size,
        |x, y| bump(4.0 * x, 2.0 * y) * (0.6 - t.margin) - 0.6,
        |_, _| 0.0,
    );
    assert_near(
        part.volume() - t.solid.volume(),
        gone,
        0.01 * size.x * size.y,
    );
    // lengths are true through the place, which is on the side of the bend. Its inside is 5 mm from
    // the center and its outside 15
    let TextureScale::Free {
        least,
        largest,
        skew,
    } = t.scale
    else {
        panic!("{:?}", t.scale)
    };
    assert!((2.5..3.3).contains(&(largest.y / least.y)), "{largest:?}");
    assert_near(largest.x, 1.0, 0.01);
    assert!(skew < 3.0, "{skew}");
}

#[test]
fn a_texture_goes_around_the_wall_of_a_loft() {
    let outline = |x: f64, y: f64, radius: f64, z: f64| {
        Loop::rounded_rectangle(x, y, radius, RectanglePosition::default())
            .unwrap()
            .on(Plane::named(PlaneName::Xy, z).unwrap())
    };
    let outlines = [
        outline(30.0, 24.0, 8.0, 0.0),
        outline(38.0, 30.0, 12.0, 14.0),
        outline(26.0, 26.0, 9.0, 30.0),
    ];
    let wall = FreeSurface::loft(&outlines, &GuidedLoftOptions::default()).unwrap();
    let part = wall.filled(PLAIN).unwrap();
    let on = wall.whole_skin(0.0).unwrap();
    let o = TextureOptions {
        cell: 0.7,
        ..TextureOptions::new(TextureSpan::Around(6), 20.0)
    };
    let t = part
        .engraved_free_texture(&bumps(1, 1), &on, o, PLAIN)
        .unwrap();
    assert_one_body(&t.solid, &part);
    let size = v2(on.size().x, 20.0);
    let gone = on.space_between(
        size,
        |x, y| bump(6.0 * x, y) * (0.6 - t.margin) - 0.6,
        |_, _| 0.0,
    );
    assert_near(
        part.volume() - t.solid.volume(),
        gone,
        0.01 * size.x * size.y,
    );
}

#[test]
fn the_place_of_a_whole_skin_is_the_middle_of_its_row_and_its_column() {
    let ends = SurfaceOptions::default();
    let sheet = FreeSurface::along(6, 6, ends, |u, v| {
        v3(20.0 * (u + u * u), 40.0 * (v + u * v * v), 0.0)
    })
    .unwrap();
    let on = sheet.whole_skin(0.0).unwrap();
    assert!(on.size().x > 39.0 && on.size().y > 40.0);
    assert_near(on.place.x, 0.5 * on.size().x, 1e-6);
    assert_near(on.place.y, 0.5 * on.size().y, 1e-6);
}

#[test]
fn lengths_are_true_where_a_surface_runs_unevenly() {
    let row = |xs: [f64; 4], y: f64| xs.map(|x| v3(x, y, 0.0)).to_vec();
    // the points crowd at one end a thousand times closer than at the other
    let xs = [0.0, 0.1, 0.2, 1000.0];
    let straight = ControlOptions {
        degree_up: 1,
        ..ControlOptions::default()
    };
    let sheet = FreeSurface::from_controls(&[row(xs, 0.0), row(xs, 20.0)], &straight).unwrap();
    let on = sheet.whole_skin(0.0).unwrap();
    assert_near(on.size().x, 1000.0, 1e-6);
    for i in 0..=1000 {
        assert_near(on.spot_at(f64::from(i), 10.0).x, f64::from(i), 0.001);
    }
    // a ramp lies where its map says
    let ramp = map(100, 2, |x, _| x);
    let part = sheet.with_thickness(2.0, WallSide::Back, PLAIN).unwrap();
    let o = TextureOptions {
        relief: 1.0,
        cell: 0.2,
        ..TextureOptions::new(TextureSpan::Width(10.0), 10.0)
    };
    let t = part.raised_free_texture(&ramp, &on, o, PLAIN).unwrap();
    for x in [-3.0, -0.7, 0.0, 1.1, 4.0] {
        let wanted = t.margin + (0.5 + 0.1 * x) * (1.0 - t.margin);
        assert_near(top_over(&t.solid, 500.0 + x, 10.03), wanted, 0.003);
    }
}

#[test]
fn lengths_are_true_where_weights_bend_a_surface() {
    // a quarter of a circle, whose lengths are angles
    let half = 0.5_f64.sqrt();
    let arc = [(50.0, 0.0), (50.0, 50.0), (0.0, 50.0)];
    let row = |z: f64| arc.map(|(x, y)| v3(x, y, z)).to_vec();
    let options = ControlOptions {
        degree_along: 2,
        degree_up: 1,
        weights: Some(vec![vec![1.0, half, 1.0]; 2]),
        ..ControlOptions::default()
    };
    let bent = FreeSurface::from_controls(&[row(0.0), row(20.0)], &options).unwrap();
    let on = bent.whole_skin(0.0).unwrap();
    assert_near(on.size().x, 25.0 * PI, 1e-5);
    for i in 0..=78 {
        let s = sin(f64::from(i) / 50.0);
        assert_near(on.spot_at(f64::from(i), 10.0).y, 50.0 * s, 0.001);
    }
}
