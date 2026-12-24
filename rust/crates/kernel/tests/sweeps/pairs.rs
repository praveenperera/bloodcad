//! Which outline and hole of a drawing go to which of the next one

use bloodcad_kernel::{
    Affine2, Drawing, LoftOptions, ShapeErrorKind, Sheet, Solid, SweepError, V2, V3, v2, v3,
};

use super::support::{
    assert_near, assert_shape, disc, level, on_circle, plate, refused, shifted, sound, together,
    turned,
};

fn lofted(low: &Drawing, high: &Drawing, height: f64) -> Result<Solid, SweepError> {
    level(low, 0.0).loft(&[level(high, height)], &LoftOptions::default())
}

#[test]
fn holes_and_outlines_go_to_the_ones_above_them_in_any_order() {
    let holes = [v2(-6.0, -4.0), v2(6.0, -4.0), v2(6.0, 4.0), v2(-6.0, 4.0)];
    let whole = plate(20.0, 14.0);
    let mut low = whole.clone();
    let mut high = whole.moved(Affine2::scale(0.5, 0.5)).unwrap();
    for (i, at) in holes.into_iter().enumerate() {
        let hole = shifted(&plate(2.0, 2.0), at.x, at.y);
        low = low.cut(&hole).unwrap();
        let at = holes[(i + 2) % 4] * 0.5;
        let hole = shifted(&plate(1.0, 1.0), at.x, at.y);
        high = high.cut(&hole).unwrap();
    }
    let s = sound(lofted(&low, &high, 6.0));
    // a frustum: h/3 (A + B + sqrt(A B)) with B a quarter of A
    let area = 20.0 * 14.0 - 16.0;
    assert_near(s.volume(), 6.0 / 3.0 * area * (1.0 + 0.25 + 0.5), 1e-9);
    assert_eq!(s.euler(), -6);
    let (small, large) = (plate(2.0, 2.0), shifted(&plate(4.0, 4.0), 9.0, 0.0));
    let two = together(&[small.clone(), large.clone()]);
    let posts = sound(lofted(&two, &together(&[large, small]), 3.0));
    assert_near(posts.volume(), 3.0 * 20.0, 1e-9);
    assert_eq!(posts.shell_count(), 2);
    for other in [&two, &low] {
        assert_eq!(refused(lofted(other, &whole, 3.0)), SweepError::Mismatch);
    }
}

fn two_squares(left: f64, right: f64) -> Drawing {
    together(&[
        shifted(&plate(left, left), -6.0, 0.0),
        shifted(&plate(right, right), 6.0, 0.0),
    ])
}

fn square_ring(size: f64, hole: f64) -> Drawing {
    plate(size, size).cut(&plate(hole, hole)).unwrap()
}

fn frustum(height: f64, low: f64, high: f64) -> f64 {
    height / 3.0 * (low * low + high * high + low * high)
}

#[test]
fn outlines_and_holes_stay_in_their_places_when_their_sizes_change() {
    // the walls between the squares keep 1 mm apart, and joining squares of one size would cross
    // them
    let (low, high) = (two_squares(2.0, 20.0), two_squares(20.0, 2.0));
    let posts = sound(lofted(&low, &high, 5.0));
    assert_near(posts.volume(), 2.0 * frustum(5.0, 2.0, 20.0), 1e-9);
    assert_eq!(posts.shell_count(), 2);
    let whole = plate(40.0, 24.0);
    let [low, high] = [low, high].map(|holes| whole.cut(&holes).unwrap());
    let frame = sound(lofted(&low, &high, 5.0));
    let wanted = 4800.0 - 2.0 * frustum(5.0, 2.0, 20.0);
    assert_near(frame.volume(), wanted, 1e-9);
    assert_eq!(frame.euler(), -2);
}

#[test]
fn what_lies_in_a_hole_stays_in_it() {
    // two rings and an island around one middle. The outer ring ends up as wide as the inner one was
    let low = together(&[
        square_ring(40.0, 30.0),
        square_ring(20.0, 10.0),
        plate(4.0, 4.0),
    ]);
    let high = together(&[
        plate(8.0, 8.0),
        square_ring(14.0, 12.0),
        square_ring(20.0, 18.0),
    ]);
    let s = sound(lofted(&low, &high, 3.0));
    let wanted = frustum(3.0, 40.0, 20.0) - frustum(3.0, 30.0, 18.0) + frustum(3.0, 20.0, 14.0)
        - frustum(3.0, 10.0, 12.0)
        + frustum(3.0, 4.0, 8.0);
    assert_near(s.volume(), wanted, 1e-9);
    assert_eq!(s.shell_count(), 3);
    // of two equal rings the one with an island goes to the one with an island, although it is
    // farther away
    let ring = square_ring(8.0, 6.0);
    let (left, right) = (shifted(&ring, -5.0, 0.0), shifted(&ring, 5.0, 0.0));
    let bar = plate(2.0, 2.0);
    let one = together(&[left.clone(), right.clone(), shifted(&bar, -5.0, 0.0)]);
    let other = together(&[right.clone(), shifted(&bar, -6.0, 1.0), left.clone()]);
    let same = sound(lofted(&one, &other, 2.0));
    assert_near(same.volume(), 2.0 * (28.0 + 28.0 + 4.0), 1e-9);
    assert_eq!(same.shell_count(), 3);
    // an island beside the rings is not one inside them
    let beside = together(&[left, right, shifted(&bar, -5.0, 9.0)]);
    assert_eq!(refused(lofted(&one, &beside, 2.0)), SweepError::Mismatch);
}

