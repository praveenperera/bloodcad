//! Faces and edges of a solid as what its level cuts end at

use std::cell::OnceCell;

use super::between::lowest;
use super::{FACING, SAME};
use crate::ids::{PointId, Side, Table, Triangle};
use crate::solid::Solid;
use crate::vector::{V2, V3, v2, v3};
use crate::winding::Surrounding;

/// A face whose normal leans less than this from the vertical, as a sine, is level. The same is the
/// limit for an upright one
const LEVEL: f64 = 1e-6;

/// A face whose normal leans less than this from the vertical, as a cosine, is a wall. Two faces
/// above this, one facing up and one down, are the top and bottom of a tilted floor or roof
const FLOOR_RISE: f64 = 0.7072;

/// What a ridge stands on leans by up to 45 degrees, as a cosine. Steeper things are beside it
const LYING: f64 = 0.707;

/// This far above or below a place where two sides meet, it shows what is beyond, in mm
const BEYOND: f64 = 1e-4;

/// Something that material can end at in a level cut
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Wall {
    Face(Triangle),
    /// An edge that points into the material, by the side that stands for it
    Corner(Side),
}

/// How far two walls are apart at one height, and the places on them
#[derive(Clone, Copy, Debug)]
pub(super) struct Near {
    pub(super) width: f64,
    pub(super) ends: [V2; 2],
}

impl Near {
    /// The middle between the walls
    pub(super) fn at_height(&self, height: f64) -> V3 {
        ((self.ends[0] + self.ends[1]) * 0.5).at_height(height)
    }
}

/// The walls around a place
pub(super) struct Touching {
    pub(super) walls: Vec<Wall>,
    /// The corner of the solid that the place is at. Everywhere at one corner the walls are the same
    pub(super) corner: Option<PointId>,
}

/// The faces of a solid as sides of its level cuts
pub(super) struct Sides<'a> {
    pub(super) solid: &'a Solid,
    /// The way out of the material, seen from above. None for a level face
    pub(super) normals: Table<Triangle, Option<V2>>,
    /// Walls start here, however far they go down
    from: f64,
    /// Made when somebody asks what is beyond a place
    around: OnceCell<Surrounding>,
}

impl<'a> Sides<'a> {
    pub(super) fn of(solid: &'a Solid, from: f64) -> Self {
        let level = |t| {
            let n = solid.normal(t);
            let flat = v2(n.x, n.y);
            (flat.len() > LEVEL * n.len()).then(|| flat * (1.0 / flat.len()))
        };
        Self {
            solid,
            normals: solid.triangles().map(level).collect(),
            from,
            around: OnceCell::new(),
        }
    }

    /// The way out of a face that is not level
    pub(super) fn level(&self, t: Triangle) -> V2 {
        self.normals[t].expect("a level face is in no pair")
    }

    pub(super) fn is_floor(&self, a: Triangle, b: Triangle) -> bool {
        let (na, nb) = (self.solid.normal(a), self.solid.normal(b));
        na.z * nb.z < 0.0
            && na.z.abs() > FLOOR_RISE * na.len()
            && nb.z.abs() > FLOOR_RISE * nb.len()
    }

    pub(super) fn is_upright(&self, wall: Wall) -> bool {
        let is_upright = |t: Triangle| {
            let n = self.solid.normal(t);
            n.z.abs() <= LEVEL * n.len()
        };
        match wall {
            Wall::Face(t) => is_upright(t),
            Wall::Corner(h) => {
                is_upright(h.triangle()) && is_upright(self.solid.pair()[h].triangle())
            }
        }
    }

    /// Whether a wall ends at a height against something else that lies there, on its way up for an `up`
    /// of 1 and down for -1. A face beside it that goes on the same way is no such thing
    pub(super) fn stops_at(&self, wall: Wall, height: f64, up: f64) -> bool {
        let solid = self.solid;
        let faces = match wall {
            Wall::Face(t) => [Some(t), None],
            Wall::Corner(h) => [Some(h.triangle()), Some(solid.pair()[h].triangle())],
        };
        faces
            .into_iter()
            .flatten()
            .flat_map(Triangle::sides)
            .any(|h| {
                let (a, b) = (solid.corner(h), solid.corner(h.after()));
                let way = b - a;
                let is_there = [a, b].iter().any(|p| (p.z - height).abs() <= SAME);
                if !is_there || way.z.abs() > LYING * way.len() {
                    return false;
                }
                let other = solid.pair()[h];
                let next = solid.normal(other.triangle());
                let looks_back = next.z * up < -LYING * next.len();
                let beyond = solid.corner(other.before()) - a;
                looks_back && solid.normal(h.triangle()).dot(beyond) > 0.0
            })
    }

