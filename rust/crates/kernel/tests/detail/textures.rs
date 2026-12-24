use std::f64::consts::{PI, TAU};

use bloodcad_kernel::{
    BoxPosition,
    DetailErrorKind::{
        self, BadDepth, BadTexture, CannotClose, OffFace, OverlapsItself, Skin as OnSkin, TooDeep,
        TooFine,
    },
    Direction, END_FACE, HeightMap, HeightMapError, ORIGIN, Path, Room, START_FACE, Skin,
    SkinErrorKind, Solid, Texture, TextureOptions,
    TextureSpan::{self, Around, Width},
    Tolerance, V3, block,
    trig::{atan2, cos},
    v2, v3,
};

use super::made::{
    assert_one_body, assert_sound, corners, pointed, post, radius_of, standing, upright,
};
use super::turned::turned;
use crate::support::{assert_near, stood};

pub(super) const PLAIN: Tolerance = Tolerance::STANDARD;

/// The two ways a texture goes from its surface
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Way {
    Raised,
    Engraved,
}

impl Way {
    pub(super) const BOTH: [Self; 2] = [Self::Raised, Self::Engraved];

    /// Puts a texture on a part
    #[track_caller]
    pub(super) fn put(
        self,
        part: &Solid,
        map: &HeightMap,
        on: &Skin,
        o: TextureOptions,
    ) -> Texture {
        self.put_within(part, map, on, o, PLAIN)
    }

    #[track_caller]
    pub(super) fn put_within(
        self,
        part: &Solid,
        map: &HeightMap,
        on: &Skin,
        o: TextureOptions,
        tolerance: Tolerance,
    ) -> Texture {
        match self {
            Self::Raised => part.raised_texture(map, on, o, tolerance),
            Self::Engraved => part.engraved_texture(map, on, o, tolerance),
        }
        .unwrap()
    }

    /// Why a texture is refused, or nothing when it is not
    pub(super) fn refusal(
        self,
        part: &Solid,
        map: &HeightMap,
        on: &Skin,
        o: TextureOptions,
    ) -> Option<DetailErrorKind> {
        let made = match self {
            Self::Raised => part.raised_texture(map, on, o, PLAIN),
            Self::Engraved => part.engraved_texture(map, on, o, PLAIN),
        };
        made.err().map(|e| e.kind)
    }

    /// The corners of the textured face
    pub(super) fn textured(self, s: &Solid, part: &Solid) -> Vec<V3> {
        let face = match self {
            Self::Raised => END_FACE,
            Self::Engraved => START_FACE,
        };
        corners(s, face.behind(part))
    }

    /// 1 for up and -1 for down
    fn sign(self) -> f64 {
        match self {
            Self::Raised => 1.0,
            Self::Engraved => -1.0,
        }
    }
}

/// A map from a function of the place from the left and from the top, both 0 to 1
pub(super) fn map(columns: u32, rows: u32, f: impl Fn(f64, f64) -> f64) -> HeightMap {
    let middle = |i: u32, n: u32| (f64::from(i) + 0.5) / f64::from(n);
    let row = |r: u32| -> Vec<f64> {
        (0..columns)
            .map(|c| f(middle(c, columns), middle(r, rows)))
            .collect()
    };
    HeightMap::new(&(0..rows).map(row).collect::<Vec<_>>()).unwrap()
}

/// A map with the same height everywhere
pub(super) fn even(height: f64) -> HeightMap {
    map(2, 2, |_, _| height)
}

/// Waves across, with their full height at both edges, so that copies fit
fn waves(columns: u32, rows: u32) -> HeightMap {
    map(columns, rows, |x, _| 0.5 + 0.5 * cos(TAU * x))
}

fn relief(o: TextureOptions, relief: f64, cell: f64) -> TextureOptions {
    TextureOptions { relief, cell, ..o }
}

