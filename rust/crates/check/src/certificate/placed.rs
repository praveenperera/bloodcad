//! The parts of a folder where they go in the finished object, with bounds for every number

use rustc_hash::FxHashMap;

use super::interval::{Interval, Spot};
use super::{CertificateError, PartFiles};
use crate::mesh::{FARTHEST, Triangle};
use crate::place::Place;
use crate::point::Point;
use crate::read::{Limits, digest, listed_corners, rigid};

/// One part with all triangles of its bodies, in the order of the list and then of each file
///
/// The numbers of the files are taken as they stand. A corner is the exact image of the one in the
/// file, which the bounds hold
pub(super) struct Placed {
    pub(super) id: String,
    /// The twelve numbers that take it to its place
    pub(super) transform: [f64; 12],
    pub(super) bodies: Vec<PlacedBody>,
    corners: Vec<Spot>,
    triangles: Vec<[u32; 3]>,
}

pub(super) struct PlacedBody {
    pub(super) id: String,
    pub(super) sha256: String,
    /// Its triangles among those of the part
    triangles: std::ops::Range<usize>,
}

impl Placed {
    /// Refuses a surface with an edge that is open, as nothing is inside or outside of it then
    pub(super) fn new(part: &PartFiles, left: &mut Limits) -> Result<Self, CertificateError> {
        let bent = || CertificateError::Transform(part.id.clone());
        let place = rigid(&part.assembly_transform).ok_or_else(bent)?;
        let mut out = Self {
            id: part.id.clone(),
            transform: part.assembly_transform,
            bodies: Vec::new(),
            corners: Vec::new(),
            triangles: Vec::new(),
        };
        for (id, data) in &part.bodies {
            let name = if part.bodies.len() == 1 {
                part.id.clone()
            } else {
                format!("{}.{id}", part.id)
            };
            let from = out.triangles.len();
            let corners = listed_corners(data, &name, left)?;
            left.triangles -= corners.len();
            out.add(&corners, &place);
            if !is_closed(&out.triangles[from..]) {
                return Err(CertificateError::Open(name));
            }
            out.bodies.push(PlacedBody {
                id: id.clone(),
                sha256: digest(data),
                triangles: from..out.triangles.len(),
            });
        }
        if out.bodies.is_empty() {
            return Err(CertificateError::NoBodies(out.id));
        }
        Ok(out)
    }

    /// Adds the triangles of one body. Its corners get numbers of their own, as another body that
    /// lies on it is another surface
    fn add(&mut self, triangles: &[[Point; 3]], place: &Place) {
        let mut seen: FxHashMap<[u64; 3], u32> = FxHashMap::default();
        for t in triangles {
            let ids = t.map(|p| {
                *seen.entry(p.key()).or_insert_with(|| {
                    self.corners.push(image(place, p));
                    (self.corners.len() - 1) as u32
                })
            });
            self.triangles.push(ids);
        }
    }

    pub(super) fn count(&self) -> usize {
        self.triangles.len()
    }

    /// The corners of a triangle, which has to be there
    pub(super) fn corners_of(&self, number: usize) -> [Spot; 3] {
        self.triangles[number].map(|i| self.corners[i as usize])
    }

    pub(super) fn corners(&self) -> &[Spot] {
        &self.corners
    }

    /// Whether a ball is all inside of one of the bodies
    ///
    /// Its middle has to be inside, and no triangle may come closer to it than the radius
    pub(super) fn holds_ball(&self, middle: Spot, radius: Interval) -> bool {
        self.bodies.iter().any(|b| {
            let own = || {
                let numbers = b.triangles.clone();
                numbers.map(|t| self.corners_of(t).map(|corner| corner - middle))
            };
            goes_around(own).is_some_and(|times| times != 0)
                && own().all(|t| is_surely_as_far(t, radius))
        })
    }
}

/// The exact image of a place, within bounds
fn image(place: &Place, p: Point) -> Spot {
    let p = Spot::exact(p);
    Spot::exact(place.x).scaled(p.x)
        + Spot::exact(place.y).scaled(p.y)
        + Spot::exact(place.z).scaled(p.z)
        + Spot::exact(place.at)
}

/// Whether every edge is run along as often one way as the other. Such a surface goes around each
/// place beside it a whole number of times
fn is_closed(triangles: &[[u32; 3]]) -> bool {
    let mut sides: FxHashMap<(u32, u32), i64> = FxHashMap::default();
    for t in triangles {
        for k in 0..3 {
            let (from, to) = (t[k], t[(k + 1) % 3]);
            *sides.entry((from.min(to), from.max(to))).or_default() +=
                (i64::from(from < to)) - (i64::from(to < from));
        }
    }
    sides.values().all(|&count| count == 0)
}

/// Ways to look from a place, none of them along what people build. When a view runs too close to an
/// edge to tell on which side, the next one is taken
const VIEWS: [Point; 6] = [
    Point::new(0.531_7, 0.288_1, 0.796_4),
    Point::new(-0.417_9, 0.673_3, 0.609_7),
    Point::new(0.713_9, -0.652_1, 0.254_9),
    Point::new(-0.238_7, -0.541_3, 0.806_1),
    Point::new(0.882_3, 0.401_9, -0.244_7),
    Point::new(0.129_1, -0.943_7, -0.304_3),
];

/// How often a closed surface goes around the origin, or nothing when that cannot be told surely
fn goes_around<T: Iterator<Item = [Spot; 3]>>(surface: impl Fn() -> T) -> Option<i64> {
    VIEWS
        .iter()
        .find_map(|&view| surface().try_fold(0, |sum, t| Some(sum + passes(t, view)?)))
}