    /// The walls that share an edge that goes up with a wall, each with that edge
    pub(super) fn next_to(&self, wall: Wall) -> Vec<(Wall, Side)> {
        let pair = self.solid.pair();
        match wall {
            Wall::Face(t) => t
                .sides()
                .into_iter()
                .filter(|&h| !self.is_level_edge(h))
                .map(|h| (h, self.solid.leader(h)))
                .flat_map(|(h, edge)| {
                    [
                        (Wall::Face(pair[h].triangle()), edge),
                        (Wall::Corner(edge), edge),
                    ]
                })
                .collect(),
            Wall::Corner(h) => vec![
                (Wall::Face(h.triangle()), h),
                (Wall::Face(pair[h].triangle()), h),
            ],
        }
    }

    /// Whether an edge and a wall are closer than `below` somewhere between two heights that both have
    pub(super) fn is_thin_at(&self, edge: Side, wall: Wall, heights: [f64; 2], below: f64) -> bool {
        let width = |h: f64| self.near([Wall::Corner(edge), wall], h).width;
        lowest(width, heights, below).is_some()
    }

    fn is_level_edge(&self, h: Side) -> bool {
        self.solid.corner(h).z == self.solid.corner(h.after()).z
    }

    /// Whether two faces meet along an edge that goes up. In every cut they end in a point there
    pub(super) fn share_rising_edge(&self, a: Triangle, b: Triangle) -> bool {
        let pair = self.solid.pair();
        a.sides()
            .iter()
            .any(|&h| pair[h].triangle() == b && !self.is_level_edge(h))
    }

    /// Edges that go up and point into the material by more than 15 degrees, seen from above
    pub(super) fn sharp_corners(&self) -> impl Iterator<Item = Side> {
        self.solid.corners().ids().filter(|&h| {
            let other = self.solid.pair()[h];
            let (Some(one), Some(two)) =
                (self.normals[h.triangle()], self.normals[other.triangle()])
            else {
                return false;
            };
            if !self.solid.leads(h) || one.dot(two) >= FACING || self.is_level_edge(h) {
                return false;
            }
            // a 3D-concave saddle edge on a curved outer wall can be convex in a level cut; check
            // the turn of the level normals directly. When `h` rises, `h.triangle()` enters the
            // corner in the level cut and `other` leaves it, so a right turn (`cross < 0`) points
            // into the material
            let rises = self.solid.corner(h.after()).z > self.solid.corner(h).z;
            let turn = one.cross(two);
            if rises { turn < 0.0 } else { turn > 0.0 }
        })
    }

    /// Edges that go up at which a level cut bends by more than an angle, by its cosine
    pub(super) fn bent_edges(&self, least: f64) -> impl Iterator<Item = Side> {
        self.solid.corners().ids().filter(move |&h| {
            let other = self.solid.pair()[h].triangle();
            let normals = [self.normals[h.triangle()], self.normals[other]];
            let [Some(one), Some(two)] = normals else {
                return false;
            };
            self.solid.leads(h) && one.dot(two) < least && !self.is_level_edge(h)
        })
    }

    /// The lowest and the highest place of a wall, as far as it counts
    pub(super) fn heights(&self, wall: Wall) -> [f64; 2] {
        let z = |h: Side| self.solid.corner(h).z;
        let [low, high] = match wall {
            Wall::Face(t) => {
                let [a, b, c] = t.sides().map(z);
                [a.min(b).min(c), a.max(b).max(c)]
            }
            Wall::Corner(h) => {
                let (a, b) = (z(h), z(h.after()));
                [a.min(b), a.max(b)]
            }
        };
        [low.max(self.from), high]
    }

    /// Whether a height counts
    pub(super) fn counts(&self, height: f64) -> bool {
        height >= self.from
    }

    /// The way out of the material at a wall
    pub(super) fn way_out(&self, wall: Wall) -> V2 {
        match wall {
            Wall::Face(t) => self.level(t),
            Wall::Corner(h) => {
                self.level(h.triangle()) + self.level(self.solid.pair()[h].triangle())
            }
        }
    }

    /// The unit directions away from a concave corner along its two faces in a level cut
    pub(super) fn corner_cone(&self, h: Side) -> [V2; 2] {
        let other = self.solid.pair()[h];
        let (one, two) = (self.level(h.triangle()), self.level(other.triangle()));
        let rises = self.solid.corner(h.after()).z > self.solid.corner(h).z;
        let (enter, leave) = if rises { (one, two) } else { (two, one) };
        [enter.left() * -1.0, leave.left()]
    }

    /// How far two walls are apart at a height that both have
    pub(super) fn near(&self, walls: [Wall; 2], height: f64) -> Near {
        let [[a, b], [c, d]] = walls.map(|w| self.slice(w, height));
        // slices of a sound solid do not cross, so the nearest place is the end of one of them
        [
            [a, nearest(a, c, d)],
            [b, nearest(b, c, d)],
            [nearest(c, a, b), c],
            [nearest(d, a, b), d],
        ]
        .map(|ends| Near {
            width: ends[0].distance_to(ends[1]),
            ends,
        })
        .into_iter()
        .min_by(|a, b| a.width.total_cmp(&b.width))
        .expect("there are four")
    }