#[test]
fn rings_go_to_the_ones_that_hold_the_same() {
    let square = together(&[square_ring(8.0, 6.0), plate(2.0, 2.0)]);
    let small = together(&[square_ring(8.0, 6.0), square_ring(2.0, 1.0)]);
    let low = together(&[shifted(&square, -20.0, 0.0), shifted(&small, 20.0, 0.0)]);
    // by their places alone the rings would go the other way
    let high = together(&[shifted(&square, 1.0, 20.0), shifted(&small, -1.0, -20.0)]);
    let s = sound(lofted(&low, &high, 10.0));
    assert_near(s.volume(), 10.0 * (28.0 + 4.0 + 28.0 + 3.0), 1e-9);
    assert_eq!(s.shell_count(), 4);
}

#[test]
fn bodies_that_change_places_are_refused() {
    let (square, ring) = (plate(4.0, 4.0), square_ring(4.0, 1.0));
    let low = together(&[shifted(&square, -5.0, 0.0), shifted(&ring, 5.0, 0.0)]);
    let high = together(&[shifted(&square, 5.0, 0.3), shifted(&ring, -5.0, 0.0)]);
    let e = refused(lofted(&low, &high, 10.0));
    assert_shape(e, ShapeErrorKind::Tangled);
    // around each other there is room
    let aside = together(&[shifted(&square, -5.0, 0.0), shifted(&ring, 5.0, 5.0)]);
    let s = sound(lofted(&low, &aside, 10.0));
    assert_near(s.volume(), 310.0, 1e-9);
    assert_eq!(s.shell_count(), 2);
}

/// An outline with 2 mm square holes at these places, turned as a whole
fn holed(outline: &Drawing, places: &[V2], degrees: f64, height: f64) -> Sheet {
    let cut = |d: Drawing, at: &V2| d.cut(&shifted(&plate(2.0, 2.0), at.x, at.y)).unwrap();
    let whole = places.iter().fold(outline.clone(), cut);
    level(&turned(&whole, degrees), height)
}

/// Halfway up from a place to where it is after a turn
fn halfway(p: V2, degrees: f64) -> V3 {
    let q = (p + Affine2::turn(degrees).point(p)) * 0.5;
    v3(q.x, q.y, 5.0)
}

#[test]
fn holes_turn_the_same_way_as_their_outline() {
    let whole = plate(20.0, 20.0);
    let straight = LoftOptions::default();
    for away in [5.0, 8.0] {
        let places = [0.0, 90.0, 180.0, 270.0].map(|d| Affine2::turn(d).point(v2(away, away)));
        // the plate and its holes each have two ways that are as good
        for degrees in [45.0, -45.0, 135.0] {
            let top = holed(&whole, &places, degrees, 10.0);
            for order in [[0, 1, 2, 3], [3, 2, 1, 0], [2, 0, 3, 1]] {
                let mixed = order.map(|i: usize| places[i]);
                let low = holed(&whole, &mixed, 0.0, 0.0);
                let s = sound(low.loft(std::slice::from_ref(&top), &straight));
                assert!(!s.contains(halfway(places[0], 45.0)));
                // farther out, that place is outside of the plate
                assert_eq!(s.contains(halfway(places[0], -45.0)), away == 5.0);
            }
        }
        // past the middle, both turn back by 40 degrees
        let top = holed(&whole, &places, 50.0, 10.0);
        let s = sound(holed(&whole, &places, 0.0, 0.0).loft(&[top], &straight));
        assert!(!s.contains(halfway(places[0], -40.0)));
    }
    // six holes in a ring look the same after 60 degrees, so by themselves they would turn back by 20
    let ring: Vec<V2> = (0..6)
        .map(|i| on_circle(7.0, 60.0 * f64::from(i)))
        .collect();
    let made = |outline: &Drawing| {
        let top = holed(outline, &ring, 40.0, 10.0);
        sound(holed(outline, &ring, 0.0, 0.0).loft(&[top], &straight))
    };
    let s = made(&whole);
    assert!(!s.contains(halfway(ring[0], 40.0)) && s.contains(halfway(ring[0], -20.0)));
    // in a disc nothing leads them
    let free = made(&disc(10.0));
    assert!(free.contains(halfway(ring[0], 40.0)) && !free.contains(halfway(ring[0], -20.0)));
}