/// How a view from the origin goes through a triangle: out through it is 1, in through it -1
fn passes(t: [Spot; 3], view: Point) -> Option<i64> {
    let view = Spot::exact(view);
    let side = |k: usize| view.dot(t[k].cross(t[(k + 1) % 3])).sign();
    let sides = [side(0), side(1), side(2)];
    // the line of the view passes beside the triangle as soon as two sides disagree
    if sides.contains(&Some(1)) && sides.contains(&Some(-1)) {
        return Some(0);
    }
    let [Some(way), Some(_), Some(_)] = sides else {
        return None;
    };
    // the triangle is before the origin or behind it
    let volume = t[0].dot(t[1].cross(t[2])).sign()?;
    Some(if volume == way { i64::from(way) } else { 0 })
}

/// Whether a triangle is surely as far from the origin as this
///
/// The nearest place is only guessed. Whatever it is, the triangle lies beyond the plane square to
/// the way there that is as far as its nearest corner along that way
fn is_surely_as_far(t: [Spot; 3], far: Interval) -> bool {
    let guess = Triangle::new(t.map(Spot::guess), [0, 1, 2]).nearest(Point::ORIGIN);
    let way = Spot::exact(guess);
    let need = far.square() * way.square();
    t.iter().all(|&corner| {
        let along = corner.dot(way);
        along.is_surely_positive() && along.square().is_surely_at_least(need)
    })
}

/// Whether a number is one that a part can have, which also keeps every product finite
pub(super) fn is_plain(x: f64) -> bool {
    x.abs() <= FARTHEST
}

/// The three numbers of a place, or nothing when one of them is none
pub(super) fn place_of(numbers: [f64; 3]) -> Option<Point> {
    let [x, y, z] = numbers;
    numbers
        .iter()
        .all(|&x| is_plain(x))
        .then_some(Point::new(x, y, z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::point::axis;
    use crate::test_support::{Dice, brick, cavity};

    fn placed(triangles: &[[Point; 3]]) -> Placed {
        let mut out = Placed {
            id: "a".into(),
            transform: [0.0; 12],
            bodies: Vec::new(),
            corners: Vec::new(),
            triangles: Vec::new(),
        };
        out.add(triangles, &Place::AS_IT_IS);
        out.bodies.push(PlacedBody {
            id: "a".into(),
            sha256: String::new(),
            triangles: 0..triangles.len(),
        });
        out
    }

    fn has_ball(part: &Placed, at: [f64; 3], radius: f64) -> bool {
        part.holds_ball(
            Spot::exact(Point::new(at[0], at[1], at[2])),
            Interval::exact(radius),
        )
    }

    #[test]
    fn a_ball_fits_into_a_box_up_to_its_walls() {
        let part = placed(&brick([0.0; 3], [10.0, 10.0, 4.0]));
        assert!(has_ball(&part, [5.0, 5.0, 2.0], 1.999_999));
        // a ball that touches is not surely inside, and one that reaches out is not at all
        assert!(!has_ball(&part, [5.0, 5.0, 2.0], 2.0));
        assert!(!has_ball(&part, [5.0, 5.0, 2.0], 2.1));
        assert!(!has_ball(&part, [5.0, 5.0, 7.0], 1.0));
        assert!(!has_ball(&part, [5.0, 5.0, f64::NAN], 1.0));
    }

    #[test]
    fn a_hollow_is_outside() {
        let mut faces = brick([0.0; 3], [10.0; 3]);
        faces.extend(cavity([2.0; 3], [8.0; 3]));
        let part = placed(&faces);
        assert!(!has_ball(&part, [5.0; 3], 0.5));
        assert!(has_ball(&part, [1.0, 5.0, 5.0], 0.9));
    }

    #[test]
    fn a_view_tells_inside_from_outside_everywhere() {
        let part = placed(&brick([-3.0, -2.0, -1.0], [3.0, 2.0, 1.0]));
        let mut dice = Dice(5);
        for _ in 0..2000 {
            let p = [0, 1, 2].map(|_| dice.between(-4.0, 4.0));
            let far = (3.0 - p[0].abs())
                .min(2.0 - p[1].abs())
                .min(1.0 - p[2].abs());
            if far.abs() > 1e-6 {
                assert_eq!(has_ball(&part, p, 1e-9), far > 0.0, "{p:?}");
            }
        }
    }

    #[test]
    fn a_surface_without_one_triangle_is_open() {
        let faces = placed(&brick([0.0; 3], [1.0; 3])).triangles;
        assert!(is_closed(&faces));
        for left_out in 0..faces.len() {
            let mut some = faces.clone();
            some.remove(left_out);
            assert!(!is_closed(&some), "{left_out}");
        }
    }

    /// A turn moves each corner to a place that no number is, and the bounds hold it
    #[test]
    fn the_image_of_a_corner_lies_within_its_bounds() {
        let place = Place::turn(Point::ORIGIN, axis(2), 30.0, Point::new(0.1, 0.2, 0.3));
        let spot = image(&place, Point::new(7.0, 11.0, 13.0));
        let guess = place.point(Point::new(7.0, 11.0, 13.0));
        for (one, near) in [(spot.x, guess.x), (spot.y, guess.y), (spot.z, guess.z)] {
            assert!(one.low() <= near && near <= one.high());
            assert!(one.high() - one.low() < 1e-13);
        }
    }
}