    /// Like `near`, but in the middle of what lies side by side, if that is as near
    pub(super) fn middle(&self, walls: [Wall; 2], height: f64) -> Near {
        let near = self.near(walls, height);
        let [[a, b], [c, d]] = walls.map(|w| self.slice(w, height));
        let along = b - a;
        let long = along.dot(along);
        if long == 0.0 {
            return near;
        }
        let share = |p: V2| ((p - a).dot(along) / long).clamp(0.0, 1.0);
        let from = a + along * (0.5 * (share(c) + share(d)));
        let to = nearest(from, c, d);
        let width = from.distance_to(to);
        if width > near.width + SAME {
            return near;
        }
        Near {
            width,
            ends: [from, to],
        }
    }

    /// The ends of what a level cut shows of a wall
    pub(super) fn slice(&self, wall: Wall, height: f64) -> [V2; 2] {
        let solid = self.solid;
        match wall {
            Wall::Corner(h) => {
                let (a, b) = (solid.corner(h), solid.corner(h.after()));
                [along(if a.z <= b.z { [a, b] } else { [b, a] }, height); 2]
            }
            Wall::Face(t) => {
                let [mut low, mut middle, mut high] = solid.triangle(t);
                if low.z > middle.z {
                    (low, middle) = (middle, low);
                }
                if middle.z > high.z {
                    (middle, high) = (high, middle);
                }
                if low.z > middle.z {
                    (low, middle) = (middle, low);
                }
                let is_below = height < middle.z || middle.z == high.z;
                let bent = if is_below && low.z < middle.z {
                    [low, middle]
                } else {
                    [middle, high]
                };
                [along([low, high], height), along(bent, height)]
            }
        }
    }

    /// The walls that touch a place on one of them, with itself
    pub(super) fn touching(&self, wall: Wall, at: V3) -> Touching {
        let solid = self.solid;
        let mut out = vec![wall];
        let sides = match wall {
            Wall::Face(t) => t.sides().to_vec(),
            Wall::Corner(h) => vec![h, solid.pair()[h]],
        };
        let corner = sides
            .iter()
            .find(|&&h| solid.corner(h).distance_to(at) <= SAME);
        if let Some(&h) = corner {
            for next in self.around(h) {
                out.extend([
                    Wall::Face(next.triangle()),
                    Wall::Corner(solid.leader(next)),
                ]);
            }
            return Touching {
                walls: out,
                corner: Some(solid.corners()[h]),
            };
        }
        for &h in &sides {
            if is_on(at, solid.corner(h), solid.corner(h.after())) {
                out.extend([
                    Wall::Face(h.triangle()),
                    Wall::Face(solid.pair()[h].triangle()),
                    Wall::Corner(solid.leader(h)),
                ]);
            }
        }
        Touching {
            walls: out,
            corner: None,
        }
    }

    /// The sides that start at the same corner as this one, of all faces around it
    pub(super) fn around(&self, first: Side) -> impl Iterator<Item = Side> {
        let pair = self.solid.pair();
        let after = move |&h: &Side| {
            let next = pair[h.before()];
            (next != first).then_some(next)
        };
        std::iter::successors(Some(first), after)
    }

    /// Whether only air is straight above a place, for an `up` of 1, or below it for -1
    ///
    /// Material can go on beside that. Along a ridge that rises and falls, two sides meet at each
    /// corner, also at one that is lower than those next to it
    pub(super) fn is_air_beyond(&self, at: V3, up: f64) -> bool {
        let around = self
            .around
            .get_or_init(|| Surrounding::of(self.solid, &self.solid.tree(0.0)));
        around.winding(at + v3(0.0, 0.0, up * BEYOND), &mut Vec::new()) < 0.5
    }
}

/// Where the line between two places comes through a height. The lower one is first, so that both
/// faces at an edge get the same place
fn along([low, high]: [V3; 2], height: f64) -> V2 {
    let rise = high.z - low.z;
    let share = if rise > 0.0 {
        ((height - low.z) / rise).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let p = low + (high - low) * share;
    v2(p.x, p.y)
}

/// The place between `a` and `b` that is nearest to `p`
fn nearest(p: V2, a: V2, b: V2) -> V2 {
    let along = b - a;
    let long = along.dot(along);
    if long == 0.0 {
        return a;
    }
    a + along * ((p - a).dot(along) / long).clamp(0.0, 1.0)
}

fn is_on(at: V3, a: V3, b: V3) -> bool {
    let along = b - a;
    let share = ((at - a).dot(along) / along.dot(along)).clamp(0.0, 1.0);
    (a + along * share).distance_to(at) <= SAME
}