#[test]
fn a_texture_has_the_height_of_its_map_on_a_flat_face() {
    let part = stood(30.0, 20.0, 5.0);
    let top = part.skin_at(v3(15.0, 10.0, 5.0), Direction::Y).unwrap();
    let o = relief(TextureOptions::new(Width(20.0), 10.0), 0.8, 1.0);
    // all high, and all low, which leaves the margin
    for (value, high) in [(1.0, 0.8), (0.0, 0.01)] {
        let t = Way::Raised.put(&part, &map(4, 4, |_, _| value), &top, o);
        assert_near(t.solid.volume() - part.volume(), 200.0 * high, 1e-6);
        assert!(t.triangles < 100, "{}", t.triangles);
        assert_near(t.margin, 0.01, 1e-12);
        assert_near(t.solid.bounds().high.z, 5.0 + high, 1e-9);
        let e = Way::Engraved.put(&part, &map(4, 4, |_, _| 1.0 - value), &top, o);
        assert_near(part.volume() - e.solid.volume(), 200.0 * high, 1e-6);
    }
    // half of the map is high. The top row of the map lies at the upper end, and the left column on
    // the left
    let corner = map(20, 10, |x, y| if x < 0.5 && y < 0.5 { 1.0 } else { 0.0 });
    let made = Way::Raised.put(&part, &corner, &top, relief(o, 1.01, 0.5));
    assert_one_body(&made.solid, &part);
    let seen = [(10.0, 13.0), (20.0, 13.0), (10.0, 7.0), (20.0, 7.0)]
        .map(|(x, y)| made.solid.contains(v3(x, y, 5.9)));
    assert_eq!(seen, [true, false, false, false]);
    // the flank blends over one number of the map, so the middle of the step stays in place
    let wanted = 200.0 * 0.01 + 50.0;
    assert_near(made.solid.volume() - part.volume(), wanted, 0.3);
}

#[test]
fn a_texture_keeps_the_steps_between_its_numbers() {
    let part = stood(30.0, 30.0, 5.0);
    let top = part.skin_at(v3(15.0, 15.0, 5.0), Direction::Y).unwrap();
    // a ramp across, at the resolution of the map, finer and coarser
    let ramp = map(20, 3, |x, _| x);
    for cell in [0.5, 1.0, 2.0] {
        let o = relief(TextureOptions::new(Width(20.0), 9.0), 1.01, cell);
        let t = Way::Raised.put(&part, &ramp, &top, o);
        assert_near(t.solid.volume() - part.volume(), 180.0 * (0.01 + 0.5), 1e-6);
        let mut looked = 0;
        for h in Way::Raised.textured(&t.solid, &part) {
            let share = (h.x - 5.0) / 20.0;
            // half a number at each end is flat
            if share > 0.06 && share < 0.94 {
                assert_near(h.z, 5.01 + share, 1e-9);
                looked += 1;
            }
        }
        // the ramp joins into two triangles, whose corners lie at its ends
        assert!(looked > 0 || t.triangles < 20, "{looked}");
        assert!(t.cell.x <= cell && t.cell.y <= cell, "{:?}", t.cell);
        assert_near(t.overhang, 0.0, 1e-9);
    }
    // the same ramp upwards leans out by 1 in 20
    let o = relief(TextureOptions::new(Width(9.0), 20.0), 1.01, 0.5);
    let t = Way::Raised.put(&part, &map(3, 20, |_, y| 1.0 - y), &top, o);
    assert_near(t.overhang, atan2(1.0, 20.0).to_degrees(), 1e-6);
}

#[test]
fn a_texture_goes_around_a_cylinder_and_closes() {
    let part = upright(12.0, 20.0);
    let bore = upright(16.0, 20.0)
        .cut(&post(12.0, 30.0, -5.0, PLAIN))
        .unwrap();
    let wave = waves(24, 6);
    let o = relief(TextureOptions::new(Around(20), 12.0), 0.7, 0.4);
    let around = TAU * 12.0;
    let area = around * 12.0;
    for (s, side) in [(part, 1.0), (bore, -1.0)] {
        let on = standing(&s, v3(0.0, -12.0, 10.0));
        for way in Way::BOTH {
            let t = way.put(&s, &wave, &on, o);
            assert_one_body(&t.solid, &s);
            let cells = around / t.cell.x;
            assert_near(cells, cells.round(), 1e-9);
            assert!(t.cell.x <= 0.4);
            // the mean of the wave, which is half of the relief above the margin
            let mean = t.margin + 0.5 * (0.7 - t.margin);
            let out = way.sign() * side;
            let wanted = area * mean * (1.0 + out * mean / 24.0);
            assert_near((t.solid.volume() - s.volume()).abs(), wanted, 0.012 * area);
            // the highest and the lowest points lie where the options say
            let radii = way.textured(&t.solid, &s).into_iter().map(radius_of);
            let (low, high) = radii.fold((100.0_f64, 0.0_f64), |(low, high), r| {
                (low.min(r), high.max(r))
            });
            let reach = 12.0 + out * 0.7;
            // the averages of a wave stay a little below its peaks
            let off = if reach > 12.0 {
                reach - high
            } else {
                low - reach
            };
            assert!(off > -1e-9 && off < 0.02, "{off}");
        }
    }
}

#[test]
fn a_patch_of_texture_lies_on_a_cylinder_and_a_cone_at_any_angle() {
    let bumps = map(30, 30, |x, y| {
        0.5 - 0.25 * cos(3.0 * TAU * x) - 0.25 * cos(3.0 * TAU * y)
    });
    let lean = Direction::new(v3(0.6, 0.0, 0.8)).unwrap();
    let o = relief(TextureOptions::new(Width(12.0), 12.0), 0.8, 0.4);
    for part in [upright(12.0, 24.0), pointed(16.0, 8.0, 24.0, PLAIN)] {
        for up in [Direction::Z, lean] {
            let on = part.skin_at(v3(0.0, -12.0, 12.0), up).unwrap();
            for way in Way::BOTH {
                let t = way.put(&part, &bumps, &on, o);
                assert_one_body(&t.solid, &part);
                let taken = (t.solid.volume() - part.volume()).abs();
                let mean = t.margin + 0.5 * (0.8 - t.margin);
                assert_near(taken, 144.0 * mean, 144.0 * 0.03);
            }
        }
    }
}

#[test]
fn a_texture_that_runs_out_keeps_its_middle_with_cells_as_large_as_the_map() {
    let tile = stood(20.0, 20.0, 5.0);
    let on = tile.skin_at(v3(10.0, 10.0, 5.0), Direction::Y).unwrap();
    let o = TextureOptions {
        fade: 2.0,
        ..relief(TextureOptions::new(Width(12.0), 12.0), 1.0, 20.0)
    };
    // one corner in the middle stands 1 mm high and the edges lie on the face. Each cell is a
    // pyramid over half of its square
    for (way, value) in [(Way::Raised, 1.0), (Way::Engraved, 0.0)] {
        let t = way.put(&tile, &even(value), &on, o);
        assert_sound(&t.solid);
        assert_eq!(t.cell, v2(6.0, 6.0));
        assert_near((t.solid.volume() - tile.volume()).abs(), 24.0, 1.0);
    }
}

#[test]
fn textures_that_do_not_fit_are_refused_with_the_reason() {
    let part = upright(12.0, 20.0);
    let on = standing(&part, v3(0.0, -12.0, 10.0));
    let ramp = map(4, 4, |x, _| x);
    let good = TextureOptions::new(Width(10.0), 8.0);
    let with = |span: TextureSpan| TextureOptions { span, ..good };
    let at_most = |most_triangles: usize| TextureOptions {
        most_triangles,
        ..good
    };
    let tall = |height: f64| TextureOptions { height, ..good };
    let cases = [
        (good, None),
        (with(Width(0.0)), Some(BadTexture)),
        (tall(f64::NAN), Some(BadTexture)),
        (TextureOptions { cell: 0.0, ..good }, Some(BadTexture)),
        (TextureOptions { fade: 4.1, ..good }, Some(BadTexture)),
        (TextureOptions { fade: -1.0, ..good }, Some(BadTexture)),
        (with(Around(0)), Some(BadTexture)),
        (relief(good, 0.01, 0.4), Some(BadDepth)),
        (relief(good, -1.0, 0.4), Some(BadDepth)),
        // cells of a ramp join, but not into this few triangles
        (at_most(300), None),
        (at_most(20), Some(TooFine)),
        (relief(good, 0.6, 1e-4), Some(TooFine)),
        (tall(21.0), Some(OffFace)),
        (with(Width(75.5)), Some(OverlapsItself)),
    ];
    for (o, why) in cases {
        assert_eq!(Way::Raised.refusal(&part, &ramp, &on, o), why, "{o:?}");
    }
    let deep = relief(good, 12.0, 0.4);
    assert_eq!(
        Way::Engraved.refusal(&part, &ramp, &on, deep),
        Some(TooDeep)
    );
    // 2 mm of wall are left over a bore
    let tube = part.cut(&post(10.0, 30.0, -5.0, PLAIN)).unwrap();
    for (depth, why) in [(1.9, None), (2.1, Some(OffFace))] {
        let o = relief(good, depth, 0.4);
        assert_eq!(Way::Engraved.refusal(&tube, &even(0.0), &on, o), why);
    }
    let plate = stood(20.0, 20.0, 5.0);
    let flat = plate.skin_at(v3(10.0, 10.0, 5.0), Direction::Y).unwrap();
    let around = with(Around(2));
    assert_eq!(
        Way::Raised.refusal(&plate, &ramp, &flat, around),
        Some(CannotClose)
    );
    let across = part.skin_at(v3(0.0, -12.0, 10.0), Direction::X).unwrap();
    assert_eq!(
        Way::Raised.refusal(&part, &ramp, &across, around),
        Some(OnSkin(SkinErrorKind::NoDirection))
    );
}

#[test]
fn a_relief_that_facets_would_hide_tells_how_much_shows() {
    let part = upright(12.0, 20.0);
    let on = standing(&part, v3(0.0, -12.0, 10.0));
    let o = TextureOptions::new(Width(10.0), 8.0);
    let e = part
        .raised_texture(&even(1.0), &on, relief(o, 0.01, 0.4), PLAIN)
        .unwrap_err();
    let Some(Room::Depth { found, least }) = e.room else {
        panic!("{e:?}");
    };
    assert_near(found, 0.01, 0.0);
    assert_eq!(
        Way::Raised.refusal(&part, &even(1.0), &on, relief(o, least, 0.4)),
        Some(BadDepth)
    );
    let t = Way::Raised.put(&part, &even(1.0), &on, relief(o, least + 0.001, 0.4));
    assert_one_body(&t.solid, &part);
}

#[test]
fn a_height_map_is_a_full_grid_of_numbers_from_0_to_1() {
    use HeightMapError::{Even, OutOfRange, TooSmall, Uneven};
    let new = |rows: &[&[f64]]| HeightMap::new(rows);
    let stretched = |rows: &[&[f64]]| HeightMap::stretched(rows);
    assert_eq!(new(&[&[0.0, 1.0], &[0.5, 0.25]]).unwrap().rows(), 2);
    assert_eq!(new(&[&[0.0, 1.0]]), Err(TooSmall));
    assert_eq!(new(&[&[0.0], &[1.0]]), Err(TooSmall));
    assert_eq!(new(&[&[0.0, 1.0], &[0.5]]), Err(Uneven { row: 1 }));
    let off = |row, column| Err(OutOfRange { row, column });
    assert_eq!(new(&[&[0.0, 1.1], &[0.5, 0.5]]), off(0, 1));
    assert_eq!(new(&[&[0.0, 0.5], &[f64::NAN, 0.5]]), off(1, 0));
    let m = stretched(&[&[-3.0, 5.0], &[1.0, 5.0], &[-1.0, 3.0]]).unwrap();
    assert_eq!((m.columns(), m.rows()), (2, 3));
    assert_eq!(m.row(0), [0.0, 1.0]);
    assert_eq!(m.row(1), [0.5, 1.0]);
    assert_eq!(m.row(2), [0.25, 0.75]);
    assert_eq!(stretched(&[&[2.0, 2.0], &[2.0, 2.0]]), Err(Even));
    assert_eq!(stretched(&[&[2.0, f64::INFINITY], &[2.0, 2.0]]), off(0, 1));
}

#[test]
fn waves_up_a_wall_lean_out_as_far_as_their_slope() {
    let part = upright(12.0, 20.0);
    let on = standing(&part, v3(0.0, -12.0, 10.0));
    let up = map(4, 96, |_, y| 0.5 + 0.5 * cos(4.0 * TAU * y));
    for length in [1.5, 3.0] {
        let o = relief(TextureOptions::new(Width(4.0), 4.0 * length), 0.6, 0.1);
        let t = Way::Raised.put(&part, &up, &on, o);
        let wanted = atan2(PI * (0.6 - t.margin), length).to_degrees();
        assert_near(t.overhang, wanted, 2.0);
    }
}

#[test]
fn a_texture_may_be_exactly_as_high_as_its_part() {
    let rod = upright(12.0, 30.0);
    let side = standing(&rod, v3(12.0, 0.0, 15.0));
    let plate = block(v3(40.0, 30.0, 10.0), BoxPosition::Center(ORIGIN)).unwrap();
    let top = plate.skin_at(v3(0.0, 0.0, 5.0), Direction::Y).unwrap();
    // rings of 1 mm around and in a rod of 12 mm, a piece of one that is 20 mm wide, and all of a
    // flat top
    for (part, on, span, over, under) in [
        (&rod, &side, Around(2), 25.0 * PI, 23.0 * PI),
        (
            &rod,
            &side,
            Width(20.0),
            12.5 * 20.0 / 12.0,
            11.5 * 20.0 / 12.0,
        ),
        (&plate, &top, Width(40.0), 40.0, 40.0),
    ] {
        let o = relief(TextureOptions::new(span, 30.0), 1.0, 1.0);
        let up = Way::Raised.put(part, &even(1.0), on, o).solid;
        let down = Way::Engraved.put(part, &even(0.0), on, o).solid;
        for s in [&up, &down] {
            assert_sound(s);
            assert_eq!(s.euler(), 2);
        }
        let slack = 0.006 * 30.0;
        assert_near(up.volume() - part.volume(), 30.0 * over, slack * over);
        assert_near(part.volume() - down.volume(), 30.0 * under, slack * under);
    }
}

#[test]
fn a_groove_in_a_face_does_not_lift_the_texture_beside_it() {
    let rod = upright(12.0, 40.0);
    for (from, wide) in [(38.0, 1.0), (39.2, 0.5), (33.0, 2.0)] {
        let ring = post(13.0, wide, from, PLAIN)
            .cut(&upright(9.0, 50.0))
            .unwrap();
        let part = rod.cut(&ring).unwrap();
        let on = part
            .whole_skin_at(v3(12.0, 0.0, 10.0), Direction::Z)
            .unwrap();
        assert_near(on.length, from, 1e-6);
        let o = relief(TextureOptions::new(Around(1), from - 1.0), 3.0, 1.0);
        let t = Way::Raised.put(&part, &even(0.0), &on.skin, o);
        // the map only fills up the facets, up to 0.01 mm, and adds the margin
        let layer = (t.solid.volume() - part.volume()) / (TAU * 12.0 * (from - 1.0));
        assert!(t.margin < 0.05, "{}", t.margin);
        assert!(layer > t.margin && layer < t.margin + 0.01, "{layer}");
    }
    // a neck and a shoulder that join smoothly, with a groove in the neck
    let mut side = Path::start(v2(0.0, 0.0)).unwrap();
    side.line_to(v2(20.0, 0.0))
        .unwrap()
        .line_to(v2(20.0, 20.0))
        .unwrap()
        .cubic_to(v2(20.0, 30.0), v2(10.0, 30.0), v2(10.0, 40.0))
        .unwrap()
        .line_to(v2(10.0, 60.0))
        .unwrap()
        .line_to(v2(0.0, 60.0))
        .unwrap();
    let ring = post(12.0, 1.0, 55.0, PLAIN)
        .cut(&upright(8.0, 70.0))
        .unwrap();
    let grooved = turned(side, PLAIN).cut(&ring).unwrap();
    let neck = standing(&grooved, v3(10.0, 0.0, 44.0));
    let o = relief(TextureOptions::new(Around(1), 16.0), 2.5, 0.8);
    let t = Way::Raised.put(&grooved, &even(1.0), &neck, o);
    assert_sound(&t.solid);
    assert!(t.margin < 0.06, "{}", t.margin);
}

#[test]
fn a_texture_counts_the_triangles_that_are_left_in_the_part() {
    // upright flutes are flat strips from end to end, however many cells lie along them
    let rod = upright(20.0, 60.0);
    let flutes = waves(32, 2);
    let on = standing(&rod, v3(20.0, 0.0, 30.0));
    let o = TextureOptions {
        most_triangles: 8_000,
        ..relief(TextureOptions::new(Around(12), 50.0), 1.0, 0.8)
    };
    let t = Way::Raised.put(&rod, &flutes, &on, o);
    let left = Way::Raised.textured(&t.solid, &rod).len() / 3;
    assert_eq!(t.triangles, left);
    assert!(t.triangles > 200 && t.triangles < t.solid.triangle_count());
    let at_most = |most_triangles: usize| TextureOptions {
        most_triangles,
        ..o
    };
    let refused = Way::Raised.refusal(&rod, &flutes, &on, at_most(t.triangles - 1));
    assert_eq!(refused, Some(TooFine));
    let same = Way::Raised.put(&rod, &flutes, &on, at_most(t.triangles));
    assert_eq!(same.triangles, t.triangles);
}

#[test]
fn a_texture_whose_foot_reaches_the_axis_of_a_pin_is_refused_with_its_place() {
    let pin = upright(1.0, 10.0);
    let on = standing(&pin, v3(1.0, 0.0, 5.0));
    let o = relief(TextureOptions::new(Width(1.0), 4.0), 2.0, 0.5);
    let coarse = Tolerance::new(0.5, 30.0).unwrap();
    let e = pin.raised_texture(&even(1.0), &on, o, coarse).unwrap_err();
    assert_eq!(e.kind, TooDeep);
    assert!(e.spot().is_some());
}
